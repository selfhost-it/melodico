//! `synthlib --profile edge|perf100k|audiobooks --out DIR [--seed N]`: writes a synthetic music library.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

const USAGE: &str = "usage: synthlib --profile edge|perf100k|audiobooks --out DIR [--seed N]
  edge      every scenario of the catalog (tools/synthlib/catalog)
  perf100k  100,000 tracks in 8,000 albums; --seed N picks the library (default 0)
  audiobooks  chaptered M4B and folders of MP3 sections";

fn main() -> ExitCode {
    let (profile, out, seed) = match parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let start = Instant::now();
    let built = match profile.as_str() {
        "edge" => synthlib::edge::build(&out),
        "audiobooks" => synthlib::audiobooks::build(&out),
        _ => synthlib::perf::build(&out, seed, synthlib::perf::ALBUMS),
    };
    match built {
        Ok(files) => {
            let seconds = start.elapsed().as_secs_f64();
            println!(
                "{profile}: {files} audio files in {seconds:.1} s under {}",
                out.display()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("synthlib: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The profile, output folder and seed, or the message to print.
fn parse(mut args: impl Iterator<Item = String>) -> Result<(String, PathBuf, u64), String> {
    let (mut profile, mut out, mut seed) = (None, None, 0);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--profile" => profile = args.next(),
            "--out" => out = args.next().map(PathBuf::from),
            "--seed" => {
                seed = args
                    .next()
                    .and_then(|s| s.parse().ok())
                    .ok_or(format!("--seed needs a number\n{USAGE}"))?;
            }
            "-h" | "--help" => return Err(USAGE.to_owned()),
            other => return Err(format!("unknown argument '{other}'\n{USAGE}")),
        }
    }
    match (profile, out) {
        (Some(profile), Some(out))
            if matches!(profile.as_str(), "edge" | "perf100k" | "audiobooks") =>
        {
            Ok((profile, out, seed))
        }
        (Some(profile), Some(_)) => Err(format!("unknown profile '{profile}'\n{USAGE}")),
        _ => Err(USAGE.to_owned()),
    }
}
