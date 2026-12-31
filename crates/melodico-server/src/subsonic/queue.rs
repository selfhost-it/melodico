//! The play queue of the apps: `getPlayQueue` and `savePlayQueue`, and those of the
//! extension `indexBasedQueue`, `getPlayQueueByIndex` and `savePlayQueueByIndex`. The queue is
//! that of the web app (`melodico_core::queue`): saved in an app, it comes back in the browser, and
//! the other way round. See docs/subsonic.md, "Queue".

use melodico_core::catalog;
use melodico_core::queue::{self, NewQueue};
use melodico_core::users;
use serde_json::json;

use super::Params;
use super::ids::{self, Id};
use super::items::{self, iso};
use super::response::{Code, Error, Payload, Reply};
use crate::AppState;

/// `getPlayQueue`, or `getPlayQueueByIndex` (`by_index`): the saved queue of `user` with its
/// songs; nothing before a client saves one.
pub(super) async fn get(state: &AppState, user: i64, by_index: bool) -> Reply {
    let saved = queue::load(&state.db, user).await?;
    let Some(changed) = saved.updated_at else {
        return Ok(Payload::new());
    };
    let found = users::by_id(&state.db, user).await;
    let username = found.map_err(Error::internal)?.map(|u| u.username);
    let ids: Vec<i64> = saved.tracks.iter().map(|t| t.id).collect();
    let songs = catalog::songs(&state.db, user, &ids).await?;
    let mut fields = json!({
        "username": username.unwrap_or_default(),
        "changed": iso(changed),
        "changedBy": saved.changed_by,
        "position": saved.position_ms,
        "entry": songs.iter().map(items::song).collect::<Vec<_>>(),
    });
    let current = usize::try_from(saved.current_index).ok();
    if let Some(track) = current.and_then(|i| saved.tracks.get(i)) {
        if by_index {
            fields["currentIndex"] = saved.current_index.into();
        } else {
            fields["current"] = Id::Song(track.id).to_string().into();
        }
    }
    let name = if by_index {
        "playQueueByIndex"
    } else {
        "playQueue"
    };
    let mut answer = Payload::new();
    answer.insert(name.to_owned(), fields);
    Ok(answer)
}

/// Error 10 with `message`, as `OpenSubsonic` answers a current song outside the queue.
fn outside(message: &str) -> Error {
    Error::new(Code::MissingParameter, message)
}

/// `savePlayQueue`, or `savePlayQueueByIndex` (`by_index`): the songs `id`, the current one
/// (`current`, or `currentIndex` from 0) and `position` in it, in milliseconds, replace the queue
/// of `user`; `client` is the app. No song empties it.
pub(super) async fn save(
    state: &AppState,
    user: i64,
    params: &Params,
    client: &str,
    by_index: bool,
) -> Reply {
    let track_ids = ids::songs(params, "id")?;
    let position_ms = params.number("position")?.unwrap_or(0);
    let current_index = if track_ids.is_empty() {
        0
    } else if by_index {
        let index: i64 = params
            .number("currentIndex")?
            .ok_or_else(|| Error::missing("currentIndex"))?;
        let len = i64::try_from(track_ids.len()).unwrap_or(i64::MAX);
        if !(0..len).contains(&index) {
            return Err(outside("currentIndex is not a song of the queue"));
        }
        index
    } else {
        let current = match Id::parse(params.require("current")?)? {
            Id::Song(id) => id,
            other => return Err(Error::new(Code::NotFound, format!("{other} not found"))),
        };
        let index = track_ids.iter().position(|&id| id == current);
        let index = index.ok_or_else(|| outside("current is not a song of the queue"))?;
        i64::try_from(index).unwrap_or(0)
    };
    let new = NewQueue {
        track_ids,
        current_index,
        position_ms,
        client_id: None,
        sequence: None,
        automatic: false,
    };
    queue::save_from_app(&state.db, user, &new, client).await?;
    Ok(Payload::new())
}
