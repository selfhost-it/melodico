//! The Home page: the rhythm of listening, this week, the artist and the album of the
//! month, the album to resume, the last radio, the albums added and the playlists of the user, in
//! one request. Days, weeks and months follow the time zone of the user. See docs/library-api.md,
//! "Home".

mod clock;
mod listening;
mod shelves;

use serde::Serialize;

pub use clock::Clock;
pub use listening::{MonthArtist, Peak, Period, Rhythm, Week};
pub use shelves::{HomeAlbum, MonthAlbum, Resume, Welcome};

use crate::db::Db;
use crate::library::Error;
use crate::playlists;
use crate::radio::history::{self, Listen};

/// The albums of "Aggiunti di recente".
pub const ADDED: i64 = 5;
/// The playlists of "Le tue playlist".
pub const PLAYLISTS: usize = 4;

/// The libraries of the user that the Home shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sections {
    pub music: bool,
    pub radio: bool,
}

/// The data of the Home page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Home {
    pub rhythm: Rhythm,
    pub week: Week,
    /// "Artista del mese": the most played this calendar month; null without plays.
    pub artist_of_month: Option<MonthArtist>,
    /// "Album del mese": the most played this calendar month; null without plays.
    pub album_of_month: Option<MonthAlbum>,
    /// "Riprendi": the album of the saved queue, when it holds the whole album and did not play
    /// it to its end.
    pub resume: Option<Resume>,
    /// "Ultima radio": the station started last; null without one or without the radio library.
    pub last_radio: Option<Listen>,
    /// "Aggiunti di recente": the latest first.
    pub recently_added: Vec<HomeAlbum>,
    /// "Le tue playlist": the user's own, the last changed first.
    pub playlists: Vec<playlists::Summary>,
    pub welcome: Welcome,
}

/// The Home of `user` at the time of `clock`. Without the music library only the radio is there.
pub async fn home(db: &Db, user: i64, clock: &Clock, sections: Sections) -> Result<Home, Error> {
    let radio = async {
        if !sections.radio {
            return Ok(None);
        }
        let mut last = history::recent(db, user, 1)
            .await
            .map_err(Error::Internal)?;
        Ok(last.pop())
    };
    if !sections.music {
        let last_radio = radio.await?;
        return Ok(Home {
            last_radio,
            ..Home::default()
        });
    }
    let lists = async {
        playlists::recent_mine(db, user, PLAYLISTS)
            .await
            .map_err(|e| Error::Internal(format!("home playlists: {e:?}")))
    };
    // Each part on a read connection of its own.
    let (rhythm, week, (artist_of_month, top_album), last, added, welcome, playlists, last_radio) =
        tokio::try_join!(
            listening::rhythm(db, user, clock),
            listening::week(db, user, clock),
            listening::month(db, user, clock),
            shelves::last_played(db, user),
            shelves::added(db, ADDED),
            shelves::welcome(db),
            lists,
            radio,
        )?;
    let ids: Vec<i64> = top_album
        .map(|(id, _)| id)
        .into_iter()
        .chain(last.map(|p| p.album))
        .chain(added.iter().copied())
        .collect();
    let albums = shelves::albums(db, &ids).await?;
    Ok(Home {
        rhythm,
        week,
        artist_of_month,
        album_of_month: top_album.and_then(|(id, plays)| {
            let album = albums.get(&id)?.clone();
            Some(MonthAlbum { album, plays })
        }),
        resume: last.and_then(|p| Some(p.resume(albums.get(&p.album)?.clone()))),
        last_radio,
        recently_added: added
            .iter()
            .filter_map(|id| albums.get(id).cloned())
            .collect(),
        playlists,
        welcome,
    })
}

#[cfg(test)]
mod tests;
