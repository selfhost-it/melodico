//! The ids of the apps: the kind as a prefix, then the id in the library: `ar-1` an artist, `al-1`
//! an album (and its folder, and its cover), `tr-1` a song, `pl-1` a playlist. One parameter can then name any of
//! them, as `getMusicDirectory` and `getCoverArt` need. The ids of the library never change, so
//! neither do these.

use std::fmt;

use super::Params;
use super::response::{Code, Error};

/// An item of the library, as the apps name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    Artist(i64),
    Album(i64),
    Song(i64),
    Playlist(i64),
}

impl Id {
    /// The item `text` names; error 70 if it names none.
    pub fn parse(text: &str) -> Result<Id, Error> {
        let not_found = || Error::new(Code::NotFound, format!("{text} not found"));
        let (kind, number) = text.split_once('-').ok_or_else(not_found)?;
        let number = number.parse().map_err(|_| not_found())?;
        match kind {
            "ar" => Ok(Id::Artist(number)),
            "al" => Ok(Id::Album(number)),
            "tr" => Ok(Id::Song(number)),
            "pl" => Ok(Id::Playlist(number)),
            _ => Err(not_found()),
        }
    }
}

/// The text of the id: what [`Id::parse`] reads.
impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Id::Artist(id) => write!(f, "ar-{id}"),
            Id::Album(id) => write!(f, "al-{id}"),
            Id::Song(id) => write!(f, "tr-{id}"),
            Id::Playlist(id) => write!(f, "pl-{id}"),
        }
    }
}

/// The songs of the parameter `name`, repeated, in order: error 70 if one is not a song.
pub fn songs(params: &Params, name: &str) -> Result<Vec<i64>, Error> {
    let song = |text: &str| match Id::parse(text)? {
        Id::Song(id) => Ok(id),
        other => Err(Error::new(Code::NotFound, format!("{other} not found"))),
    };
    params.all(name).into_iter().map(song).collect()
}
