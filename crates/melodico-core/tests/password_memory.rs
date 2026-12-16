//! A burst of sign-ins takes the memory of two Argon2 hashes, not of one per core. The peak RSS is
//! measured in a child process (Linux) with fixed thresholds of the allocator: each hash is then
//! mapped on its own and given back at its end, so the growth counts the hashes at once.

use std::process::Command;

use melodico_core::password::{Verified, hash, verify_blocking};

/// The most the peak RSS may grow: two hashes of 19 MiB, and some margin.
const LIMIT_KIB: u64 = 64 * 1024;

/// The peak RSS of the process since it was last reset, in KiB.
fn peak_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

#[test]
fn twelve_sign_ins_at_once_hold_two_hashes() {
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["measure", "--exact", "--ignored", "--nocapture"])
        .env("MALLOC_ARENA_MAX", "2")
        .env("MALLOC_MMAP_THRESHOLD_", "131072")
        .env("MALLOC_TRIM_THRESHOLD_", "131072")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "{out}");
    let grown = out
        .split_once("growth_kib=")
        .and_then(|(_, rest)| rest.split_whitespace().next()?.parse::<u64>().ok())
        .expect("the child prints the growth");
    eprintln!("12 sign-ins at once: peak RSS grew by {grown} KiB");
    assert!(grown < LIMIT_KIB, "peak RSS grew by {grown} KiB");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "run by twelve_sign_ins_at_once_hold_two_hashes"]
async fn measure() {
    let stored = hash("correct horse battery");
    // The peak starts again from the memory in use now.
    std::fs::write("/proc/self/clear_refs", "5").unwrap();
    let before = peak_kib();
    let sign_ins: Vec<_> = (0..12)
        .map(|_| {
            let password = "correct horse battery".to_owned();
            tokio::spawn(verify_blocking(password, Some(stored.clone())))
        })
        .collect();
    for sign_in in sign_ins {
        assert_eq!(sign_in.await.unwrap(), Verified::Right { rehash: false });
    }
    println!("growth_kib={}", peak_kib() - before);
}
