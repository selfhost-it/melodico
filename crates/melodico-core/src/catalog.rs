//! The library as the apps of the Subsonic API read it: songs, albums and artists by id,
//! with what the user did with them, and the lists that the apps browse. A list finds the ids of its
//! items first, then [`songs`], [`albums`] or [`artists`] read those items in that order. Missing
//! tracks and albums without a present track are left out, as in `crate::library`. See
//! docs/subsonic.md.

mod browse;
mod items;
mod lists;
mod search;

pub use browse::{album_song_ids, artist_album_ids, last_modified, main_artist_ids};
pub use items::{Album, Artist, Song, albums, artists, song_batches, songs};
pub use lists::{
    AlbumList, Seed, album_list, genre_songs, random_songs, similar_artists, similar_songs,
    starred, top_songs,
};
pub use search::search;

/// Unix seconds of the SQL column `$column` as ISO 8601 in UTC, the dates of the apps.
macro_rules! iso {
    ($column:literal) => {
        concat!("strftime('%Y-%m-%dT%H:%M:%SZ', ", $column, ", 'unixepoch')")
    };
}
pub(crate) use iso;

/// The artists the library shows: with an album, a track or a guest appearance among the present
/// tracks. The SQL condition on the table `artists` as `ar`.
macro_rules! present_artist {
    () => {
        "(ar.album_count > 0 OR ar.track_count > 0 OR ar.featured_count > 0)"
    };
}
pub(crate) use present_artist;

#[cfg(test)]
mod tests;
