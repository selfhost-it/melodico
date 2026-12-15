//! The time of one password verification, as at each sign-in:
//!
//!     cargo run --release -p melodico-core --example password_timing
//!     cargo run --release -p melodico-core --example password_timing --target aarch64-unknown-linux-gnu
//!
//! The second runs an aarch64 build under qemu-user in the dev shell.

use std::time::Instant;

use melodico_core::password::{Verified, hash, verify};

fn main() {
    let stored = hash("correct horse battery");
    let runs: u32 = 20;
    let start = Instant::now();
    for _ in 0..runs {
        let verified = verify("correct horse battery", Some(&stored));
        assert_eq!(verified, Verified::Right { rehash: false });
    }
    println!(
        "{}: {:?} per verification ({runs} runs)",
        std::env::consts::ARCH,
        start.elapsed() / runs
    );
}
