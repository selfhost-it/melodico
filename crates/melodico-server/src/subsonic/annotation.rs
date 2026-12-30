//! Favorites, ratings and plays of the apps: `star`, `unstar`, `setRating`, `scrobble`
//! and `getNowPlaying`. They go through the services of the web app and send the same events, so a
//! rating given in an app shows in the web app and the other way round. See docs/subsonic.md,
//! "Favorites, ratings and plays".

use std::collections::HashMap;
use std::collections::hash_map::Entry::Vacant;
use std::time::{Duration, Instant};

use melodico_core::catalog::{self, Song};
use melodico_core::library::plays::{self, Play, Source};
use melodico_core::library::user_data::{self, Kind};
use melodico_core::now_playing::{Entry, State};
use melodico_core::users;
use serde_json::{Value, json};

use super::ids::{self, Id};
use super::response::{Code, Error, Payload, Reply, payload};
use super::{Params, contributor, items, listener};
use crate::AppState;
use crate::auth::CurrentUser;
use crate::library::user_data::changed;
use crate::session::now;

/// The song, album or artist that `text` names: error 70 for anything else.
fn target(text: &str) -> Result<(Kind, i64), Error> {
    match Id::parse(text)? {
        Id::Song(id) => Ok((Kind::Track, id)),
        Id::Album(id) => Ok((Kind::Album, id)),
        Id::Artist(id) => Ok((Kind::Artist, id)),
        other @ Id::Playlist(_) => Err(Error::new(Code::NotFound, format!("{other} not found"))),
    }
}

/// `star` (`on`) or `unstar`: the items of `id`, `albumId` and `artistId`, each repeatable,
/// become favorites of the user or stop being favorites.
pub(super) async fn star(state: &AppState, me: &CurrentUser, params: &Params, on: bool) -> Reply {
    let user = contributor(me, "add favorites")?;
    let mut targets = Vec::new();
    for name in ["id", "albumId", "artistId"] {
        for text in params.all(name) {
            targets.push(target(text)?);
        }
    }
    if targets.is_empty() {
        return Err(Error::missing("id"));
    }
    for (kind, id) in targets {
        user_data::favor(&state.db, user, kind, id, on).await?;
        changed(
            state,
            me,
            &json!({ "kind": kind, "id": id, "favorite": on }),
        );
    }
    Ok(Payload::new())
}

/// `setRating`: the rating (1 to 5) of the user on the item `id`; 0 removes it.
pub(super) async fn rate(state: &AppState, me: &CurrentUser, params: &Params) -> Reply {
    let user = contributor(me, "rate")?;
    let (kind, id) = target(params.require("id")?)?;
    let rating: u8 = params
        .number("rating")?
        .ok_or_else(|| Error::missing("rating"))?;
    let rating = (rating != 0).then_some(rating);
    user_data::rate(&state.db, user, kind, id, rating).await?;
    changed(
        state,
        me,
        &json!({ "kind": kind, "id": id, "rating": rating }),
    );
    Ok(Payload::new())
}

/// `scrobble`: with `submission` (the default) records a play of each song `id`, at its `time`
/// (Unix milliseconds) or now; with `submission=false` the last song plays now on the key `key`.
pub(super) async fn scrobble(
    state: &AppState,
    me: &CurrentUser,
    key: i64,
    params: &Params,
) -> Reply {
    let user = listener(me)?;
    let songs = ids::songs(params, "id")?;
    let Some(&last) = songs.last() else {
        return Err(Error::missing("id"));
    };
    let times: Vec<i64> = params
        .all("time")
        .into_iter()
        .map(|t| {
            t.parse()
                .map_err(|_| Error::new(Code::Generic, "the parameter time is not valid"))
        })
        .collect::<Result<_, _>>()?;
    let client = params.get("c");
    if params.get("submission") == Some("false") {
        let length = plays::duration(&state.db, last).await?;
        let entry = Entry {
            user_id: user,
            track_id: last,
            state: State::Playing,
            position_ms: 0,
            client: client.unwrap_or_default().to_owned(),
            updated_at: now(),
        };
        // The apps send no heartbeat: the entry lasts as long as the song (at least 90 s).
        let life = Duration::from_millis(u64::try_from(length).unwrap_or(0));
        let key = format!("app:{key}");
        state
            .now_playing
            .set_for(&key, Some(entry), Instant::now(), life);
        if let Some(root) = &state.music_dir
            && melodico_scanner::sync::upgrade::playing(&state.db, root, last)
                .await
                .is_err()
        {
            tracing::warn!(
                track = last,
                "could not check playing album document version"
            );
        }
        return Ok(Payload::new());
    }
    let now = now();
    for (i, &track) in songs.iter().enumerate() {
        // The apps scrobble a song they count as played, and do not say how long it played.
        let listened_ms = plays::duration(&state.db, track).await?;
        let played_at = times.get(i).map_or(now, |ms| ms.div_euclid(1000));
        let play = Play {
            user,
            track,
            played_at,
            listened_ms,
            source: Source::Subsonic,
            client,
        };
        plays::record(&state.db, &play, now).await?;
    }
    Ok(Payload::new())
}

/// `getNowPlaying`: what plays now on the devices of `user`, or of every user for an admin.
pub(super) async fn now_playing(state: &AppState, me: &CurrentUser, user: i64) -> Reply {
    let entries: Vec<Entry> = state
        .now_playing
        .list(Instant::now())
        .into_iter()
        .filter(|e| me.is_admin() || e.user_id == user)
        .collect();
    let ids: Vec<i64> = entries.iter().map(|e| e.track_id).collect();
    let songs: HashMap<i64, Song> = catalog::songs(&state.db, user, &ids)
        .await?
        .into_iter()
        .map(|s| (s.id, s))
        .collect();
    let mut names: HashMap<i64, String> = HashMap::new();
    let mut list: Vec<Value> = Vec::new();
    let now = now();
    for (n, e) in entries.iter().enumerate() {
        let Some(song) = songs.get(&e.track_id) else {
            continue;
        };
        if let Vacant(slot) = names.entry(e.user_id) {
            let found = users::by_id(&state.db, e.user_id).await;
            let name = found.map_err(Error::internal)?.map(|u| u.username);
            slot.insert(name.unwrap_or_default());
        }
        let mut entry = items::song(song);
        entry["username"] = names[&e.user_id].clone().into();
        entry["minutesAgo"] = ((now - e.updated_at).max(0) / 60).into();
        // The register has no number for a device: the place of the entry in the list.
        entry["playerId"] = (n + 1).into();
        entry["playerName"] = e.client.clone().into();
        list.push(entry);
    }
    Ok(payload(json!({ "nowPlaying": { "entry": list } })))
}
