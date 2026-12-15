//! The servers of radio-browser, as its documentation asks: the addresses of
//! `all.api.radio-browser.info`, their names by reverse DNS, in random order. A fixed list stands
//! in when the DNS gives none.

use std::io;
use std::net::{IpAddr, SocketAddr};

/// The name with an address for each server.
pub const HOST: &str = "all.api.radio-browser.info";
/// Servers known on 2026-12-07, for when the DNS gives none.
pub const FALLBACK: [&str; 3] = [
    "de1.api.radio-browser.info",
    "de2.api.radio-browser.info",
    "fi1.api.radio-browser.info",
];
/// The domain of every server: a reverse name outside it is ignored.
const DOMAIN: &str = ".radio-browser.info";

/// Name lookups.
pub trait Dns {
    /// The A and AAAA addresses of `host`.
    fn lookup(&self, host: &str) -> impl Future<Output = io::Result<Vec<IpAddr>>> + Send;
    /// The name of `ip` (PTR).
    fn reverse(&self, ip: IpAddr) -> impl Future<Output = io::Result<String>> + Send;
}

/// The resolver of the system.
pub struct SystemDns;

impl Dns for SystemDns {
    fn lookup(&self, host: &str) -> impl Future<Output = io::Result<Vec<IpAddr>>> + Send {
        let target = format!("{host}:443");
        async move {
            let addresses = tokio::net::lookup_host(target).await?;
            Ok(addresses.map(|address: SocketAddr| address.ip()).collect())
        }
    }

    async fn reverse(&self, ip: IpAddr) -> io::Result<String> {
        let name = tokio::task::spawn_blocking(move || dns_lookup::lookup_addr(&ip))
            .await
            .map_err(io::Error::other)?;
        Ok(name?)
    }
}

/// The names of the servers in random order: by reverse DNS of the addresses of [`HOST`], else
/// [`FALLBACK`].
pub async fn discover(dns: &impl Dns) -> Vec<String> {
    let addresses = dns.lookup(HOST).await.unwrap_or_else(|e| {
        tracing::warn!(host = HOST, error = %e, "radio-browser: no server from the DNS");
        Vec::new()
    });
    let mut names = Vec::new();
    for ip in addresses {
        match dns.reverse(ip).await {
            // Without a PTR record the system gives the address back.
            Ok(name) if name.parse::<IpAddr>().is_err() => {
                let name = name.trim_end_matches('.').to_ascii_lowercase();
                if name.ends_with(DOMAIN) && !names.contains(&name) {
                    names.push(name);
                }
            }
            Ok(_) => tracing::warn!(%ip, "radio-browser: a server without a name"),
            Err(e) => tracing::warn!(%ip, error = %e, "radio-browser: no name for a server"),
        }
    }
    if names.is_empty() {
        names = FALLBACK.map(str::to_owned).to_vec();
    }
    shuffle(&mut names);
    names
}

/// Puts `items` in random order (Fisher-Yates).
fn shuffle<T>(items: &mut [T]) {
    for i in (1..items.len()).rev() {
        let mut bytes = [0; 8];
        getrandom::fill(&mut bytes).expect("random numbers from the system");
        let bound = u64::try_from(i + 1).expect("a slice length fits in 64 bits");
        let j = usize::try_from(u64::from_ne_bytes(bytes) % bound).expect("below the length");
        items.swap(i, j);
    }
}

#[cfg(test)]
mod tests;
