//! Library scanner of melodico: walks the music folder, reads tags and keeps the identity of
//! files. See docs/scan.md.

pub mod artists;
mod audiobooks;
pub mod book_sync;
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
pub mod portable;
pub mod progress;
pub mod publish;
mod refresh;
mod scan;
pub mod scope;
pub mod summary;
pub mod sync;
pub mod tags;
pub mod transfer;
pub mod walk;
pub mod watch;
pub mod write;

pub use guard::{confirm_audiobook_removal, confirm_removal};
pub use job::KIND;
pub use scan::{BATCH, Report, ScanError, scan, scan_with};
pub use scope::Scope;
