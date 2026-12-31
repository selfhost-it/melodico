//! ICY metadata (the Shoutcast protocol, also spoken by Icecast): asked with `Icy-MetaData: 1`, the
//! station puts a block of metadata after every `icy-metaint` bytes of audio. A block is one byte
//! of length, in units of 16 bytes, then text such as `StreamTitle='Artist - Title';`, padded
//! with zeros. [`Icy`] takes the blocks out of the audio and reads the title.

use melodico_core::metrics::radio::icy_blocks;

/// What comes next in the stream.
#[derive(Clone, Copy, Debug)]
enum Next {
    /// Audio, this many bytes before the next block.
    Audio(usize),
    /// The length byte of a block.
    Length,
    /// The text of a block, this many bytes left.
    Meta(usize),
}

/// Takes the metadata out of a stream whose blocks come every `metaint` bytes of audio.
pub(crate) struct Icy {
    metaint: usize,
    next: Next,
    meta: Vec<u8>,
    title: Option<String>,
}

impl Icy {
    pub(crate) fn new(metaint: usize) -> Self {
        Self {
            metaint,
            next: Next::Audio(metaint),
            meta: Vec::new(),
            title: None,
        }
    }

    /// Adds the audio of `input` to `audio`, without the metadata. Returns the title on air when
    /// a block of `input` changed it: the latest, when several did.
    pub(crate) fn push(&mut self, mut input: &[u8], audio: &mut Vec<u8>) -> Option<String> {
        let mut changed = None;
        let (mut complete, mut malformed) = (0, 0);
        while let Some(&first) = input.first() {
            self.next = match self.next {
                Next::Audio(left) => {
                    let n = left.min(input.len());
                    audio.extend_from_slice(&input[..n]);
                    input = &input[n..];
                    if n == left {
                        Next::Length
                    } else {
                        Next::Audio(left - n)
                    }
                }
                Next::Length => {
                    input = &input[1..];
                    self.meta.clear();
                    match usize::from(first) * 16 {
                        0 => {
                            complete += 1;
                            Next::Audio(self.metaint)
                        }
                        length => Next::Meta(length),
                    }
                }
                Next::Meta(left) => {
                    let n = left.min(input.len());
                    self.meta.extend_from_slice(&input[..n]);
                    input = &input[n..];
                    if n < left {
                        Next::Meta(left - n)
                    } else {
                        if malformed_title(&self.meta) {
                            malformed += 1;
                        } else {
                            complete += 1;
                        }
                        if let Some(title) = title(&self.meta)
                            && self.title.as_ref() != Some(&title)
                        {
                            self.title = Some(title.clone());
                            changed = Some(title);
                        }
                        Next::Audio(self.metaint)
                    }
                }
            };
        }
        icy_blocks(complete, malformed);
        changed
    }

    /// A declared block ended prematurely at the station. A listener leaving
    /// mid-block is not evidence that the upstream payload was malformed.
    pub(super) fn finish(&mut self) {
        if matches!(self.next, Next::Meta(_)) {
            icy_blocks(0, 1);
            self.next = Next::Audio(self.metaint);
        }
    }
}

fn malformed_title(meta: &[u8]) -> bool {
    const KEY: &[u8] = b"StreamTitle=";
    let Some(i) = meta.windows(KEY.len()).position(|w| w == KEY) else {
        return false;
    };
    let text = &meta[i + KEY.len()..];
    !text.starts_with(b"'") || !text[1..].contains(&b'\'')
}

/// The `StreamTitle` of a block of metadata, if it has one. The text is UTF-8, else Latin-1, as
/// many stations still send.
pub(crate) fn title(meta: &[u8]) -> Option<String> {
    const KEY: &[u8] = b"StreamTitle='";
    let start = meta.windows(KEY.len()).position(|w| w == KEY)? + KEY.len();
    let rest = &meta[start..];
    // A title may hold quotes: it ends at the quote before the next field, else at the last quote.
    let end = rest
        .windows(2)
        .position(|w| w == b"';")
        .or_else(|| rest.iter().rposition(|&b| b == b'\''))
        .unwrap_or(rest.len());
    let bytes = &rest[..end];
    let text = String::from_utf8(bytes.to_vec())
        .unwrap_or_else(|_| bytes.iter().map(|&b| char::from(b)).collect());
    Some(
        text.trim_matches(|c: char| c.is_whitespace() || c == '\0')
            .to_owned(),
    )
}

#[cfg(test)]
mod tests;
