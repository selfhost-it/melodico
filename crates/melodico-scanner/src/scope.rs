//! What a scan walks: the whole music folder, or some of its folders.

use crate::changes::is_under;

/// The folders a scan walks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The whole music folder: the manual, nightly and start scans.
    Full,
    /// These folders, relative to the music folder, with `/` between names: the scans of the file
    /// watcher. Tracks outside them are left as they are.
    Partial(Vec<String>),
}

impl Scope {
    /// A partial scope of `folders`. A folder inside another is left out, so no file is walked
    /// twice; the music folder itself (`""`) makes the scope full.
    pub fn partial(folders: impl IntoIterator<Item = String>) -> Scope {
        let mut folders: Vec<String> = folders
            .into_iter()
            .map(|folder| folder.trim_matches('/').to_owned())
            .collect();
        if folders.iter().any(String::is_empty) {
            return Scope::Full;
        }
        // A folder sorts before the folders inside it.
        folders.sort_unstable();
        folders.dedup();
        let mut kept: Vec<String> = Vec::new();
        for folder in folders {
            if !kept.iter().any(|outer| is_under(&folder, outer)) {
                kept.push(folder);
            }
        }
        Scope::Partial(kept)
    }

    /// True if the file or folder `path`, relative to the music folder, is in the scope.
    pub fn contains(&self, path: &str) -> bool {
        match self {
            Scope::Full => true,
            Scope::Partial(folders) => folders.iter().any(|folder| is_under(path, folder)),
        }
    }

    /// One SQL parameter for any number of folders. An empty path matches the whole tree.
    pub(crate) fn folders_json(&self) -> Option<String> {
        match self {
            Scope::Partial(folders) if !folders.iter().any(String::is_empty) => {
                Some(serde_json::to_string(folders).expect("folder names serialize"))
            }
            _ => None,
        }
    }

    pub fn is_full(&self) -> bool {
        *self == Scope::Full
    }
}

#[cfg(test)]
mod tests;
