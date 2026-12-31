//! Outgoing connections of the radio (logos, streams and playlists) and their
//! protection against SSRF: a station's URL reaches public addresses only. The client resolves
//! names itself and connects to the addresses it checked, so a DNS answer that changes between the
//! check and the connection (rebinding) changes nothing; every redirect is checked again.

use std::future::Future;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect::{Attempt, Policy};
use tokio::net::TcpStream;
use url::{Host, Url};

/// The most redirects a request follows.
pub const MAX_REDIRECTS: usize = 5;
/// Longest wait for a connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest wait for the next bytes of an answer.
pub(crate) const READ_TIMEOUT: Duration = Duration::from_secs(15);

/// True for an address of the public Internet. False for loopback, private (RFC 1918), link-local,
/// CGNAT (`100.64.0.0/10`), IETF protocol assignments (`192.0.0.0/24`), benchmarking
/// (`198.18.0.0/15`, where fake-IP DNS proxies answer), ULA (`fc00::/7`), site-local
/// (`fec0::/10`), multicast, unspecified, broadcast, reserved and documentation addresses, and for
/// IPv6 addresses that carry an IPv4 one (mapped, compatible, NAT64, 6to4 `2002::/16`, Teredo
/// `2001::/32`), which could reach any of those.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !(ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_multicast()
                || ip.is_unspecified()
                || ip.is_broadcast()
                || ip.is_documentation()
                || a == 0
                || a >= 240
                || (a == 100 && (b & 0xc0) == 64)
                || (a == 192 && b == 0 && c == 0)
                || (a == 198 && (b & 0xfe) == 18))
        }
        IpAddr::V6(ip) => {
            let s = ip.segments();
            !(ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || ip.to_ipv4_mapped().is_some()
                || s[..6] == [0; 6]
                || (s[0] == 0x64 && s[1] == 0xff9b)
                || (s[0] & 0xffc0) == 0xfec0
                || s[0] == 0x2002
                || (s[0] == 0x2001 && (s[1] == 0 || s[1] == 0xdb8)))
        }
    }
}

/// Checks `url` before a request: http or https, and a host that is a name or a public address.
/// Names are checked when they are resolved.
pub fn check(url: &Url) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!("{}: only http and https", url.scheme()));
    }
    let ip = match url.host() {
        None => return Err("a URL without a host".to_owned()),
        Some(Host::Domain(_)) => return Ok(()),
        Some(Host::Ipv4(ip)) => IpAddr::V4(ip),
        Some(Host::Ipv6(ip)) => IpAddr::V6(ip),
    };
    if public(ip) {
        Ok(())
    } else {
        Err(format!("{ip}: not a public address"))
    }
}

/// A client for the URLs of stations.
#[derive(Clone)]
pub struct Outbound {
    http: reqwest::Client,
    local: bool,
    /// The resolver of [`Outbound::connect`], the same as the client's; none when `local`.
    public_only: Option<PublicOnly>,
    /// A name that leads to an address, for tests.
    pinned: Option<(String, SocketAddr)>,
}

impl Outbound {
    /// Only public addresses, unless `local`: a personal station created by an admin may use the
    /// local network.
    pub fn new(local: bool) -> Result<Self, String> {
        let public_only = (!local).then(PublicOnly::system);
        let http = builder(public_only.clone())
            .build()
            .map_err(|e| format!("http client: {e}"))?;
        Ok(Self {
            http,
            local,
            public_only,
            pinned: None,
        })
    }

    /// A GET of `url`, refused at once when its host is an address that is not public.
    pub fn get(&self, url: &Url) -> Result<reqwest::RequestBuilder, String> {
        if !self.local {
            check(url)?;
        }
        Ok(self.http.get(url.clone()))
    }

    /// A TCP connection to the host of `url`, checked as [`Outbound::get`] checks it: for the
    /// answers the client cannot read (Shoutcast v1).
    pub async fn connect(&self, url: &Url) -> Result<TcpStream, String> {
        self.connect_checked(url).await.map_err(|e| e.to_string())
    }

    /// Keep the last address's error kind for the radio opening decision.
    pub(crate) async fn connect_checked(&self, url: &Url) -> io::Result<TcpStream> {
        if !self.local {
            check(url).map_err(io::Error::other)?;
        }
        let port = url.port_or_known_default().unwrap_or(80);
        let addresses = match url.host() {
            None => return Err(io::Error::other("a URL without a host")),
            Some(Host::Ipv4(ip)) => vec![SocketAddr::new(ip.into(), port)],
            Some(Host::Ipv6(ip)) => vec![SocketAddr::new(ip.into(), port)],
            Some(Host::Domain(name)) => match (&self.pinned, &self.public_only) {
                (Some((host, address)), _) if host == name => vec![*address],
                (_, Some(public_only)) => public_only.addresses(name).await?,
                (_, None) => tokio::net::lookup_host((name, 0))
                    .await
                    .map_err(|e| io::Error::new(e.kind(), format!("{name}: {e}")))?
                    .collect(),
            },
        };
        let mut error = io::Error::other("no address");
        for address in addresses {
            let address = SocketAddr::new(address.ip(), port);
            match dial(TcpStream::connect(address), CONNECT_TIMEOUT).await {
                Ok(stream) => return Ok(stream),
                Err(e) => error = io::Error::new(e.kind(), format!("{address}: {e}")),
            }
        }
        Err(error)
    }

    /// The public client, where the name `host` leads to `address`: tests reach a local server
    /// as if it were public.
    #[cfg(any(test, feature = "test-util"))]
    pub fn resolving(host: &str, address: SocketAddr) -> Self {
        let http = builder(Some(PublicOnly::system()))
            .resolve(host, address)
            .build()
            .unwrap();
        Self {
            http,
            local: false,
            public_only: Some(PublicOnly::system()),
            pinned: Some((host.to_owned(), address)),
        }
    }

    /// The public client with the DNS `lookup`, where `public` tells the public addresses.
    #[cfg(test)]
    pub(crate) fn with_dns(lookup: Lookup, public: fn(IpAddr) -> bool) -> Self {
        let public_only = PublicOnly { lookup, public };
        let http = builder(Some(public_only.clone())).build().unwrap();
        Self {
            http,
            local: false,
            public_only: Some(public_only),
            pinned: None,
        }
    }
}

async fn dial(
    connect: impl Future<Output = io::Result<TcpStream>>,
    limit: Duration,
) -> io::Result<TcpStream> {
    tokio::time::timeout(limit, connect)
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "no connection in time"))?
}

/// A client that resolves names with `public_only`, or with the system and to any address
/// without it.
fn builder(public_only: Option<PublicOnly>) -> reqwest::ClientBuilder {
    // Fails when a provider is installed already: that one serves as well.
    #[allow(
        deprecated,
        reason = "ring has no post-quantum key exchange; aws-lc, which has, carries the OpenSSL license that cargo deny refuses"
    )]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let builder = reqwest::Client::builder()
        .user_agent(concat!("melodico/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        // A proxy would make the connection in place of the checked addresses.
        .no_proxy();
    match public_only {
        None => builder.redirect(Policy::limited(MAX_REDIRECTS)),
        Some(resolver) => builder
            .dns_resolver(resolver)
            .redirect(Policy::custom(public_redirect)),
    }
}

/// Follows a redirect to a name or a public address, at most [`MAX_REDIRECTS`] times.
fn public_redirect(attempt: Attempt<'_>) -> reqwest::redirect::Action {
    if attempt.previous().len() > MAX_REDIRECTS {
        return attempt.error("too many redirects");
    }
    match check(attempt.url()) {
        Ok(()) => attempt.follow(),
        Err(e) => attempt.error(e),
    }
}

/// The addresses of a name.
pub(crate) type Found = Pin<Box<dyn Future<Output = io::Result<Vec<SocketAddr>>> + Send>>;
/// A DNS: the system's, or a fake one in tests.
pub(crate) type Lookup = Arc<dyn Fn(String) -> Found + Send + Sync>;

/// Resolves names to their public addresses only. The client connects to the addresses this
/// gives, so the address checked is the address connected to.
#[derive(Clone)]
struct PublicOnly {
    lookup: Lookup,
    public: fn(IpAddr) -> bool,
}

impl PublicOnly {
    fn system() -> Self {
        let lookup: Lookup = Arc::new(|host: String| -> Found {
            Box::pin(
                async move { Ok(tokio::net::lookup_host((host.as_str(), 0)).await?.collect()) },
            )
        });
        Self { lookup, public }
    }

    /// The public addresses of `host`, with port 0; an error without one.
    async fn addresses(&self, host: &str) -> io::Result<Vec<SocketAddr>> {
        let found = (self.lookup)(host.to_owned()).await?;
        let kept: Vec<SocketAddr> = found
            .into_iter()
            .filter(|a| (self.public)(a.ip()))
            .collect();
        if kept.is_empty() {
            return Err(io::Error::other(format!("{host}: no public address")));
        }
        Ok(kept)
    }
}

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        let (public_only, host) = (self.clone(), name.as_str().to_owned());
        Box::pin(async move {
            let kept = public_only.addresses(&host).await?;
            Ok(Box::new(kept.into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
mod tests;
