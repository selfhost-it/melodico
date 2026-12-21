//! Open Library paths and pagination.
use super::{
    Error, OpenLibrary, normalize, query,
    raw::{self, Entity, id, key, required},
};
use melodico_core::books::model::{
    Author, AuthorSummary, Edition, Page, Rating, Work, WorkRef, WorkSummary,
};
use serde_json::Value;

const FIELDS: &str =
    "key,title,subtitle,author_name,author_key,first_publish_year,edition_count,cover_i,language";

// Catalog keys begin with a slash, but requests must stay relative to the configured mirror.
fn collection(kind: char) -> &'static str {
    raw::prefix(kind).trim_start_matches('/')
}

#[derive(Default, Debug)]
pub struct WorkSearch {
    pub q: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
}

impl OpenLibrary {
    pub async fn search_works(
        &self,
        search: &WorkSearch,
        page: u32,
    ) -> Result<Page<WorkSummary>, Error> {
        let mut query = Vec::new();
        for (field, value) in [
            ("q", &search.q),
            ("title", &search.title),
            ("author", &search.author),
        ] {
            if let Some(value) = value.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                query.push((field, value));
            }
        }
        if query.is_empty() || page == 0 {
            return Err(Error::Invalid("empty search or invalid page".into()));
        }
        let page = page.to_string();
        query.extend([("fields", FIELDS), ("limit", "10"), ("page", &page)]);
        let answer = self.get_json("search.json", &query).await?;
        normalize::page(&answer.body, "numFound", "docs", normalize::work_summary)
    }

    pub async fn search_authors(&self, q: &str, page: u32) -> Result<Page<AuthorSummary>, Error> {
        if q.trim().is_empty() || page == 0 {
            return Err(Error::Invalid("empty search or invalid page".into()));
        }
        let offset = (u64::from(page - 1) * 10).to_string();
        let answer = self
            .get_json(
                "search/authors.json",
                &[("q", q.trim()), ("limit", "10"), ("offset", &offset)],
            )
            .await?;
        normalize::page(&answer.body, "numFound", "docs", normalize::author_summary)
    }

    pub async fn subject(&self, name: &str, offset: u32) -> Result<Page<WorkSummary>, Error> {
        let slug = name.trim().to_lowercase().replace(' ', "_");
        if slug.is_empty() || slug.contains(['/', '\\', '?', '#', '%']) {
            return Err(Error::Invalid("invalid subject".into()));
        }
        let answer = self
            .get_json(
                &format!("subjects/{slug}.json"),
                &[("limit", "10"), ("offset", &offset.to_string())],
            )
            .await?;
        normalize::page(&answer.body, "work_count", "works", normalize::work_summary)
    }

    pub async fn work(&self, id: &str) -> Result<Work, Error> {
        normalize::work(&self.entity(id, 'W').await?)
    }
    pub async fn edition(&self, id: &str) -> Result<Edition, Error> {
        normalize::edition(&self.entity(id, 'M').await?)
    }
    pub async fn author(&self, id: &str) -> Result<Author, Error> {
        normalize::author(&self.entity(id, 'A').await?)
    }
    pub async fn isbn(&self, isbn: &str) -> Result<Edition, Error> {
        normalize::edition(&self.by_isbn(isbn).await?)
    }
    pub async fn ratings(&self, work: &str) -> Result<Option<Rating>, Error> {
        normalize::rating(&self.related(work, 'W', "ratings", None).await?)
    }
    pub async fn editions(&self, work: &str, offset: u32) -> Result<Page<Edition>, Error> {
        let body = self.related(work, 'W', "editions", Some(offset)).await?;
        normalize::editions(&body, jiff::Timestamp::now().as_second())
    }
    pub async fn author_works(&self, author: &str, offset: u32) -> Result<Page<WorkRef>, Error> {
        let body = self.related(author, 'A', "works", Some(offset)).await?;
        normalize::page(&body, "size", "entries", normalize::work_ref)
    }

    pub(super) async fn related(
        &self,
        record: &str,
        kind: char,
        resource: &str,
        offset: Option<u32>,
    ) -> Result<Value, Error> {
        let record = required(id(record, kind))?;
        let path = format!("{}{record}/{resource}.json", collection(kind));
        let offset = offset.map(|n| n.to_string());
        let mut query = vec![];
        if let Some(offset) = offset.as_deref() {
            query.extend([("limit", "50"), ("offset", offset)]);
        }
        Ok(self.get_json(&path, &query).await?.body)
    }

    pub(super) async fn entity(&self, record: &str, kind: char) -> Result<Entity, Error> {
        let record = required(id(record, kind))?;
        self.resolve(format!("{}{record}.json", collection(kind)), kind)
            .await
    }

    pub(super) async fn by_isbn(&self, isbn: &str) -> Result<Entity, Error> {
        let isbn = required(query::isbn(isbn))?;
        self.resolve(format!("isbn/{isbn}.json"), 'M').await
    }

    // Only follow catalog keys of the requested kind. Never use a location as an arbitrary URL.
    async fn resolve(&self, mut path: String, kind: char) -> Result<Entity, Error> {
        let mut aliases = Vec::new();
        for _ in 0..=3 {
            let answer = self.get_json(&path, &[]).await?;
            for p in [&path, &answer.path] {
                if let Some((_, file)) = p.rsplit_once('/')
                    && let Some(old) = id(file.trim_end_matches(".json"), kind)
                    && !aliases.contains(&old)
                {
                    aliases.push(old);
                }
            }
            if let Some(target) = raw::redirect(&answer.body, kind)? {
                path = format!("{}{target}.json", collection(kind));
                continue;
            }
            let canonical = required(key(&answer.body).and_then(|k| id(k, kind)))?;
            aliases.retain(|a| a != &canonical);
            return Ok(Entity {
                body: answer.body,
                id: canonical,
                aliases,
                fetched_at: jiff::Timestamp::now().as_second(),
            });
        }
        Err(Error::Invalid("too many catalog redirects".into()))
    }
}
