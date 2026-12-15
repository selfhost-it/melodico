//! The accept loop of the server: HTTP/1.1 only, a time limit on the headers of each request and a
//! cap on the connections open at once, so that slow or idle clients cannot hold the server.

use std::future::Future;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::ConnectInfo;
use axum::extract::Request;
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use hyper_util::server::conn::auto::Builder;
use hyper_util::server::graceful::GracefulShutdown;
use hyper_util::service::TowerToHyperService;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tower::ServiceExt;

/// How long a client has to send the headers of a request, also while a connection waits idle for
/// its next request: a connection that sends nothing, or one byte now and then, is closed.
pub const HEADER_TIMEOUT: Duration = Duration::from_secs(30);
/// The connections open at once; the next ones wait in the queue of the listener. Under the 1024
/// files a process may open by default, so the database and the music files always find room.
pub const MAX_CONNECTIONS: usize = 512;

/// Serves `app` until `shutdown` completes. Then it accepts no new connection and gives the
/// requests in flight up to `grace` to finish.
///
/// # Errors
/// None for now: a connection that cannot be accepted is logged and skipped.
pub async fn serve(
    listener: TcpListener,
    app: Router,
    shutdown: impl Future<Output = ()> + Send + 'static,
    grace: Duration,
) -> io::Result<()> {
    // HTTP/2 without TLS (h2c) has no time limit on an idle connection; browsers and proxies speak
    // HTTP/1.1 to melodico.
    let mut builder = Builder::new(TokioExecutor::new()).http1_only();
    builder
        .http1()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_TIMEOUT);
    let builder = Arc::new(builder);
    let graceful = GracefulShutdown::new();
    let open = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    tokio::pin!(shutdown);
    loop {
        let accepted = tokio::select! {
            () = &mut shutdown => break,
            accepted = async {
                let permit = open.clone().acquire_owned().await.expect("never closed");
                (permit, listener.accept().await)
            } => accepted,
        };
        let (stream, address) = match accepted.1 {
            Ok(pair) => pair,
            Err(e) => {
                tracing::warn!(error = %e, "cannot accept a connection");
                // Out of files, for example: let the connections in flight end.
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let permit = accepted.0;
        let service = app.clone().map_request(move |mut request: Request<_>| {
            request.extensions_mut().insert(ConnectInfo(address));
            request
        });
        let watcher = graceful.watcher();
        let builder = builder.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let connection = builder.serve_connection_with_upgrades(
                TokioIo::new(stream),
                TowerToHyperService::new(service),
            );
            if let Err(e) = watcher.watch(connection.into_owned()).await {
                tracing::debug!(error = %e, client = %address, "connection ended");
            }
        });
    }
    drop(listener);
    tokio::select! {
        () = graceful.shutdown() => {}
        () = tokio::time::sleep(grace) => {
            tracing::warn!(grace_seconds = grace.as_secs_f64(), "requests still running after the grace period: closing them");
        }
    }
    Ok(())
}
