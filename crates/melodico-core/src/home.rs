//! The Home page combines listening rhythm, weekly and monthly statistics, library totals,
//! the last radio station, recent albums and playlists. Days, weeks and months follow the
//! user's time zone. See "Home" in docs/library-api.md.

mod clock;
mod listening;
mod shelves;

use serde::Serialize;

pub use clock::Clock;
pub use listening::{GenrePlays, MonthArtist, MonthGenres, Peak, Period, Rhythm, Week};
pub use shelves::{HomeAlbum, LibraryTotals, MonthAlbum, Welcome};

use crate::db::Db;
use crate::library::Error;
use crate::playlists;
use crate::radio::history::{self, Listen};

/// The albums of "Aggiunti di recente".
pub const ADDED: i64 = 5;
/// Albums added more than 30 days ago stay off the recent shelf.
const ADDED_DAYS: i64 = 30;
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
    pub genres_of_month: MonthGenres,
    pub library: LibraryTotals,
    /// "Artista del mese": the most played this calendar month; null without plays.
    pub artist_of_month: Option<MonthArtist>,
    /// "Album del mese": the most played this calendar month; null without plays.
    pub album_of_month: Option<MonthAlbum>,
    /// "Ultima radio": the station started last; null without one or without the radio library.
    pub last_radio: Option<Listen>,
    /// "Aggiunti di recente": up to five albums from the last 30 days, latest first.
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
    let frozen = crate::prefs::load(db, user)
        .await?
        .filter(|prefs| !prefs.listening_stats)
        .and_then(|prefs| prefs.listening_stats_off_at)
        .map(|at| clock.at(at))
        .transpose()?;
    let stats_clock = frozen.as_ref().unwrap_or(clock);
    let lists = async {
        playlists::recent_mine(db, user, PLAYLISTS)
            .await
            .map_err(|e| Error::Internal(format!("home playlists: {e:?}")))
    };
    // Each part on a read connection of its own.
    let (
        rhythm,
        week,
        (artist_of_month, top_album),
        genres_of_month,
        library,
        added,
        welcome,
        playlists,
        last_radio,
    ) = tokio::try_join!(
        listening::rhythm(db, user, stats_clock),
        listening::week(db, user, stats_clock),
        listening::month(db, user, clock),
        listening::genres(db, user, clock),
        shelves::totals(db),
        shelves::added(db, ADDED, clock.now() - ADDED_DAYS * 86_400),
        shelves::welcome(db),
        lists,
        radio,
    )?;
    let ids: Vec<i64> = top_album
        .map(|(id, _)| id)
        .into_iter()
        .chain(added.iter().copied())
        .collect();
    let albums = shelves::albums(db, &ids).await?;
    Ok(Home {
        rhythm,
        week,
        genres_of_month,
        library,
        artist_of_month,
        album_of_month: top_album.and_then(|(id, plays)| {
            let album = albums.get(&id)?.clone();
            Some(MonthAlbum { album, plays })
        }),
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
