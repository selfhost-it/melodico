//! Album folders: an album is a folder, and a disc subfolder (`CD1`,
//! `Disc 2`, `Disco 2 - Bonus`) belongs to the album of its parent.

/// The words that start the name of a disc folder.
const DISC_WORDS: [&str; 5] = ["cd", "disc", "disk", "disco", "disque"];

/// The number of a disc folder: its name matches `^(cd|disc|disk|disco|disque)[\s._-]*\d+`, in any
/// case, with anything after the number. Any other name is not a disc folder.
pub fn disc(name: &str) -> Option<u32> {
    DISC_WORDS.iter().find_map(|word| {
        let head = name.get(..word.len())?;
        if !head.eq_ignore_ascii_case(word) {
            return None;
        }
        let rest = name[word.len()..]
            .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '.' | '_' | '-'));
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        rest[..end].parse().ok()
    })
}

/// The last name of the folder `dir` (relative to the music folder; `""` is the music folder).
pub fn name(dir: &str) -> &str {
    dir.rsplit('/').next().unwrap_or_default()
}

/// The folder of the album of the files in `dir`: its parent for a disc folder, else `dir`.
pub fn album_dir(dir: &str) -> &str {
    if dir.is_empty() || disc(name(dir)).is_none() {
        return dir;
    }
    dir.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// The disc number that the folder `dir` gives its files: that of a disc folder, from 1.
pub fn disc_of(dir: &str) -> Option<u32> {
    if dir.is_empty() {
        return None;
    }
    disc(name(dir)).filter(|n| *n > 0)
}

/// The title an album folder gives: its name without a leading year, as in `2024 – Neon Tide`,
/// `2024. Neon Tide` or `(2024) Neon Tide`. A name that is only a year stays whole.
pub fn title(name: &str) -> &str {
    without_year(name).unwrap_or(name)
}

fn without_year(name: &str) -> Option<&str> {
    let (bracket, rest) = match name.strip_prefix(['(', '[']) {
        Some(rest) => (true, rest),
        None => (false, name),
    };
    let year = rest.get(..4)?;
    if !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut rest = &rest[4..];
    if bracket {
        rest = rest.strip_prefix([')', ']'])?;
    }
    let rest = rest.trim_start();
    let rest = match rest.strip_prefix(['-', '–', '—', '.', '_']) {
        Some(rest) => rest.trim_start(),
        None if bracket => rest,
        None => return None,
    };
    (!rest.is_empty()).then_some(rest)
}

#[cfg(test)]
mod tests;
