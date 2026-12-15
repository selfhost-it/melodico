//! The `perf100k` profile: 100,000 tracks in 8,000 albums, laid out as
//! `<Artist>/<Year> – <Album>/<NN> - <Title>.<ext>`. A few short base files per format are encoded
//! once, then copied and retagged: tags make every file different. Copies of one base share their
//! audio, so two of them can share a fingerprint; use `edge` to test identity.

mod names;

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::catalog::Tags;
use crate::format::{self, Format, Tone};
use crate::job::{self, Job, create_parent};
use crate::tags;
use names::{GENRES, Rng};

/// Albums of the full profile: half with 13 tracks, half with 12, so 100,000 tracks.
pub const ALBUMS: usize = 8_000;

/// Share of albums per format, out of 100: a personal library, mostly FLAC and MP3.
const MIX: &[(&str, usize)] = &[
    ("flac-16-44", 35),
    ("mp3-cbr-320", 20),
    ("mp3-vbr", 15),
    ("aac", 10),
    ("flac-24-96", 6),
    ("alac", 4),
    ("opus", 3),
    ("vorbis", 3),
    ("wav", 1),
    ("aiff", 1),
    ("wavpack", 1),
    ("ape", 1),
];

/// The base files of each format: 1.5 s on average keeps 100,000 files near 5 GiB.
const BASES: [Tone; 4] = [
    Tone {
        frequency: 330,
        seconds: 1,
    },
    Tone {
        frequency: 440,
        seconds: 2,
    },
    Tone {
        frequency: 550,
        seconds: 1,
    },
    Tone {
        frequency: 660,
        seconds: 2,
    },
];

/// Where the base files wait, under the root; hidden, and removed at the end.
const BASE_DIR: &str = ".synthlib-bases";

/// The tracks of `albums` albums for `seed`: the same seed gives the same plan.
pub fn plan(seed: u64, albums: usize) -> Vec<Job> {
    let mut rng = Rng::new(seed);
    let mut jobs = Vec::with_capacity(albums * 13);
    let mut folders = HashSet::new();
    let mut done = 0;
    while done < albums {
        let artist = names::artist(&mut rng);
        for _ in 0..(1 + rng.below(12)).min(albums - done) {
            let year = 1960 + rng.below(66);
            let album = names::album(&mut rng);
            let dir = format!("{artist}/{year} – {album}");
            if !folders.insert(dir.clone()) {
                continue;
            }
            let format = pick_format(&mut rng);
            let genre = rng.pick(GENRES);
            let tracks = if done % 2 == 0 { 13 } else { 12 };
            for n in 1..=tracks {
                let title = names::title(&mut rng);
                jobs.push(Job {
                    path: PathBuf::from(format!("{dir}/{n:02} - {title}.{}", format.ext)),
                    format,
                    tone: BASES[rng.below(BASES.len())],
                    tags: Tags {
                        title: Some(title),
                        artist: Some(artist.clone()),
                        album: Some(album.clone()),
                        album_artist: Some(artist.clone()),
                        track: Some(n),
                        track_total: Some(tracks),
                        year: u32::try_from(year).ok(),
                        genre: Some(genre.to_owned()),
                        ..Tags::default()
                    },
                });
            }
            done += 1;
        }
    }
    jobs
}

/// Writes the plan of `seed` under `root`, which must be missing or empty. Returns the number of
/// audio files written.
pub fn build(root: &Path, seed: u64, albums: usize) -> io::Result<usize> {
    job::ensure_empty(root)?;
    let jobs = plan(seed, albums);
    let base_dir = root.join(BASE_DIR);
    fs::create_dir_all(&base_dir)?;
    let mut bases: Vec<(&Format, Tone)> = jobs.iter().map(|j| (j.format, j.tone)).collect();
    bases.sort_by_key(|(format, tone)| (format.name, tone.frequency));
    bases.dedup();
    job::parallel(&bases, |(format, tone)| {
        let path = base_path(&base_dir, format, *tone);
        format::encode(format, *tone, &path)?;
        tags::write(&path, &Tags::default(), None)
    })?;
    job::parallel(&jobs, |job| {
        let path = root.join(&job.path);
        create_parent(&path)?;
        fs::copy(base_path(&base_dir, job.format, job.tone), &path)?;
        tags::write(&path, &job.tags, None)
    })?;
    fs::remove_dir_all(&base_dir)?;
    Ok(jobs.len())
}

fn pick_format(rng: &mut Rng) -> &'static Format {
    let mut roll = rng.below(100);
    for (name, share) in MIX {
        if roll < *share {
            return format::by_name(name).expect("MIX names a known format");
        }
        roll -= share;
    }
    unreachable!("MIX shares add up to 100")
}

fn base_path(dir: &Path, format: &Format, tone: Tone) -> PathBuf {
    dir.join(format!("{}-{}.{}", format.name, tone.frequency, format.ext))
}
