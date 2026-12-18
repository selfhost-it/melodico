//! Songs, albums, artists and playlists as the apps read them: the fields of Subsonic 1.16.1 and
//! those of `OpenSubsonic` (`artists`, `albumArtists`, `displayArtist`, `genres`, `bitDepth`,
//! `samplingRate`, `channelCount`, `played`, `readonly`...). A field without a value is left out.

use melodico_core::catalog::{Album, Artist, Song};
use melodico_core::library::Named;
use melodico_core::playlists::Summary;
use melodico_media::original::content_type;
use serde_json::{Value, json};

use super::ids::Id;

/// `value` without its null fields.
pub(super) fn compact(value: Value) -> Value {
    match value {
        Value::Object(mut fields) => {
            fields.retain(|_, field| !field.is_null());
            Value::Object(fields)
        }
        other => other,
    }
}

/// Milliseconds as whole seconds, rounded.
pub(super) fn seconds(ms: i64) -> i64 {
    (ms + 500) / 1000
}

fn named(id: Id, name: &str) -> Value {
    json!({ "id": id.to_string(), "name": name })
}

fn names(list: &[Named]) -> String {
    let names: Vec<&str> = list.iter().map(|n| n.name.as_str()).collect();
    names.join(", ")
}

/// A song, as a `Child` of Subsonic.
pub(super) fn song(s: &Song) -> Value {
    let display = if s.guests.is_empty() {
        names(&s.artists)
    } else {
        format!("{} feat. {}", names(&s.artists), names(&s.guests))
    };
    let artists: Vec<Value> = s
        .artists
        .iter()
        .chain(&s.guests)
        .map(|a| named(Id::Artist(a.id), &a.name))
        .collect();
    let album_artists: Vec<Value> = s
        .album_artist_id
        .zip(s.album_artist.as_deref())
        .map(|(id, name)| named(Id::Artist(id), name))
        .into_iter()
        .collect();
    let album = Id::Album(s.album_id).to_string();
    // The extension of the file, as the apps expect it.
    let suffix = s.path.rsplit_once('.').map(|(_, ext)| ext.to_lowercase());
    compact(json!({
        "id": Id::Song(s.id).to_string(),
        "parent": album,
        "isDir": false,
        "title": s.title,
        "album": s.album,
        "artist": display,
        "track": s.number,
        "year": s.year,
        "genre": s.genres.first().map(|g| &g.name),
        "coverArt": s.cover.then(|| album.clone()),
        "size": s.file_size,
        "contentType": content_type(&s.container),
        "suffix": suffix,
        "duration": seconds(s.duration_ms),
        "bitRate": s.bitrate,
        "bitDepth": s.bit_depth,
        "samplingRate": s.sample_rate,
        "channelCount": s.channels,
        "path": s.path,
        "playCount": s.plays,
        "played": s.played,
        "discNumber": s.disc,
        "created": s.created,
        "albumId": album,
        "artistId": s.artists.first().map(|a| Id::Artist(a.id).to_string()),
        "type": "music",
        "mediaType": "song",
        "isVideo": false,
        "userRating": s.rating,
        "starred": s.starred,
        "artists": artists,
        "displayArtist": display,
        "albumArtists": album_artists,
        "displayAlbumArtist": s.album_artist,
        "genres": s.genres.iter().map(|g| json!({ "name": g.name })).collect::<Vec<_>>(),
    }))
}

/// An album: an `AlbumID3` with `id3`, else a folder (a `Child` that is a directory).
pub(super) fn album(a: &Album, id3: bool) -> Value {
    let id = Id::Album(a.id).to_string();
    let artist_id = a.artist_id.map(|artist| Id::Artist(artist).to_string());
    let artists: Vec<Value> = a
        .artist_id
        .zip(a.artist.as_deref())
        .map(|(artist, name)| named(Id::Artist(artist), name))
        .into_iter()
        .collect();
    let mut fields = json!({
        "id": id,
        "artist": a.artist,
        "artistId": artist_id,
        "year": a.year,
        "genre": a.genre,
        "coverArt": a.cover.then(|| id.clone()),
        "songCount": a.songs,
        "duration": seconds(a.duration_ms),
        "playCount": a.plays,
        "played": a.played,
        "created": a.created,
        "starred": a.starred,
        "userRating": a.rating,
        "isCompilation": a.compilation,
        "artists": artists,
        "displayArtist": a.artist,
        "genres": a.genres.iter().map(|g| json!({ "name": g })).collect::<Vec<_>>(),
    });
    let extra = if id3 {
        json!({ "name": a.title })
    } else {
        json!({ "parent": artist_id, "isDir": true, "title": a.title, "album": a.title })
    };
    if let (Value::Object(fields), Value::Object(extra)) = (&mut fields, extra) {
        fields.extend(extra);
    }
    compact(fields)
}

/// A playlist that `owner` (a username) owns, with `songs` of `duration_ms` in all: a
/// `Playlist` of Subsonic. A smart playlist, and one shared by another user, are `readonly`; the
/// comment of a smart one is "Smart".
pub(super) fn playlist(p: &Summary, owner: &str, songs: i64, duration_ms: i64) -> Value {
    let smart = p.kind == "smart";
    let comment = if smart {
        "Smart"
    } else {
        p.description.as_str()
    };
    let id = Id::Playlist(p.id).to_string();
    compact(json!({
        "id": &id,
        "name": p.name,
        "comment": (!comment.is_empty()).then_some(comment),
        "owner": owner,
        "public": p.shared,
        "songCount": songs,
        "duration": seconds(duration_ms),
        "created": iso(p.created_at),
        "changed": iso(p.updated_at),
        "coverArt": p.cover_hash.is_some().then_some(&id),
        "readonly": smart || !p.mine,
    }))
}

/// Unix seconds as ISO 8601 in UTC, as the other dates.
pub(super) fn iso(seconds: i64) -> Option<String> {
    jiff::Timestamp::from_second(seconds)
        .ok()
        .map(|t| t.to_string())
}

/// An artist: the same fields for an `Artist` of the indexes and an `ArtistID3`.
pub(super) fn artist(a: &Artist) -> Value {
    let id = Id::Artist(a.id).to_string();
    compact(json!({
        "id": id,
        "name": a.name,
        "albumCount": a.albums,
        "coverArt": a.image.then(|| id.clone()),
        "starred": a.starred,
        "userRating": a.rating,
    }))
}
