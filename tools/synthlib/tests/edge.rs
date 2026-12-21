//! The `edge` profile writes every scenario of the catalog with exactly its tags, and the catalog's
//! expectations are consistent with its files.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use lofty::ape::ApeFile;
use lofty::config::ParseOptions;
use lofty::file::FileType;
use lofty::picture::PictureType;
use lofty::prelude::*;
use lofty::tag::TagType;
use lofty::wavpack::WavPackFile;
use synthlib::catalog::{self, Content, Scenario, Tags};
use synthlib::edge;

#[test]
fn the_cli_writes_every_scenario_with_its_tags() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("edge");
    let status = Command::new(env!("CARGO_BIN_EXE_synthlib"))
        .args(["--profile", "edge", "--out"])
        .arg(&root)
        .status()
        .unwrap();
    assert!(status.success());

    let scenarios = catalog::scenarios().unwrap();
    let mut failures = Vec::new();
    for job in edge::jobs(&scenarios).unwrap() {
        let found = read_back(&root.join(&job.path), job.tags.cover.as_ref());
        if found != job.tags {
            failures.push(format!(
                "{}:\n  wrote {:?}\n  read  {found:?}",
                job.path.display(),
                job.tags
            ));
        }
    }
    for scenario in &scenarios {
        let base = root.join(&scenario.dir);
        for extra in &scenario.extras {
            if let Err(e) = check_extra(&base.join(&extra.path), &extra.content) {
                failures.push(format!("{}/{}: {e}", scenario.name, extra.path));
            }
        }
        for album in &scenario.expect.albums {
            if !base.join(&album.dir).is_dir() {
                failures.push(format!(
                    "{}: no album folder '{}'",
                    scenario.name, album.dir
                ));
            }
        }
        for skipped in &scenario.expect.skipped {
            if fs::symlink_metadata(base.join(skipped)).is_err() {
                failures.push(format!(
                    "{}: nothing at skipped path '{skipped}'",
                    scenario.name
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_scenario_documents_an_outcome_that_counts_its_tracks() {
    let scenarios = catalog::scenarios().unwrap();
    let mut names = HashSet::new();
    for scenario in &scenarios {
        assert!(
            names.insert(&scenario.name),
            "two scenarios named {}",
            scenario.name
        );
        let expect = &scenario.expect;
        assert!(
            !expect.albums.is_empty() || !expect.skipped.is_empty(),
            "{}: no expected outcome",
            scenario.name
        );
        // Tracks come from the audio files and the links that are not skipped.
        let skipped = |path: &str| {
            let path = Path::new(path);
            expect.skipped.iter().any(|s| path.starts_with(s))
        };
        let files = scenario.tracks.iter().filter(|t| !skipped(&t.file)).count();
        let links = scenario
            .extras
            .iter()
            .filter(|e| matches!(e.content, Content::Link { .. }) && !skipped(&e.path))
            .count();
        let expected: usize = expect.albums.iter().map(|a| a.tracks).sum();
        assert_eq!(
            files + links,
            expected,
            "{}: tracks of the albums",
            scenario.name
        );
    }
    assert!(
        scenarios
            .iter()
            .map(scenario_paths)
            .all(|p| p.iter().all(|p| p.is_relative()))
    );
}

fn scenario_paths(scenario: &Scenario) -> Vec<PathBuf> {
    let base = Path::new(&scenario.dir);
    let tracks = scenario.tracks.iter().map(|t| base.join(&t.file));
    tracks
        .chain(scenario.extras.iter().map(|e| base.join(&e.path)))
        .collect()
}

/// The tags of `path`, as written by synthlib; an embedded front cover reads as `cover`.
fn read_back(path: &Path, cover: Option<&String>) -> Tags {
    let file = lofty::read_from_path(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(
        file.tags().len() <= 1,
        "{}: more than one tag",
        path.display()
    );
    let Some(tag) = file.primary_tag() else {
        return Tags::default();
    };
    let text = |key| tag.get_string(key).map(str::to_owned);
    let number = |key| tag.get_string(key).map(|v| v.parse().unwrap());
    let artists: Vec<String> = tag
        .get_strings(ItemKey::TrackArtists)
        .map(str::to_owned)
        .collect();
    // MP4 pictures have no type: lofty reads them as Other.
    let front = tag.tag_type() == TagType::Ape && ape_front_cover(path)
        || tag.pictures().iter().any(|p| {
            p.pic_type() == PictureType::CoverFront
                || (file.file_type() == FileType::Mp4 && p.pic_type() == PictureType::Other)
        });
    Tags {
        title: text(ItemKey::TrackTitle),
        artist: text(ItemKey::TrackArtist),
        artists: (!artists.is_empty()).then_some(artists),
        album: text(ItemKey::AlbumTitle),
        album_artist: text(ItemKey::AlbumArtist),
        track: number(ItemKey::TrackNumber),
        track_total: number(ItemKey::TrackTotal),
        disc: number(ItemKey::DiscNumber),
        disc_total: number(ItemKey::DiscTotal),
        year: number(ItemKey::RecordingDate),
        genre: text(ItemKey::Genre),
        replaygain_track_gain: text(ItemKey::ReplayGainTrackGain),
        replaygain_track_peak: text(ItemKey::ReplayGainTrackPeak),
        replaygain_album_gain: text(ItemKey::ReplayGainAlbumGain),
        replaygain_album_peak: text(ItemKey::ReplayGainAlbumPeak),
        r128_track_gain: text(ItemKey::R128TrackGain),
        r128_album_gain: text(ItemKey::R128AlbumGain),
        compilation: tag.get_string(ItemKey::FlagCompilation).map(|v| v == "1"),
        cover: front.then(|| cover.cloned().unwrap_or_default()),
    }
}

/// lofty's generic tag leaves APE pictures out: they are binary items of the APE tag.
fn ape_front_cover(path: &Path) -> bool {
    let mut file = fs::File::open(path).unwrap();
    let options = ParseOptions::new();
    let ape = if path.extension().is_some_and(|e| e == "ape") {
        ApeFile::read_from(&mut file, options)
            .unwrap()
            .ape()
            .cloned()
    } else {
        WavPackFile::read_from(&mut file, options)
            .unwrap()
            .ape()
            .cloned()
    };
    ape.is_some_and(|tag| tag.get("Cover Art (Front)").is_some())
}

fn check_extra(path: &Path, content: &Content) -> Result<(), String> {
    match content {
        Content::Image { .. } => {
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            let ok = match ext {
                "jpg" => bytes.starts_with(&[0xFF, 0xD8]),
                "png" => bytes.starts_with(b"\x89PNG"),
                "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
                _ => false,
            };
            ok.then_some(()).ok_or_else(|| format!("not a {ext} image"))
        }
        Content::Text { text } => match fs::read_to_string(path) {
            Ok(found) if found == *text => Ok(()),
            other => Err(format!("expected {text:?}, found {other:?}")),
        },
        Content::Link { link } => {
            let target = fs::read_link(path).map_err(|e| e.to_string())?;
            if target != Path::new(link) {
                return Err(format!("links to {}", target.display()));
            }
            fs::metadata(path)
                .map(|_| ())
                .map_err(|e| format!("dangling: {e}"))
        }
    }
}
