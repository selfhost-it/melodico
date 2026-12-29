//! `OpenSubsonic` songLyrics v1: only local files and previously saved results.
use super::Params;
use super::ids::Id;
use super::response::{Code, Error, Reply, payload};
use crate::AppState;
use crate::library::lyrics;
use crate::settings::LyricsMode;
use serde_json::json;

pub(super) async fn by_song(state: &AppState, params: &Params) -> Reply {
    let Id::Song(id) = Id::parse(params.require("id")?)? else {
        return Err(Error::new(Code::NotFound, "not a song"));
    };
    let result = lyrics::offline(state, id, LyricsMode::Off).await?;
    let mut list = Vec::new();
    if !result.lines.is_empty() {
        let lines: Vec<_> = result
            .lines
            .into_iter()
            .map(|line| {
                let mut item = json!({"value": line.value});
                if let Some(start) = line.start {
                    item["start"] = start.into();
                }
                item
            })
            .collect();
        list.push(json!({"lang":"und","synced":result.synced,"line":lines}));
    }
    Ok(payload(json!({"lyricsList":{"structuredLyrics":list}})))
}
