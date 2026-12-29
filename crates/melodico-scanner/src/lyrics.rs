//! On-demand lyrics. Read the tags separately from the catalog scan so neither the
//! scanner's short tag limit nor its database payload depends on the text length.

mod embedded;
mod files;
mod lrc;

pub use embedded::embedded;
pub use files::{open_audio, read_mirror, read_sidecar, write_sidecar};
pub use lrc::parse;

/// A line with its effective start in milliseconds, or no start throughout a plain text.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct Line {
    #[schema(required = true)]
    pub start: Option<u64>,
    pub value: String,
}

const MAX_BYTES: usize = 256 * 1024;
const MAX_LINES: usize = 4096;

// Lyrics are also returned as XML to music clients.
fn valid_text(text: &str) -> bool {
    text.len() <= MAX_BYTES
        && !text.chars().any(|c| {
            matches!(c, '\u{fffe}' | '\u{ffff}') || (c < ' ' && !matches!(c, '\r' | '\n' | '\t'))
        })
}

#[cfg(test)]
mod tests;
