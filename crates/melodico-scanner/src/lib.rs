//! Library scanner of melodico: walks the music folder, reads tags and keeps the identity of
//! files. See docs/scan.md.

mod audiobooks;
pub mod changes;
pub mod cleanup;
pub mod covers;
pub mod credits;
pub mod fingerprint;
pub mod folders;
pub mod genres;
pub mod guard;
pub mod identity;
pub mod imports;
mod issues;
pub mod job;
pub mod links;
pub mod lyrics;
mod plan;
pub mod progress;
mod refresh;
mod scan;
pub mod scope;
pub mod summary;
pub mod tags;
pub mod walk;
pub mod watch;
pub mod write;

pub use guard::{confirm_audiobook_removal, confirm_removal};
pub use job::KIND;
pub use scan::{BATCH, Report, ScanError, scan, scan_with};
pub use scope::Scope;
