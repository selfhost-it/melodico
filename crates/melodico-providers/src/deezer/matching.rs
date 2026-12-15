//! Step 3 of the import: each file of the album of the library matched with a track of the
//! Deezer album, by its title, by its name or by its duration. A track of Deezer goes to one file at
//! most, and a file that two tracks could be is never matched silently: it is left to check. See
//! docs/deezer.md.

use std::path::Path;

use serde::Serialize;

use super::models::Track;

/// Two durations at most this far apart, in seconds, are the same ("Stessa durata").
const SAME: u32 = 2;
/// The farthest apart, in seconds, that a duration still counts as close ("Durata vicina").
const NEAR: u32 = 8;
/// The fewest letters a Deezer title needs to be looked for in the name of a file.
const MIN_NAME: usize = 4;

/// A file of the album of the library.
#[derive(Clone, Debug, Default)]
pub struct File {
    /// The title tag; none for a file without one.
    pub title: Option<String>,
    /// The name of the file, with its extension and without its folder.
    pub name: String,
    /// From 1.
    pub disc: u32,
    pub number: Option<u32>,
    /// Seconds.
    pub duration: u32,
}

/// How a file got its track, in the order the engine tries them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = DeezerMatchMethod)]
pub enum Method {
    /// "Stesso titolo": the title tag, the disc and the number tell the track apart.
    SameTitle,
    /// "Dal nome del file": the title of a single track is in the name of the file.
    FileName,
    /// "Stessa durata": the only track within 2 s, and the only file within 2 s of it.
    SameDuration,
    /// "Durata uguale a più brani": the closest of the two or more free tracks within 2 s of the file;
    /// to check.
    DurationTwin,
    /// "Durata vicina": the closest track within 8 s, or the one track within 2 s that other files
    /// want too; to check.
    DurationNear,
    /// "Non abbinato".
    None,
}

impl Method {
    /// Whether the user should check the match: "da controllare".
    pub fn to_check(self) -> bool {
        matches!(self, Method::DurationTwin | Method::DurationNear)
    }
}

/// The track of a file: an index into the tracks of Deezer, and how it was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub track: Option<usize>,
    pub method: Method,
}

/// The track of each file of `files`, in their order. Each method runs on all the files still
/// without a track before the next one, so the order of the files does not change what the sure
/// methods find: a track found by a sure method goes to a file only when no other file could have
/// it. Between pairs equally close, the methods to check favour the first file.
pub fn matches(files: &[File], tracks: &[Track]) -> Vec<Match> {
    let mut state = State {
        out: vec![
            Match {
                track: None,
                method: Method::None,
            };
            files.len()
        ],
        used: vec![false; tracks.len()],
    };
    let titles: Vec<String> = tracks.iter().map(|t| normalize(&t.title)).collect();
    let names: Vec<String> = files
        .iter()
        .map(|f| format!(" {} ", normalize(&stem(&f.name))))
        .collect();
    let delta = |f: usize, t: usize| files[f].duration.abs_diff(tracks[t].duration);
    state.unique(Method::SameTitle, |f, free| {
        let Some(title) = files[f].title.as_deref().map(normalize) else {
            return Vec::new();
        };
        let same: Vec<usize> = free
            .iter()
            .copied()
            .filter(|&t| !title.is_empty() && titles[t] == title)
            .collect();
        // Two tracks with the same title (a reprise, a second disc): the disc and the number decide.
        let placed: Vec<usize> = same
            .iter()
            .copied()
            .filter(|&t| {
                tracks[t].disk_number == files[f].disc
                    && files[f].number == Some(tracks[t].track_position)
            })
            .collect();
        if same.len() > 1 && !placed.is_empty() {
            placed
        } else {
            same
        }
    });
    state.unique(Method::FileName, |f, free| {
        let found: Vec<usize> = free
            .iter()
            .copied()
            .filter(|&t| {
                titles[t].chars().count() >= MIN_NAME
                    && names[f].contains(&format!(" {} ", titles[t]))
            })
            .collect();
        // "Halo" and "Halo Lights" both in "03 halo lights": the longest title is the one meant.
        let longest = found.iter().map(|&t| titles[t].len()).max().unwrap_or(0);
        found
            .into_iter()
            .filter(|&t| titles[t].len() == longest)
            .collect()
    });
    state.unique(Method::SameDuration, |f, free| {
        free.iter()
            .copied()
            .filter(|&t| delta(f, t) <= SAME)
            .collect()
    });
    // "Durata uguale a più brani" only for a file with two free tracks or more within 2 s;
    // a file that shares its one track with other files is "Durata vicina".
    let twin: Vec<bool> = (0..files.len())
        .map(|f| {
            (0..tracks.len())
                .filter(|&t| !state.used[t] && delta(f, t) <= SAME)
                .count()
                > 1
        })
        .collect();
    let within = |f: usize| {
        if twin[f] {
            Method::DurationTwin
        } else {
            Method::DurationNear
        }
    };
    state.closest(within, delta, SAME);
    state.closest(|_| Method::DurationNear, delta, NEAR);
    state.out
}

/// The matches so far, and the tracks they use.
struct State {
    out: Vec<Match>,
    used: Vec<bool>,
}

impl State {
    fn set(&mut self, file: usize, track: usize, method: Method) {
        self.out[file] = Match {
            track: Some(track),
            method,
        };
        self.used[track] = true;
    }

    /// Gives each file without a track the one candidate that `candidates` finds among the free
    /// tracks, when no other file without a track has it among its own; again until nothing changes.
    fn unique(&mut self, method: Method, candidates: impl Fn(usize, &[usize]) -> Vec<usize>) {
        loop {
            let free: Vec<usize> = (0..self.used.len()).filter(|&t| !self.used[t]).collect();
            let found: Vec<(usize, Vec<usize>)> = (0..self.out.len())
                .filter(|&f| self.out[f].track.is_none())
                .map(|f| (f, candidates(f, &free)))
                .collect();
            let mut claims = vec![0_usize; self.used.len()];
            for &t in found.iter().flat_map(|(_, c)| c) {
                claims[t] += 1;
            }
            let sure: Vec<(usize, usize)> = found
                .iter()
                .filter_map(|(f, c)| match c[..] {
                    [t] if claims[t] == 1 => Some((*f, t)),
                    _ => None,
                })
                .collect();
            if sure.is_empty() {
                return;
            }
            for (f, t) in sure {
                self.set(f, t, method);
            }
        }
    }

    /// Gives the files without a track the free tracks at most `within` seconds away, the closest
    /// pairs first; between equals, the first file and the first track. `method` labels each file.
    fn closest(
        &mut self,
        method: impl Fn(usize) -> Method,
        delta: impl Fn(usize, usize) -> u32,
        within: u32,
    ) {
        let mut pairs: Vec<(u32, usize, usize)> = (0..self.out.len())
            .filter(|&f| self.out[f].track.is_none())
            .flat_map(|f| (0..self.used.len()).map(move |t| (f, t)))
            .filter(|&(_, t)| !self.used[t])
            .map(|(f, t)| (delta(f, t), f, t))
            .filter(|&(d, _, _)| d <= within)
            .collect();
        pairs.sort_unstable();
        for (_, f, t) in pairs {
            if self.out[f].track.is_none() && !self.used[t] {
                self.set(f, t, method(f));
            }
        }
    }
}

/// The name of a file without its extension.
fn stem(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .map_or_default(|s| s.to_string_lossy().into_owned())
}

/// A title as the engine compares it: lower case, the words alone, what is in brackets left out
/// ("Halogen (feat. Mira Sol)" and "halogen" are the same).
pub(crate) fn normalize(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0_u32;
    for c in title.chars().flat_map(char::to_lowercase) {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            c if c.is_alphanumeric() => {
                out.push(c);
                continue;
            }
            _ => {}
        }
        if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim_end().to_owned()
}

#[cfg(test)]
mod tests;
