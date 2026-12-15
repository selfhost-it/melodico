use std::collections::{HashMap, HashSet};
use std::io;
use std::net::IpAddr;

use super::{Dns, FALLBACK, HOST, discover, shuffle};

/// A DNS of fixed answers: the addresses of [`HOST`] and the name of each address.
struct FakeDns {
    addresses: io::Result<Vec<IpAddr>>,
    names: HashMap<IpAddr, String>,
}

impl FakeDns {
    fn new(servers: &[(&str, &str)]) -> Self {
        FakeDns {
            addresses: Ok(servers.iter().map(|(ip, _)| ip.parse().unwrap()).collect()),
            names: servers
                .iter()
                .map(|(ip, name)| (ip.parse().unwrap(), (*name).to_owned()))
                .collect(),
        }
    }
}

impl Dns for FakeDns {
    fn lookup(&self, host: &str) -> impl Future<Output = io::Result<Vec<IpAddr>>> + Send {
        assert_eq!(host, HOST);
        let addresses = match &self.addresses {
            Ok(addresses) => Ok(addresses.clone()),
            Err(e) => Err(io::Error::new(e.kind(), e.to_string())),
        };
        async move { addresses }
    }

    fn reverse(&self, ip: IpAddr) -> impl Future<Output = io::Result<String>> + Send {
        let name = self
            .names
            .get(&ip)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no PTR"));
        async move { name }
    }
}

fn set(names: &[String]) -> HashSet<&str> {
    names.iter().map(String::as_str).collect()
}

#[tokio::test]
async fn the_servers_are_the_reverse_names_of_the_addresses() {
    let dns = FakeDns::new(&[
        ("192.0.2.1", "de1.api.radio-browser.info."),
        ("2001:db8::1", "DE1.api.radio-browser.info"),
        ("192.0.2.2", "fi1.api.radio-browser.info"),
        // No PTR record: the system gives the address back.
        ("192.0.2.3", "192.0.2.3"),
        // A name outside the domain of radio-browser.
        ("192.0.2.4", "evil.example"),
    ]);
    let names = discover(&dns).await;
    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(
        set(&names),
        HashSet::from(["de1.api.radio-browser.info", "fi1.api.radio-browser.info"])
    );
}

#[tokio::test]
async fn without_an_answer_of_the_dns_the_fallback_list_serves() {
    let failing = FakeDns {
        addresses: Err(io::Error::new(io::ErrorKind::NotFound, "NXDOMAIN")),
        names: HashMap::new(),
    };
    let unnamed = FakeDns::new(&[("192.0.2.1", "192.0.2.1")]);
    for dns in [failing, unnamed] {
        let names = discover(&dns).await;
        assert_eq!(names.len(), FALLBACK.len());
        assert_eq!(set(&names), HashSet::from(FALLBACK));
    }
}

#[test]
fn the_order_is_random() {
    let sorted: Vec<u32> = (0..20).collect();
    let mut orders = HashSet::new();
    for _ in 0..10 {
        let mut items = sorted.clone();
        shuffle(&mut items);
        let mut back = items.clone();
        back.sort_unstable();
        assert_eq!(back, sorted, "a shuffle keeps every item");
        orders.insert(items);
    }
    // Ten equal orders of 20 items would come once in (20!)^9.
    assert!(orders.len() > 1);
    let mut empty: [u8; 0] = [];
    shuffle(&mut empty);
}
