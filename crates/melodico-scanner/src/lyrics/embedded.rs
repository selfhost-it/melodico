use super::{Line, MAX_BYTES, MAX_LINES, parse, valid_text};
use lofty::{
    config::{ParseOptions, ParsingMode},
    id3::v2::{Frame, Id3v2Tag, SyncTextContentType, SynchronizedTextFrame, TimestampFormat},
    prelude::{ItemKey, TaggedFileExt},
    probe::Probe,
    tag::TagType,
};
use std::fs::File;
use std::io::BufReader;

/// Read a pinned audio file. Missing or malformed tags leave sidecars usable.
pub fn embedded(file: File) -> Vec<Line> {
    crate::tags::guarded(|| {
        let options = ParseOptions::new()
            .read_cover_art(false)
            .read_properties(false);
        let tags = Probe::new(BufReader::new(file))
            .options(options)
            .guess_file_type()
            .map_err(|e| e.to_string())?
            .read()
            .map_err(|e| e.to_string())?;

        Ok(from_tags(tags))
    })
    .unwrap_or_default()
}

/// Reuse the scanner's already open tags, without a second file read.
pub(crate) fn from_tags(mut tags: lofty::file::TaggedFile) -> Vec<Line> {
    let mut plain = None;
    for tag in tags.tags() {
        for text in [ItemKey::Lyrics, ItemKey::UnsyncLyrics]
            .into_iter()
            .flat_map(|key| tag.get_strings(key))
        {
            let lines = parse(text);
            if let Some(first) = lines.first() {
                if first.start.is_some() {
                    return lines;
                }
                plain.get_or_insert(lines);
            }
        }
    }
    // Lofty preserves SYLT in the format-specific part of the ID3v2 tag.
    if let Some(tag) = tags.remove(TagType::Id3v2)
        && tag.has_format_specific_items()
    {
        for frame in Id3v2Tag::from(tag) {
            if let Frame::Binary(frame) = frame
                && frame.id().as_str() == "SYLT"
                && frame.data.len() <= MAX_BYTES
                && let Ok(text) = SynchronizedTextFrame::parse(
                    &frame.data,
                    ParsingMode::BestAttempt,
                    frame.flags(),
                )
                && let Some(lines) = synchronized(text)
            {
                return lines;
            }
        }
    }
    plain.unwrap_or_default()
}

fn synchronized(frame: SynchronizedTextFrame<'_>) -> Option<Vec<Line>> {
    if frame.timestamp_format != TimestampFormat::MS
        || frame.content_type != SyncTextContentType::Lyrics
        || frame.content.len() > MAX_LINES
    {
        return None;
    }
    let mut lines = Vec::new();
    for (time, text) in frame.content {
        let value = text.trim();
        if !valid_text(value) {
            return None;
        }
        lines.push(Line {
            start: Some(u64::from(time)),
            value: value.to_owned(),
        });
    }
    lines.sort_by_key(|line| line.start);
    lines
        .iter()
        .any(|line| !line.value.is_empty())
        .then_some(lines)
}
