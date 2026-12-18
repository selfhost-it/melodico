//! Synthetic audiobooks with embedded chapter markers and with one file per chapter.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

fn ffmpeg() -> Command {
    let mut command = Command::new("ffmpeg");
    command.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"]);
    command
}

fn run(command: &mut Command, path: &Path) -> io::Result<()> {
    let status = command.arg(path).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "ffmpeg failed for {}",
            path.display()
        )))
    }
}

fn m4b(root: &Path) -> io::Result<()> {
    let folder = root.join("Northern Tales 2");
    fs::create_dir_all(&folder)?;
    let tags = folder.join("chapters.ffmetadata");
    let mut metadata = String::from(
        ";FFMETADATA1\nalbum=The Lighthouse\nalbum_artist=Ada North\ncomposer=Mia Vale\nseries=Northern Tales\nseries-part=2\n",
    );
    for index in 0..24 {
        let start = index * 1_000;
        let end = start + 1_000;
        writeln!(
            metadata,
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={start}\nEND={end}\ntitle=Chapter {}",
            index + 1
        )
        .expect("writing to a string cannot fail");
    }
    fs::write(&tags, metadata)?;
    let result = run(
        ffmpeg()
            .args(["-f", "lavfi", "-i", "sine=frequency=240:duration=24", "-i"])
            .arg(&tags)
            .args([
                "-map_metadata",
                "1",
                "-map_chapters",
                "1",
                "-movflags",
                "use_metadata_tags",
                "-c:a",
                "aac",
                "-b:a",
                "128k",
            ]),
        &folder.join("The Lighthouse.m4b"),
    );
    let removed = fs::remove_file(tags);
    result.and(removed)
}

fn mp3s(root: &Path, folder: &str, album: &str, sections: &[&str], base: u32) -> io::Result<()> {
    let folder = root.join(folder);
    fs::create_dir_all(&folder)?;
    for (index, section) in sections.iter().enumerate() {
        let frequency = base + u32::try_from(index).expect("fixture index fits") * 10;
        run(
            ffmpeg()
                .args([
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("sine=frequency={frequency}:duration=2"),
                ])
                .args(["-c:a", "libmp3lame", "-metadata", &format!("album={album}")])
                .args([
                    "-metadata",
                    "artist=Ada North",
                    "-metadata",
                    &format!("title={section}"),
                ])
                .args(["-metadata", &format!("track={index}")]),
            &folder.join(format!("{index:02}.mp3")),
        )?;
    }
    Ok(())
}

pub fn build(root: &Path) -> io::Result<usize> {
    m4b(root)?;
    let book = ["Prologue", "First Crossing", "Second Crossing"];
    mp3s(
        root,
        "Northern Tales 01 - Crossing [read by Mia Vale]",
        "Crossing",
        &book,
        320,
    )?;
    let sections = ["Dedica", "Cap. 01-03", "Cap. 04-06"];
    mp3s(root, "The Open Road", "The Open Road", &sections, 420)?;
    Ok(1 + book.len() + sections.len())
}
