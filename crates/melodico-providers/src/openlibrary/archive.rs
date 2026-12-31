//! Raw records on disk. A successful download replaces the file atomically.
mod images;

use super::{
    Error, OpenLibrary, normalize, query,
    raw::{self, Entity, id, key, required},
};
use crate::files;
use melodico_core::{
    books::model::{Author, Edition, Page, Rating, Work, WorkRef},
    config,
    db::Db,
    metrics::caches::Reuse,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fetch {
    Saved,
    Fresh,
}

#[derive(Clone)]
pub struct Archive {
    pub client: OpenLibrary,
    dir: PathBuf,
    // Coalesce concurrent misses for the same file, with bounded memory.
    locks: Arc<[Mutex<()>; 32]>,
}

impl Archive {
    pub fn new(client: OpenLibrary, dir: PathBuf) -> Self {
        Self {
            client,
            dir,
            locks: Arc::default(),
        }
    }

    pub fn from_config(
        db: Db,
        config: &config::OpenLibrary,
        data_dir: &Path,
    ) -> Result<Self, Error> {
        Ok(Self::new(
            OpenLibrary::new(db, config)?,
            data_dir.join("openlibrary"),
        ))
    }

    async fn lock(&self, path: &Path) -> tokio::sync::MutexGuard<'_, ()> {
        let bucket = path
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .fold(0, |sum, b| sum ^ usize::from(*b));
        self.locks[bucket % self.locks.len()].lock().await
    }

    pub async fn work(&self, id: &str, fetch: Fetch) -> Result<Work, Error> {
        self.record(id, 'W', fetch, normalize::work).await
    }

    /// Resolve an edition reference that still names a work already merged in the archive.
    /// A mismatch must never trigger a second work download.
    pub async fn saved_work(&self, record: &str) -> Option<Work> {
        self.saved(&id(record, 'W')?, 'W', normalize::work).await
    }

    pub async fn author(&self, id: &str, fetch: Fetch) -> Result<Author, Error> {
        self.record(id, 'A', fetch, normalize::author).await
    }
    pub async fn edition(&self, id: &str, fetch: Fetch) -> Result<Edition, Error> {
        self.record(id, 'M', fetch, normalize::edition).await
    }

    fn file(&self, kind: char, id: &str) -> PathBuf {
        let folder = match kind {
            'W' => "works",
            'M' => "editions",
            'A' => "authors",
            _ => unreachable!(),
        };
        self.dir.join(folder).join(format!("{id}.json"))
    }

    async fn record<T>(
        &self,
        record: &str,
        kind: char,
        fetch: Fetch,
        convert: fn(&Entity) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let record = required(id(record, kind))?;
        let file = self.file(kind, &record);
        let _lock = self.lock(&file).await;
        if fetch == Fetch::Saved
            && let Some(value) = self.saved(&record, kind, convert).await
        {
            return Ok(value);
        }
        let entity = self.client.entity(&record, kind).await?;
        self.store(entity, kind, convert).await
    }

    async fn saved<T>(
        &self,
        record: &str,
        kind: char,
        convert: fn(&Entity) -> Result<T, Error>,
    ) -> Option<T> {
        let mut current = record.to_owned();
        let mut aliases = Vec::new();
        for _ in 0..=3 {
            let file = self.file(kind, &current);
            let (body, fetched_at) = read(&file).await?;
            match raw::redirect(&body, kind) {
                Ok(Some(next)) => {
                    aliases.push(current);
                    current = next;
                }
                Ok(None) if key(&body).and_then(|k| id(k, kind)).as_ref() == Some(&current) => {
                    let entity = Entity {
                        body,
                        fetched_at,
                        id: current,
                        aliases,
                    };
                    return usable(&file, convert(&entity), |_| false);
                }
                _ => break,
            }
        }
        Reuse::Invalid.metadata();
        tracing::warn!(record, "invalid Open Library record, downloading again");
        None
    }

    async fn store<T>(
        &self,
        mut entity: Entity,
        kind: char,
        convert: fn(&Entity) -> Result<T, Error>,
    ) -> Result<T, Error> {
        convert(&entity)?;
        entity.fetched_at = save(&self.file(kind, &entity.id), &entity.body).await?;
        for old in &entity.aliases {
            let location = format!("{}{}", raw::prefix(kind), entity.id);
            save(
                &self.file(kind, old),
                &json!({"type":{"key":"/type/redirect"},"location":location}),
            )
            .await?;
        }
        convert(&entity)
    }

    pub async fn edition_by_isbn(&self, isbn: &str) -> Result<Option<Edition>, Error> {
        let isbn = required(query::isbn(isbn))?;
        let file = self.dir.join(format!("isbn/{isbn}.json"));
        let _lock = self.lock(&file).await;
        if let Some((stub, _)) = read(&file).await
            && let Some(record) = usable(
                &file,
                required(key(&stub["location"]).and_then(|k| id(k, 'M'))),
                |_| false,
            )
            && let Some(edition) = self.saved(&record, 'M', normalize::edition).await
        {
            return Ok(Some(edition));
        }
        let entity = match self.client.by_isbn(&isbn).await {
            Err(Error::NotFound) => return Ok(None),
            result => result?,
        };
        let edition = self.store(entity, 'M', normalize::edition).await?;
        save(&file, &json!({"location":format!("/books/{}",edition.id)})).await?;
        Ok(Some(edition))
    }

    pub async fn ratings(&self, work: &str, fetch: Fetch) -> Result<Option<Rating>, Error> {
        self.related(
            (work, 'W'),
            "ratings",
            None,
            fetch,
            |v, _| normalize::rating(v),
            Option::is_none,
        )
        .await
    }
    pub async fn editions(
        &self,
        work: &str,
        offset: u32,
        fetch: Fetch,
    ) -> Result<Page<Edition>, Error> {
        self.related(
            (work, 'W'),
            "editions",
            Some(offset),
            fetch,
            normalize::editions,
            |page| page.items.is_empty(),
        )
        .await
    }
    pub async fn author_works(
        &self,
        author: &str,
        offset: u32,
        fetch: Fetch,
    ) -> Result<Page<WorkRef>, Error> {
        self.related(
            (author, 'A'),
            "works",
            Some(offset),
            fetch,
            |v, _| normalize::page(v, "size", "entries", normalize::work_ref),
            |page| page.items.is_empty(),
        )
        .await
    }

    async fn related<T>(
        &self,
        (record, kind): (&str, char),
        resource: &str,
        offset: Option<u32>,
        fetch: Fetch,
        convert: fn(&Value, i64) -> Result<T, Error>,
        empty: fn(&T) -> bool,
    ) -> Result<T, Error> {
        let record = required(id(record, kind))?;
        let suffix = offset.map_or_default(|n| format!("-{n}"));
        let file = self
            .file(kind, &record)
            .with_extension(format!("{resource}{suffix}.json"));
        let _lock = self.lock(&file).await;
        if fetch == Fetch::Saved
            && let Some((body, time)) = read(&file).await
            && let Some(result) = usable(&file, convert(&body, time), empty)
        {
            return Ok(result);
        }
        let body = self.client.related(&record, kind, resource, offset).await?;
        convert(&body, 0)?;
        if resource == "editions" {
            for entry in raw::list(&body["entries"]) {
                if let Some(entity) = normalize::entry(entry, 0)
                    && normalize::edition(&entity).is_ok()
                {
                    let path = self.file('M', &entity.id);
                    if fetch == Fetch::Fresh || !path.exists() {
                        save(&path, entry).await?;
                    }
                }
            }
        }
        let time = save(&file, &body).await?;
        convert(&body, time)
    }
}

fn usable<T>(file: &Path, result: Result<T, Error>, empty: fn(&T) -> bool) -> Option<T> {
    match &result {
        Ok(value) if empty(value) => Reuse::Negative.metadata(),
        Ok(_) => Reuse::Hit.metadata(),
        Err(e) => {
            Reuse::Invalid.metadata();
            tracing::warn!(file=%file.display(),error=%e,"invalid Open Library data, downloading again");
        }
    }
    result.ok()
}

async fn read(file: &Path) -> Option<(Value, i64)> {
    let value = files::read_json(file, |v| Ok(v.clone())).await?;
    Some((
        value,
        modified(file)
            .await
            .inspect_err(|_| Reuse::Error.metadata())
            .ok()?,
    ))
}

async fn modified(file: &Path) -> Result<i64, Error> {
    let time = tokio::fs::metadata(file)
        .await
        .and_then(|m| m.modified())
        .map_err(|e| Error::Storage(e.to_string()))?;
    let timestamp = jiff::Timestamp::try_from(time).map_err(|e| Error::Storage(e.to_string()))?;
    Ok(timestamp.as_second())
}

async fn save(file: &Path, value: &Value) -> Result<i64, Error> {
    files::write_atomic(file, value.to_string().as_bytes())
        .await
        .map_err(Error::Storage)?;
    modified(file).await
}
