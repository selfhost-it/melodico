//! The scan of the library in the apps: `getScanStatus` and `startScan`, on the scan of
//! the web app ("Scansiona ora"). See docs/subsonic.md, "Scan".

use melodico_core::access::Permission;
use melodico_core::jobs::{StartError, Trigger};
use melodico_scanner::job::{self, KIND};
use serde_json::json;

use super::response::{Code, Error, Reply, payload};
use crate::AppState;
use crate::auth::CurrentUser;

/// `getScanStatus`: whether a scan runs, and the files of the running scan, else of the last one.
pub(super) async fn status(state: &AppState) -> Reply {
    let scans = job::state(&state.db).await.map_err(Error::internal)?;
    let run = scans.running.as_ref().or(scans.last.as_ref());
    let count = run.and_then(|r| r.counters["files"].as_i64());
    Ok(payload(json!({
        "scanStatus": { "scanning": scans.running.is_some(), "count": count.unwrap_or(0) },
    })))
}

/// `startScan`: a scan of the whole music folder, with the permission `start_scan` (else error
/// 50), unless one runs; then its status.
pub(super) async fn start(state: &AppState, me: &CurrentUser) -> Reply {
    if !me.access.permissions.contains(Permission::StartScan) {
        return Err(Error::new(
            Code::NotAuthorized,
            "starting a scan needs the permission start_scan",
        ));
    }
    match state.jobs.start(KIND, Trigger::User(me.user_id)).await {
        Ok(_) | Err(StartError::AlreadyRunning(_)) => {}
        Err(e) => return Err(Error::internal(format!("cannot start the scan: {e:?}"))),
    }
    status(state).await
}
