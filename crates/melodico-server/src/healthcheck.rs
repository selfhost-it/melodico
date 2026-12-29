//! `melodico healthcheck`: asks the local server for `/healthz`, with no HTTP client library.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(5);

/// Only wildcard listeners need a substitute destination, in the same address family.
fn destination(listen: SocketAddr) -> SocketAddr {
    if !listen.ip().is_unspecified() {
        listen
    } else if listen.is_ipv4() {
        SocketAddr::from((Ipv4Addr::LOCALHOST, listen.port()))
    } else {
        SocketAddr::from((Ipv6Addr::LOCALHOST, listen.port()))
    }
}

/// True when the configured listener answers 200 on `/healthz` within a few seconds.
pub fn healthcheck(listen: SocketAddr) -> bool {
    let address = destination(listen);
    let Ok(mut stream) = TcpStream::connect_timeout(&address, TIMEOUT) else {
        return false;
    };
    let mut status = [0; 12];
    stream.set_read_timeout(Some(TIMEOUT)).is_ok()
        && stream.set_write_timeout(Some(TIMEOUT)).is_ok()
        && write!(
            stream,
            "GET /healthz HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
        )
        .is_ok()
        && stream.read_exact(&mut status).is_ok()
        && &status == b"HTTP/1.1 200"
}

#[cfg(test)]
mod tests;
