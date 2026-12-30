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

    /// Resolve watcher paths once through the folder index. A disc or a
    /// single sidecar can also refer to its enclosing album, but never to
    /// unrelated albums below that parent. None means the entire library.
    pub(crate) async fn album_ids(
        &self,
        db: &melodico_core::db::Db,
        include_parent: impl Fn(&str) -> bool,
    ) -> sqlx::Result<Option<String>> {
        let (Self::Partial(paths), Some(folders)) = (self, self.folders_json()) else {
            return Ok(None);
        };
        let parents: Vec<_> = paths
            .iter()
            .filter(|p| include_parent(p))
            .map(|p| crate::write::dir_of(p))
            .collect();
        let parents = sqlx::types::Json(parents);
        sqlx::query_scalar!(
            r#"SELECT json_group_array(id) AS "ids!: String" FROM (
                SELECT a.id FROM json_each(?) p CROSS JOIN folders d
                CROSS JOIN albums a ON a.folder_id=d.id
                WHERE d.path=p.value OR (d.path>=p.value||'/' AND d.path<p.value||'0')
                UNION
                SELECT a.id FROM json_each(?) p CROSS JOIN folders d ON d.path=p.value
                CROSS JOIN albums a ON a.folder_id=d.id
            )"#,
            folders,
            parents
        )
        .fetch_one(db.read())
        .await
        .map(Some)
    }
}

#[cfg(test)]
mod tests;
