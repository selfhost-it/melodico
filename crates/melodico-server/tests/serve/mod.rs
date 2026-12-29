//! `melodico serve` as a process, for the tests that need the real binary.

#![allow(dead_code, reason = "each test crate uses part of it")]

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tempfile::TempDir;

/// A port free right now on 127.0.0.1.
pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// A `melodico serve` on a free port, with a temporary data folder and a music folder that does not
/// exist. Dropping it kills the process.
pub struct Server {
    pub child: Child,
    /// The configured address or a free port on 127.0.0.1.
    pub listen: String,
    pub data_dir: TempDir,
}

impl Server {
    /// Starts it with the variables `env`; its logs go to a pipe.
    pub fn spawn(env: &[(&str, &str)]) -> Server {
        let listen = env
            .iter()
            .rev()
            .find(|(name, _)| *name == "MELODICO_LISTEN")
            .map_or_else(
                || format!("127.0.0.1:{}", free_port()),
                |(_, value)| value.to_string(),
            );
        let data_dir = tempfile::tempdir().unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_melodico"))
            .arg("serve")
            .env("MELODICO_DATA_DIR", data_dir.path())
            .env("MELODICO_MUSIC_DIR", data_dir.path().join("music"))
            .env("MELODICO_LISTEN", &listen)
            .envs(env.iter().copied())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        Server {
            child,
            listen,
            data_dir,
        }
    }

    /// `spawn`, then waits until it answers the health check.
    pub fn start(env: &[(&str, &str)]) -> Server {
        let server = Server::spawn(env);
        let start = Instant::now();
        while !server.healthy() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "the server did not start"
            );
            sleep(Duration::from_millis(100));
        }
        server
    }

    pub fn healthy(&self) -> bool {
        healthcheck(&self.listen) == 0
    }

    /// Stops it with SIGTERM: it must exit within 10 s.
    pub fn stop(&mut self) -> ExitStatus {
        let pid = self.child.id().to_string();
        let kill = Command::new("kill").args(["-TERM", &pid]).status();
        assert!(kill.unwrap().success());
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            sleep(Duration::from_millis(50));
        }
        panic!("not stopped within 10 s");
    }

    /// Its logs, once stopped.
    pub fn logs(&mut self) -> String {
        let mut logs = String::new();
        let mut stderr = self.child.stderr.take().unwrap();
        stderr.read_to_string(&mut logs).unwrap();
        logs
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

/// The exit code of `melodico healthcheck` for a server on `listen`.
pub fn healthcheck(listen: &str) -> i32 {
    Command::new(env!("CARGO_BIN_EXE_melodico"))
        .arg("healthcheck")
        .env("MELODICO_DATA_DIR", "/var/lib/melodico-test")
        .env("MELODICO_LISTEN", listen)
        .status()
        .unwrap()
        .code()
        .unwrap()
}

/// `GET path` on `address` over HTTP/1.1: the status, the head and the body.
pub fn get(address: &str, path: &str) -> io::Result<(u16, String, String)> {
    let mut stream = TcpStream::connect(address)?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    let (head, body) = response.split_once("\r\n\r\n").unwrap_or((&response, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .unwrap_or_default();
    Ok((status, head.to_owned(), body.to_owned()))
}
