//! Shoutcast v1 servers answer `ICY 200 OK` in place of an HTTP status line, which reqwest
//! refuses. Their stream is asked again over a plain connection, which goes to a checked address
//! too ([`Outbound::connect`]); the head of the answer is read here.

use super::{Decision, ReadError};
use bytes::Bytes;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use url::{Position, Url};

use crate::outbound::{Outbound, READ_TIMEOUT};

/// hyper's reason for refusing a status line such as `ICY 200 OK`.
pub(super) const REFUSED: &str = "invalid HTTP version parsed";
/// The longest head of an answer.
const MAX_HEAD: usize = 16 * 1024;

/// The answer of a Shoutcast v1 server, after its head.
pub(super) struct Shoutcast {
    pub(super) headers: HeaderMap,
    stream: TcpStream,
    /// The bytes of the body that came with the head.
    first: Option<Bytes>,
}

impl Shoutcast {
    /// The next bytes of the body; `None` at its end. An error after 15 s without any.
    pub(super) async fn chunk(&mut self) -> Result<Option<Bytes>, ReadError> {
        if let Some(first) = self.first.take() {
            return Ok(Some(first));
        }
        let mut buffer = vec![0; 16 * 1024];
        let n = receive(&mut self.stream, &mut buffer).await?;
        buffer.truncate(n);
        Ok((n > 0).then(|| Bytes::from(buffer)))
    }
}

/// A GET of `url` (http only) asking for ICY metadata; an error unless the answer is `ICY 200`.
pub(super) async fn request(
    outbound: &Outbound,
    url: &Url,
    outcome: &mut Decision,
) -> Result<Shoutcast, String> {
    if url.scheme() != "http" {
        *outcome = Decision::Unsupported;
        return Err(format!("{url}: an ICY answer over {}", url.scheme()));
    }
    let mut stream = outbound.connect_checked(url).await.map_err(|error| {
        *outcome = if error.kind() == std::io::ErrorKind::TimedOut {
            Decision::Timeout
        } else {
            Decision::Network
        };
        error.to_string()
    })?;
    let host = &url[Position::BeforeHost..Position::BeforePath];
    let path = &url[Position::BeforePath..Position::AfterQuery];
    let version = env!("CARGO_PKG_VERSION");
    let request = format!(
        "GET {path} HTTP/1.0\r\nHost: {host}\r\nUser-Agent: melodico/{version}\r\n\
         Icy-MetaData: 1\r\n\r\n"
    );
    let sent = stream.write_all(request.as_bytes()).await;
    sent.map_err(|e| {
        *outcome = Decision::Network;
        format!("{url}: {e}")
    })?;
    let mut head = Vec::new();
    let end = loop {
        if let Some(end) = head.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
        if head.len() > MAX_HEAD {
            *outcome = Decision::InvalidSource;
            return Err(format!("{url}: a head too large"));
        }
        let mut buffer = [0; 4096];
        match receive(&mut stream, &mut buffer).await.map_err(|e| {
            *outcome = e.decision();
            e.message
        })? {
            0 => {
                *outcome = Decision::Network;
                return Err(format!("{url}: no answer"));
            }
            n => head.extend_from_slice(&buffer[..n]),
        }
    };
    let first = head.split_off(end + 4);
    let text = String::from_utf8_lossy(&head[..end]);
    let mut lines = text.split("\r\n");
    let status = lines.next().unwrap_or_default();
    if !status.starts_with("ICY 200 ") {
        *outcome = Decision::Network;
        return Err(format!("{url}: {status:?}"));
    }
    let mut headers = HeaderMap::new();
    for (name, value) in lines.filter_map(|line| line.split_once(':')) {
        let name = HeaderName::from_bytes(name.trim().as_bytes());
        if let (Ok(name), Ok(value)) = (name, HeaderValue::from_str(value.trim())) {
            headers.append(name, value);
        }
    }
    let first = (!first.is_empty()).then(|| Bytes::from(first));
    Ok(Shoutcast {
        headers,
        stream,
        first,
    })
}

/// Reads into `buffer`: the bytes read, 0 at the end. An error after 15 s without any.
async fn receive(stream: &mut TcpStream, buffer: &mut [u8]) -> Result<usize, ReadError> {
    match timeout(READ_TIMEOUT, stream.read(buffer)).await {
        Ok(read) => read.map_err(|e| ReadError {
            message: e.to_string(),
            timeout: false,
        }),
        Err(_) => Err(ReadError {
            message: "nothing from the station for 15 s".to_owned(),
            timeout: true,
        }),
    }
}

#[cfg(test)]
mod tests;
