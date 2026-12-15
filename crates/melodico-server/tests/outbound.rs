//! At start melodico opens no connection to the outside: only its listeners, and the connections of
//! its clients over loopback.
//!
//! shortcut: the test samples the sockets of the process every 2 ms, so a connection that opens and
//! closes between two samples escapes it; trace connect(2) instead (strace or seccomp) when a
//! network client joins the binary.

mod serve;

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serve::{Server, free_port};

/// The TCP and UDP sockets of the process `pid`: whether UDP, and the remote address.
fn sockets(pid: u32) -> Vec<(bool, IpAddr)> {
    let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
        return Vec::new();
    };
    let inodes: HashSet<String> = fds
        .flatten()
        .filter_map(|fd| {
            let target = std::fs::read_link(fd.path()).ok()?;
            let inode = target
                .to_str()?
                .strip_prefix("socket:[")?
                .strip_suffix(']')?;
            Some(inode.to_owned())
        })
        .collect();
    let mut sockets = Vec::new();
    for table in ["tcp", "tcp6", "udp", "udp6"] {
        let Ok(text) = std::fs::read_to_string(format!("/proc/{pid}/net/{table}")) else {
            continue;
        };
        // sl local_address rem_address st tx:rx tr:when retrnsmt uid timeout inode
        for line in text.lines().skip(1) {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() > 9 && inodes.contains(fields[9]) {
                let (remote, _port) = fields[2].split_once(':').unwrap();
                sockets.push((table.starts_with("udp"), address(remote)));
            }
        }
    }
    sockets
}

/// An address of /proc/net: 32-bit words in hex, each in the byte order of the host.
fn address(hex: &str) -> IpAddr {
    let bytes: Vec<u8> = hex
        .as_bytes()
        .chunks(8)
        .flat_map(|word| {
            let word = std::str::from_utf8(word).unwrap();
            u32::from_str_radix(word, 16).unwrap().to_ne_bytes()
        })
        .collect();
    match <[u8; 4]>::try_from(bytes.as_slice()) {
        Ok(v4) => IpAddr::V4(Ipv4Addr::from(v4)),
        Err(_) => IpAddr::V6(Ipv6Addr::from(
            <[u8; 16]>::try_from(bytes.as_slice()).unwrap(),
        )),
    }
}

#[test]
fn the_app_opens_no_outbound_connection_at_start() {
    let metrics = format!("127.0.0.1:{}", free_port());
    let mut server = Server::spawn(&[
        ("MELODICO_METRICS__ENABLED", "true"),
        ("MELODICO_METRICS__LISTEN", &metrics),
    ]);
    let pid = server.child.id();
    let start = Instant::now();
    let mut healthy: Option<Instant> = None;
    let mut most = 0;
    // From the start until a second after the first answer: the jobs due at start run then.
    while healthy.is_none_or(|at| at.elapsed() < Duration::from_secs(1)) {
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "the server did not start"
        );
        let sockets = sockets(pid);
        most = most.max(sockets.len());
        for (udp, remote) in sockets {
            assert!(!udp, "a UDP socket");
            let remote = remote.to_canonical();
            assert!(
                remote.is_loopback() || remote.is_unspecified(),
                "a connection to {remote}"
            );
        }
        if healthy.is_none() && server.healthy() {
            healthy = Some(Instant::now());
        }
        sleep(Duration::from_millis(2));
    }
    assert!(most >= 2, "the two listeners were not seen");
    assert!(server.stop().success());
}

#[test]
fn addresses_of_proc_net_parse() {
    // 127.0.0.1 as the kernel prints it: the bytes in memory, read as a u32 of the host.
    let loopback = format!("{:08X}", u32::from_ne_bytes([127, 0, 0, 1]));
    assert_eq!(address(&loopback), IpAddr::from([127, 0, 0, 1]));
    assert_eq!(
        address(&"0".repeat(32)),
        IpAddr::from(Ipv6Addr::UNSPECIFIED)
    );
}
