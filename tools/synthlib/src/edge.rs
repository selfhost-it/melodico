//! The `edge` profile: every scenario of the catalog, written under one root.

use std::fs;
use std::io;
use std::path::Path;

use crate::catalog::{self, Content, Scenario, Track};
use crate::format::{self, FORMATS, Format, Tone};
use crate::job::{self, Job, create_parent};
use crate::{image, tags};

/// The audio files of the catalog, in catalog order. Track `n` is a tone of 220 + 10·n Hz lasting
/// 1 + (n mod 3) seconds: every file has its own content.
pub fn jobs(scenarios: &[Scenario]) -> io::Result<Vec<Job>> {
    let tracks = scenarios
        .iter()
        .flat_map(|s| s.tracks.iter().map(move |t| (s, t)));
    (0u32..)
        .zip(tracks)
        .map(|(n, (scenario, track))| {
            Ok(Job {
                path: Path::new(&scenario.dir).join(&track.file),
                format: format_of(track)?,
                tone: Tone {
                    frequency: 220 + 10 * n,
                    seconds: 1 + n % 3,
                },
                tags: track.tags.over(&scenario.tags),
            })
        })
        .collect()
}

/// Writes the `edge` library under `root`, which must be missing or empty. Returns the number of
/// audio files written.
pub fn build(root: &Path) -> io::Result<usize> {
    job::ensure_empty(root)?;
    let scenarios = catalog::scenarios()?;
    let jobs = jobs(&scenarios)?;
    // Most of the time goes into starting ffmpeg: one worker per core.
    job::parallel(&jobs, |job| write_track(&root.join(&job.path), job))?;
    for scenario in &scenarios {
        for extra in &scenario.extras {
            write_extra(&root.join(&scenario.dir).join(&extra.path), &extra.content)?;
        }
    }
    Ok(jobs.len())
}

fn format_of(track: &Track) -> io::Result<&'static Format> {
    let found = match &track.format {
        Some(name) => format::by_name(name),
        None => Path::new(&track.file)
            .extension()
            .and_then(|ext| FORMATS.iter().find(|f| *f.ext == *ext)),
    };
    found.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: no such format", track.file),
        )
    })
}

fn write_track(path: &Path, job: &Job) -> io::Result<()> {
    create_parent(path)?;
    format::encode(job.format, job.tone, path)?;
    let cover = job
        .tags
        .cover
        .as_deref()
        .map(|color| image::jpeg(color, path))
        .transpose()?;
    tags::write(path, &job.tags, cover)
}

fn write_extra(path: &Path, content: &Content) -> io::Result<()> {
    create_parent(path)?;
    match content {
        Content::Image { image } => image::write(image, path),
        Content::Text { text } => fs::write(path, text),
        Content::Link { link } => std::os::unix::fs::symlink(link, path),
    }
}
