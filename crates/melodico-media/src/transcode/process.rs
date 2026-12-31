//! An ffmpeg process: its output in chunks as the client takes them, its errors in the log. It is
//! killed when its stream is dropped, as when the client leaves, when it sends nothing for too long,
//! and when the client takes nothing for too long, so a stalled client never keeps its slot.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use futures_util::{Stream, stream};
use melodico_core::metrics::encoder::{Encoder, Outcome};
use melodico_core::metrics::slots::Permit;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, ChildStderr, ChildStdout, Command};
use tokio::sync::mpsc::{self, Receiver, Sender, error::SendTimeoutError};
use tokio::sync::{OwnedSemaphorePermit, oneshot};
use tokio::task::JoinHandle;

use super::source::{Source, read_error};

/// The most bytes of a chunk of output.
pub(super) const CHUNK: usize = 64 * 1024;
/// The bytes of stderr the log keeps.
const KEPT: usize = 4096;

/// A running ffmpeg.
struct Running {
    /// Killed when dropped.
    child: Child,
    stdout: ChildStdout,
    /// A failed read or the start of stderr. Always drain the pipe so ffmpeg can exit.
    stderr: JoinHandle<Vec<u8>>,
    source: Option<Source>,
    encoder: Encoder<'static>,
    /// How long ffmpeg may send nothing.
    idle: Duration,
    /// How long the client may take nothing.
    stalled: Duration,
    /// The slots of this transcode, of all and of its user, free when it drops.
    _slot: ([OwnedSemaphorePermit; 2], Permit),
}

/// Starts `ffmpeg` with `args`, which read `source`, in `slot`: its output, until it ends, fails or sends
/// nothing for `idle`, or the client takes nothing for `stalled`.
pub(super) fn run(
    ffmpeg: &Path,
    args: Vec<OsString>,
    (stdin, source): (Stdio, Source),
    slot: ([OwnedSemaphorePermit; 2], Permit),
    (idle, stalled): (Duration, Duration),
    mut encoder: Encoder<'static>,
) -> io::Result<impl Stream<Item = io::Result<Bytes>> + Send + 'static> {
    let mut child = Command::new(ffmpeg)
        .args(args)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    encoder.spawned();
    let stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");
    let running = Running {
        child,
        stdout,
        stderr: tokio::spawn(diagnostic(stderr)),
        source: Some(source),
        encoder,
        idle,
        stalled,
        _slot: slot,
    };
    // A task of its own moves the output, so its timers run even while nobody polls the stream.
    let (chunks, taken) = mpsc::channel(1);
    let (finished, pump) = oneshot::channel();
    tokio::spawn(running.pump(chunks, finished));
    Ok(stream::unfold(Some((taken, pump)), next))
}

/// The pump of a transcode and the chunks it sends.
type Flow = (Receiver<Bytes>, oneshot::Receiver<io::Result<()>>);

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

async fn notify_then_wait(
    finished: oneshot::Sender<io::Result<()>>,
    result: io::Result<()>,
    wait: impl Future<Output = ()>,
) {
    let _ = finished.send(result);
    wait.await;
}

impl Running {
    /// Sends the output to `chunks` until ffmpeg ends or fails, the stream is dropped, ffmpeg sends
    /// nothing for `idle` or the client takes nothing for `stalled`. Then ffmpeg is killed and the slot
    /// freed.
    async fn pump(mut self, chunks: Sender<Bytes>, finished: oneshot::Sender<io::Result<()>>) {
        let result = self.send(chunks).await;
        if self.child.id().is_some() {
            let _ = self.child.start_kill();
            // The receiver must observe timeouts even if a kernel read delays
            // child termination. Keep both permits and the gauge through reap.
            notify_then_wait(finished, result, async {
                let _ = self.child.wait().await;
                self.encoder.reaped();
            })
            .await;
        } else {
            drop(self);
            let _ = finished.send(result);
        }
    }

    async fn send(&mut self, chunks: Sender<Bytes>) -> io::Result<()> {
        loop {
            let mut chunk = BytesMut::with_capacity(CHUNK);
            let read = tokio::time::timeout(self.idle, self.stdout.read_buf(&mut chunk));
            let read = tokio::select! {
                read = read => read,
                () = chunks.closed() => return Ok(()),
            };
            match read {
                Ok(Ok(0)) => {
                    // Checking a damaged file can take many reads. Stop as soon as the client leaves.
                    return tokio::select! {
                        biased;
                        () = chunks.closed() => Ok(()),
                        result = self.end() => result,
                    };
                }
                Ok(Ok(_)) => self.encoder.output(),
                Ok(Err(e)) => {
                    self.encoder.outcome(Outcome::ReadError);
                    return Err(e);
                }
                Err(_) => {
                    self.encoder.outcome(Outcome::NoOutput);
                    let seconds = self.idle.as_secs_f64();
                    tracing::warn!(seconds, "ffmpeg sent no output: stopped");
                    let e = io::Error::new(io::ErrorKind::TimedOut, "ffmpeg sent no output");
                    return Err(e);
                }
            }
            match chunks.send_timeout(chunk.freeze(), self.stalled).await {
                Ok(()) => {}
                Err(SendTimeoutError::Closed(_)) => return Ok(()),
                Err(SendTimeoutError::Timeout(_)) => {
                    self.encoder.outcome(Outcome::SlowConsumer);
                    let seconds = self.stalled.as_secs_f64();
                    tracing::warn!(seconds, "the client took no output: stopped");
                    let e = io::Error::new(io::ErrorKind::TimedOut, "the client took no output");
                    return Err(e);
                }
            }
        }
    }

    /// Once the output ended: ok when ffmpeg exits well and read its file to the end, else an error, with
    /// the errors of ffmpeg in the log.
    async fn end(&mut self) -> io::Result<()> {
        let status = tokio::time::timeout(self.idle, self.child.wait())
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "ffmpeg did not exit"))
            .and_then(std::convert::identity)
            .inspect_err(|_| self.encoder.outcome(Outcome::ExitError))?;
        self.encoder.reaped();
        let errors = (&mut self.stderr).await.unwrap_or_default();
        let errors = String::from_utf8_lossy(&errors);
        let errors = errors.trim();
        if !status.success() {
            self.encoder.outcome(Outcome::ExitError);
            tracing::warn!(%status, errors, "ffmpeg failed");
            return Err(io::Error::other(format!("ffmpeg failed: {status}")));
        }
        let checked = self
            .source
            .take()
            .expect("checked once")
            .check(errors, self.idle)
            .await
            .inspect_err(
                |e| tracing::warn!(error = %e, errors, "ffmpeg could not read the whole file"),
            );
        self.encoder.outcome(if checked.is_ok() {
            Outcome::Success
        } else {
            Outcome::ReadError
        });
        checked
    }
}

/// Keep the start of stderr unless a later line explains a failed read. A damaged frame can
/// fill the log before the disk fails. Bound even an unterminated line and check the last one.
async fn diagnostic(stderr: ChildStderr) -> Vec<u8> {
    let mut stderr = stderr.chain(&b"\n"[..]);
    let mut kept = Vec::new();
    let mut line = VecDeque::with_capacity(KEPT);
    let mut buffer = [0; KEPT];
    while let Ok(n @ 1..) = stderr.read(&mut buffer).await {
        kept.extend_from_slice(&buffer[..n.min(KEPT - kept.len())]);
        for &byte in &buffer[..n] {
            if byte == b'\n' {
                if read_error(&String::from_utf8_lossy(line.make_contiguous())).is_some() {
                    let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
                    return line.into();
                }
                line.clear();
            } else {
                if line.len() == KEPT {
                    line.pop_front();
                }
                line.push_back(byte);
            }
        }
    }
    // A partial last line could turn "demuxing: Invalid data" into a read failure.
    if kept.len() == KEPT
        && let Some(last) = kept.iter().rposition(|&b| b == b'\n')
    {
        kept.truncate(last + 1);
    }
    kept
}

#[cfg(test)]
mod tests;
