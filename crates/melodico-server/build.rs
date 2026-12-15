//! Sets `MELODICO_COMMIT`, the commit shown by `melodico --version`: `BUILD_COMMIT` when the build sets it (the
//! Nix package, other builds without a git checkout), else `git rev-parse`, else "unknown".
//! Sets `MELODICO_WEB_DIST`, the build of the web app that the binary embeds (`src/spa.rs`): `web/build`
//! unless the build sets it (the Nix package). A release build fails without it: its binary would serve no
//! pages.

use std::path::Path;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !text.is_empty()).then_some(text)
}

fn main() {
    println!("cargo:rerun-if-env-changed=MELODICO_WEB_DIST");
    let web = std::env::var("MELODICO_WEB_DIST")
        .ok()
        .filter(|dir| !dir.is_empty())
        .unwrap_or_else(|| {
            let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
            format!("{manifest}/../../web/build")
        });
    println!("cargo:rustc-env=MELODICO_WEB_DIST={web}");
    // Debug builds read the folder at run time. Release builds embed it: they build again when it changes.
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        assert!(
            Path::new(&web).join("index.html").exists(),
            "no web app in {web}: run `pnpm --dir web build` first, or set MELODICO_WEB_DIST"
        );
        println!("cargo:rerun-if-changed={web}");
    }
    println!("cargo:rerun-if-env-changed=BUILD_COMMIT");
    let commit = std::env::var("BUILD_COMMIT")
        .ok()
        .filter(|c| !c.is_empty())
        .or_else(|| git(&["rev-parse", "--short=12", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_owned());
    // Build again when HEAD moves: a checkout changes HEAD, a commit changes the branch ref, a loose file
    // under refs/heads (the directory, as the file may not exist yet), a line of packed-refs, or the
    // reftable. Only paths that exist: cargo reruns the script every time for a missing one.
    for name in ["HEAD", "refs/heads", "packed-refs", "reftable"] {
        if let Some(path) =
            git(&["rev-parse", "--git-path", name]).filter(|p| Path::new(p).exists())
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    println!("cargo:rustc-env=MELODICO_COMMIT={commit}");
}
