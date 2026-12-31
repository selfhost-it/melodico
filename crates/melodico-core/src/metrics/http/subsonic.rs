//! Logical Subsonic outcomes, including errors inside successful HTTP responses.
use prometheus_client::encoding::EncodeLabelSet;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;

use super::Metrics;

#[derive(Clone, Debug, Hash, PartialEq, Eq, EncodeLabelSet)]
pub(super) struct Call {
    operation: &'static str,
    result: &'static str,
}

pub(super) type Calls = Family<Call, Counter>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubsonicResult {
    Ok,
    Auth,
    Forbidden,
    Missing,
    Invalid,
    Busy,
    Internal,
    Other,
}

impl Metrics {
    /// Record a logical response. Discard client-supplied method names.
    pub fn subsonic(&self, method: &str, outcome: SubsonicResult) {
        use SubsonicResult as R;
        let result = match outcome {
            R::Ok => "ok",
            R::Auth => "auth",
            R::Forbidden => "forbidden",
            R::Missing => "missing",
            R::Invalid => "invalid",
            R::Busy => "busy",
            R::Internal => "internal",
            R::Other => "other",
        };
        let operation = match method {
            "search2" | "search3" => "search",
            "stream" | "download" | "hls.m3u8" => "audio",
            "getCoverArt" | "getAvatar" => "cover",
            "scrobble"
            | "star"
            | "unstar"
            | "setRating"
            | "getPlayQueue"
            | "getPlayQueueByIndex"
            | "savePlayQueue"
            | "savePlayQueueByIndex"
            | "getBookmarks"
            | "createBookmark"
            | "deleteBookmark"
            | "createPlaylist"
            | "updatePlaylist"
            | "deletePlaylist" => "sync",
            "getMusicFolders"
            | "getInternetRadioStations"
            | "getIndexes"
            | "getArtists"
            | "getArtist"
            | "getMusicDirectory"
            | "getGenres"
            | "getAlbum"
            | "getLyricsBySongId"
            | "getSong"
            | "getAlbumList"
            | "getAlbumList2"
            | "getRandomSongs"
            | "getSongsByGenre"
            | "getStarred"
            | "getStarred2"
            | "getTopSongs"
            | "getSimilarSongs"
            | "getSimilarSongs2"
            | "getArtistInfo"
            | "getArtistInfo2"
            | "getAlbumInfo"
            | "getAlbumInfo2"
            | "getPlaylists"
            | "getPlaylist"
            | "getNowPlaying" => "catalog",
            _ => "other",
        };
        self.http
            .subsonic
            .get_or_create(&Call { operation, result })
            .inc();
    }
}
