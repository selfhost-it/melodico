//! An ffmpeg process: its output in chunks as the client takes them, its errors in the log. It is
//! killed when its stream is dropped, as when the client leaves, when it sends nothing for too long,
//! and when the client takes nothing for too long, so a stalled client never keeps its slot.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use futures_util::{Stream, stream};
use tokio::io::AsyncReadExt;
use tokio::process::{Child, ChildStderr, ChildStdout, Command};
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::mpsc::{self, Receiver, Sender, error::SendTimeoutError};
use tokio::task::JoinHandle;

/// The most bytes of a chunk of output.
const CHUNK: usize = 64 * 1024;
/// The bytes of stderr the log keeps.
const KEPT: u64 = 4096;

/// A running ffmpeg.
struct Running {
    /// Killed when dropped.
    child: Child,
    stdout: ChildStdout,
    /// The start of stderr, read as ffmpeg writes it, so a long one never blocks it.
    stderr: JoinHandle<Vec<u8>>,
    idle: Duration,
    /// The slots of this transcode, of all and of its user, free when it drops.
    _slot: [OwnedSemaphorePermit; 2],
}

/// Starts `ffmpeg` with `args` in `slot`: its output, until it ends, fails, or it or the client goes
/// `idle`.
pub(super) fn run(
    ffmpeg: &Path,
    args: Vec<OsString>,
    stdin: Stdio,
    slot: [OwnedSemaphorePermit; 2],
    idle: Duration,
) -> io::Result<impl Stream<Item = io::Result<Bytes>> + Send + 'static> {
    let mut child = Command::new(ffmpeg)
        .args(args)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");
    let running = Running {
        child,
        stdout,
        stderr: tokio::spawn(start_of(stderr)),
        idle,
        _slot: slot,
    };
    // A task of its own moves the output, so its timers run even while nobody polls the stream.
    let (chunks, taken) = mpsc::channel(1);
    let pump = tokio::spawn(running.pump(chunks));
    Ok(stream::unfold(Some((taken, pump)), next))
}

/// The pump of a transcode and the chunks it sends.
type Flow = (Receiver<Bytes>, JoinHandle<io::Result<()>>);

/// The next chunk; at the end, the error of the pump if any.
async fn next(flow: Option<Flow>) -> Option<(io::Result<Bytes>, Option<Flow>)> {
    let (mut taken, pump) = flow?;
    if let Some(chunk) = taken.recv().await {
        return Some((Ok(chunk), Some((taken, pump))));
    }
    match pump.await {
        Ok(Ok(())) => None,
        Ok(Err(e)) => Some((Err(e), None)),
        Err(e) => Some((Err(io::Error::other(e)), None)),
    }
}

impl Running {
    /// Sends the output to `chunks` until ffmpeg ends or fails, the stream is dropped, or ffmpeg
    /// sends nothing or the client takes nothing for `idle`. Then ffmpeg is killed and the slot freed.
    async fn pump(mut self, chunks: Sender<Bytes>) -> io::Result<()> {
        let seconds = self.idle.as_secs_f64();
        loop {
            let mut chunk = BytesMut::with_capacity(CHUNK);
            let read = tokio::time::timeout(self.idle, self.stdout.read_buf(&mut chunk));
            let read = tokio::select! {
                read = read => read,
                () = chunks.closed() => return Ok(()),
            };
            match read {
                Ok(Ok(0)) => return self.end().await,
                Ok(Ok(_)) => {}
                Ok(Err(e)) => return Err(e),
                Err(_) => {
                    tracing::warn!(seconds, "ffmpeg sent no output: stopped");
                    let e = io::Error::new(io::ErrorKind::TimedOut, "ffmpeg sent no output");
                    return Err(e);
                }
            }
            match chunks.send_timeout(chunk.freeze(), self.idle).await {
                Ok(()) => {}
                Err(SendTimeoutError::Closed(_)) => return Ok(()),
                Err(SendTimeoutError::Timeout(_)) => {
                    tracing::warn!(seconds, "the client took no output: stopped");
                    let e = io::Error::new(io::ErrorKind::TimedOut, "the client took no output");
                    return Err(e);
                }
            }
        }
    }

    /// Once the output ended: ok when ffmpeg exits well, else an error, with its errors in the log.
    async fn end(mut self) -> io::Result<()> {
        let status = tokio::time::timeout(self.idle, self.child.wait())
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "ffmpeg did not exit"))??;
        if status.success() {
            return Ok(());
        }
        let errors = (&mut self.stderr).await.unwrap_or_default();
        let errors = String::from_utf8_lossy(&errors);
        tracing::warn!(%status, errors = errors.trim(), "ffmpeg failed");
        Err(io::Error::other(format!("ffmpeg failed: {status}")))
    }
}

/// The first [`KEPT`] bytes of `stderr`; the rest is read and dropped.
async fn start_of(mut stderr: ChildStderr) -> Vec<u8> {
    let mut kept = Vec::new();
    let _ = (&mut stderr).take(KEPT).read_to_end(&mut kept).await;
    let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
    kept
}
