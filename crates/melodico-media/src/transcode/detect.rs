//! ffmpeg and ffprobe at start: both answer `-version`, and ffmpeg lists the encoders of the
//! profiles.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use super::ENCODERS;

/// How long a program may take to answer.
const ANSWER: Duration = Duration::from_secs(10);

/// Ok when both programs answer and ffmpeg has every encoder of [`ENCODERS`]; else why not.
pub(super) async fn check(ffmpeg: &Path, ffprobe: &Path) -> Result<(), String> {
    run(ffmpeg, &["-version"]).await?;
    run(ffprobe, &["-version"]).await?;
    let list = run(ffmpeg, &["-hide_banner", "-encoders"]).await?;
    let missing: Vec<&str> = ENCODERS
        .into_iter()
        .filter(|name| !lists(&list, name))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} has no encoder {}",
            ffmpeg.display(),
            missing.join(", ")
        ))
    }
}

/// The output of `program` with `args`, when it ends well.
async fn run(program: &Path, args: &[&str]) -> Result<String, String> {
    let command = || format!("{} {}", program.display(), args.join(" "));
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(ANSWER, output).await {
        Err(_) => Err(format!(
            "{} did not answer in {} s",
            command(),
            ANSWER.as_secs()
        )),
        Ok(Err(e)) => Err(format!("{}: {e}", command())),
        Ok(Ok(out)) if !out.status.success() => Err(format!("{}: {}", command(), out.status)),
        Ok(Ok(out)) => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
    }
}

/// Whether the list of `ffmpeg -encoders` has `name`: its lines read
/// ` A....D libopus              libopus Opus`.
fn lists(list: &str, name: &str) -> bool {
    list.lines()
        .any(|line| line.split_whitespace().nth(1) == Some(name))
}

#[cfg(test)]
mod tests;
