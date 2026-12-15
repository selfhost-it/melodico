use std::net::IpAddr;

use axum::http::{HeaderMap, HeaderValue};
use ipnet::IpNet;

use super::{Place, client_ip};

/// The client's address for a request from `peer` with `headers`, behind the proxies
/// `127.0.0.1/32`, `::1/128` and `10.0.0.0/8`.
fn client(peer: &str, headers: &[(&'static str, &str)]) -> IpAddr {
    let mut map = HeaderMap::new();
    for (name, value) in headers {
        map.append(*name, HeaderValue::from_str(value).unwrap());
    }
    let trusted: Vec<IpNet> = ["127.0.0.1/32", "::1/128", "10.0.0.0/8"]
        .iter()
        .map(|network| network.parse().unwrap())
        .collect();
    client_ip(peer.parse().unwrap(), &map, &trusted)
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

const FORWARDED: [(&str, &str); 1] = [("x-forwarded-for", "203.0.113.7")];

#[test]
fn an_untrusted_peer_is_the_client_whatever_it_forwards() {
    assert_eq!(client("198.51.100.9", &FORWARDED), ip("198.51.100.9"));
}

#[test]
fn a_trusted_proxy_tells_the_client_ip() {
    assert_eq!(client("127.0.0.1", &FORWARDED), ip("203.0.113.7"));
}

#[test]
fn in_a_chain_of_proxies_the_last_untrusted_address_is_the_client() {
    // The client forged 198.51.100.1; 10.0.0.2 is a proxy of the house.
    let chain = [("x-forwarded-for", "198.51.100.1, 203.0.113.7, 10.0.0.2")];
    assert_eq!(client("127.0.0.1", &chain), ip("203.0.113.7"));
    let lines = [
        ("x-forwarded-for", "198.51.100.1"),
        ("x-forwarded-for", "203.0.113.7,10.0.0.2"),
    ];
    assert_eq!(client("127.0.0.1", &lines), ip("203.0.113.7"));
    // Only proxies: the first of them.
    let proxies = [("x-forwarded-for", "10.0.0.3, 10.0.0.2")];
    assert_eq!(client("127.0.0.1", &proxies), ip("10.0.0.3"));
    // What is not an address stops the walk at the last trusted proxy.
    let odd = [("x-forwarded-for", "203.0.113.7, unknown")];
    assert_eq!(client("127.0.0.1", &odd), ip("127.0.0.1"));
    assert_eq!(client("10.0.0.2", &[]), ip("10.0.0.2"));
}

#[test]
fn ipv6_mapped_addresses_and_ports_are_understood() {
    let cases = [
        ("::1", "2001:db8::7", "2001:db8::7"),
        ("::1", "[2001:db8::7]:443", "2001:db8::7"),
        ("127.0.0.1", "203.0.113.7:51000", "203.0.113.7"),
        ("2001:db8::9", "203.0.113.7", "2001:db8::9"),
        // A dual-stack listener sees IPv4 peers mapped in IPv6.
        ("::ffff:127.0.0.1", "::ffff:203.0.113.7", "203.0.113.7"),
        ("::ffff:198.51.100.9", "203.0.113.7", "198.51.100.9"),
    ];
    for (peer, forwarded, expected) in cases {
        let seen = client(peer, &[("x-forwarded-for", forwarded)]);
        assert_eq!(seen, ip(expected), "{peer} forwarding {forwarded}");
    }
}

#[test]
fn home_networks_tell_home_from_away() {
    let home: Vec<IpNet> = ["192.168.1.0/24", "100.64.0.0/10", "fd00::/8"]
        .iter()
        .map(|network| network.parse().unwrap())
        .collect();
    let cases = [
        ("192.168.1.20", Place::Home),
        ("100.101.102.103", Place::Home),
        ("fd00::20", Place::Home),
        ("::ffff:192.168.1.20", Place::Home),
        ("192.168.2.20", Place::Away),
        ("203.0.113.7", Place::Away),
        ("2001:db8::7", Place::Away),
        ("::ffff:203.0.113.7", Place::Away),
    ];
    for (address, place) in cases {
        assert_eq!(Place::of(ip(address), &home), place, "{address}");
    }
}
