//! Who sends a request. The client's address comes from `X-Forwarded-For` only when the peer is
//! a trusted proxy; from anyone else that header is ignored.

use std::future::{Future, ready};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use ipnet::IpNet;

use crate::Site;
use crate::error::ApiError;

const X_FORWARDED_FOR: &str = "x-forwarded-for";

/// The client's address: the peer's or, behind trusted proxies, the rightmost address of
/// `X-Forwarded-For` that is not one of them. Each proxy appends the address it got the request
/// from, so the addresses left of the first untrusted one may be forged. An IPv4 address mapped in
/// IPv6 is given as IPv4.
fn client_ip(peer: IpAddr, headers: &HeaderMap, trusted: &[IpNet]) -> IpAddr {
    let hops: Vec<&str> = headers
        .get_all(X_FORWARDED_FOR)
        .iter()
        .flat_map(|value| value.to_str().unwrap_or_default().split(','))
        .collect();
    let mut client = peer.to_canonical();
    for hop in hops.into_iter().rev() {
        if !is_in(client, trusted) {
            break;
        }
        let Some(ip) = parse(hop.trim()) else { break };
        client = ip;
    }
    client
}

/// An address of `X-Forwarded-For`, with or without a port.
fn parse(hop: &str) -> Option<IpAddr> {
    let ip = hop
        .parse::<IpAddr>()
        .ok()
        .or_else(|| hop.parse::<SocketAddr>().ok().map(|address| address.ip()))?;
    Some(ip.to_canonical())
}

fn is_in(ip: IpAddr, networks: &[IpNet]) -> bool {
    networks.iter().any(|network| network.contains(&ip))
}

/// Where a client is: at home, or away. The list of connected devices shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// In one of the `home_networks`.
    Home,
    Away,
}

impl Place {
    /// Where `ip` is, given the `home_networks`; an IPv4 address mapped in IPv6 counts as IPv4.
    pub fn of(ip: IpAddr, home_networks: &[IpNet]) -> Place {
        if is_in(ip.to_canonical(), home_networks) {
            Place::Home
        } else {
            Place::Away
        }
    }
}

/// Middleware: finds the client of each request, for [`ClientIp`] and the logs.
pub(crate) async fn identify(State(site): State<Arc<Site>>, mut request: Request) -> Request {
    // Without a connection address (a test that calls the router directly) no proxy is trusted.
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |info| info.0.ip());
    let ip = client_ip(peer, request.headers(), &site.trusted_proxies);
    request.extensions_mut().insert(ClientIp(ip));
    request
}

/// Extractor: the IP address of the client, for logs, limits on attempts, sessions and Subsonic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientIp(pub IpAddr);

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        // Every route of `router` has it: a route outside it is a bug of the server.
        ready(parts.extensions.get::<ClientIp>().copied().ok_or_else(|| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "Internal Server Error",
            )
        }))
    }
}

#[cfg(test)]
mod tests;
