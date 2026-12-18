use std::process::Command;

#[test]
fn creates_a_chaptered_m4b_and_numbered_mp3_sections() {
    let out = tempfile::tempdir().unwrap();
    assert_eq!(synthlib::audiobooks::build(out.path()).unwrap(), 7);
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "chapter=start_time,end_time",
            "-of",
            "csv=p=0",
        ])
        .arg(out.path().join("Northern Tales 2/The Lighthouse.m4b"))
        .output()
        .unwrap();
    assert!(probe.status.success());
    let chapters = String::from_utf8(probe.stdout).unwrap();
    assert_eq!(chapters.lines().count(), 24);
    assert_eq!(chapters.lines().next(), Some("0.000000,1.000000"));
    assert!(out.path().join("The Open Road/00.mp3").is_file());
    assert!(out.path().join("The Open Road/02.mp3").is_file());
}
