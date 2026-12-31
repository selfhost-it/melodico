//! A fixed-width RMS envelope for the progress indicator, from the original audio.
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use melodico_core::metrics::caches::{Cache, Completion};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, BufReader};
use tokio::process::Command;

pub const BARS: usize = 56;
const KEY: &str = "lavfi.astats.Overall.RMS_level=";

/// Each bar covers the same time as on the slider. Split long spans into frames
/// of at most one second to keep ffmpeg's working set independent of track length.
pub async fn calculate(ffmpeg: &Path, file: &Path, duration_ms: i64) -> Option<[u8; BARS]> {
    let build = Cache::Waveform.build();
    let result = run(ffmpeg, file, duration_ms).await;
    build.finish(match &result {
        Some(Ok(Some(_))) => Completion::Ok,
        Some(Err(_)) => Completion::Timeout,
        _ => Completion::Error,
    });
    result?.ok()?
}

async fn run(
    ffmpeg: &Path,
    file: &Path,
    duration_ms: i64,
) -> Option<Result<Option<[u8; BARS]>, tokio::time::error::Elapsed>> {
    let ms = usize::try_from(duration_ms).ok().filter(|n| *n > 0)?;
    let per_bar = ms.div_ceil(BARS * 1000);
    let count = BARS * per_bar;
    let samples = ms.checked_mul(48)?.checked_add(count / 2)? / count;
    let filter = format!(
        "aresample=48000,asetnsamples=n={samples}:p=1,\
         astats=metadata=1:reset=1:measure_perchannel=none:measure_overall=RMS_level,\
         ametadata=mode=print:key=lavfi.astats.Overall.RMS_level:file=-"
    );
    let mut child = Command::new(ffmpeg)
        .args([
            "-nostdin",
            "-v",
            "error",
            "-xerror",
            "-threads",
            "1",
            "-filter_threads",
            "1",
        ])
        // Restrict input to local audio. A playlist masquerading as a track must not
        // make ffmpeg read other files or open a network connection.
        .args([
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,mp4,m4a,3gp,3g2,mj2,flac,mp3,ogg,wv,ape,aiff,aac,wav",
        ])
        .arg("-i")
        .arg(file)
        .args([
            "-map",
            "0:a:0",
            "-af",
            &filter,
            "-frames:a",
            &count.to_string(),
            "-f",
            "null",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    Some(
        tokio::time::timeout(Duration::from_secs(300), async {
            let output = BufReader::new(child.stdout.take()?);
            let levels = bars(output, per_bar).await?;
            child.wait().await.ok()?.success().then_some(levels)
        })
        .await,
    )
}

/// Sum powers before taking the square root. A mean of logarithmic levels would
/// turn a bar containing even a single frame of silence into silence.
async fn bars(metadata: impl AsyncBufRead + Unpin, per_bar: usize) -> Option<[u8; BARS]> {
    let mut powers = [0_f64; BARS];
    let mut lines = metadata.lines();
    let mut frame = 0;
    while let Some(line) = lines.next_line().await.ok()? {
        let Some(level) = line.strip_prefix(KEY) else {
            continue;
        };
        let db = level.parse::<f64>().ok()?;
        let power = 10_f64.powf(db / 10.0);
        if !power.is_finite() {
            return None;
        }
        if let Some(bar) = powers.get_mut(frame / per_bar) {
            *bar += power;
        }
        frame += 1;
    }
    let loudest = powers.iter().copied().fold(0_f64, f64::max);
    if loudest == 0.0 {
        return (frame > 0).then_some([0; BARS]);
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a normalized RMS percentage, rounded within 0..=100"
    )]
    Some(powers.map(|value| ((value / loudest).sqrt() * 100.).round() as u8))
}

#[cfg(test)]
mod tests;
