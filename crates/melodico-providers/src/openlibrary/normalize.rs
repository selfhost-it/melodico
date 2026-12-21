//! Conversion to the bibliographic model.
use super::raw::{Entity, id, key, list, number, required, strings, text};
use super::{Error, query};
use melodico_core::books::model::{
    Author, AuthorRef, AuthorSummary, Edition, Link, Page, Rating, Work, WorkRef, WorkSummary,
};
use serde_json::Value;
use std::collections::HashSet;
use url::Url;

fn string(v: &Value) -> Option<String> {
    text(v).map(|s| s.replace("\r\n", "\n"))
}

fn year(date: &str) -> Option<i32> {
    date.split(|c: char| !c.is_ascii_digit())
        .filter(|s| s.len() == 4)
        .filter_map(|s| s.parse().ok())
        .find(|n| (1000..=2100).contains(n))
}

fn images(v: &Value) -> Vec<i64> {
    let mut seen = HashSet::new();
    list(v)
        .filter_map(Value::as_i64)
        .filter(|n| *n > 0 && seen.insert(*n))
        .collect()
}

fn links(v: &Value) -> Vec<Link> {
    let mut seen = HashSet::new();
    list(&v["links"])
        .chain([&v["wikipedia"]])
        .filter_map(|link| {
            let url = text(&link["url"]).or_else(|| text(link))?;
            let parsed = Url::parse(url).ok()?;
            if !matches!(parsed.scheme(), "http" | "https") || !seen.insert(url) {
                return None;
            }
            Some(Link {
                title: text(&link["title"]).unwrap_or(parsed.host_str()?).into(),
                url: url.into(),
            })
        })
        .collect()
}

pub fn work(entity: &Entity) -> Result<Work, Error> {
    let v = &entity.body;
    let mut seen = HashSet::new();
    let author_ids = list(&v["authors"])
        .filter_map(|a| {
            let k = key(&a["author"]).or_else(|| key(a))?;
            id(k, 'A')
        })
        .filter(|s| seen.insert(s.clone()))
        .collect();
    Ok(Work {
        id: entity.id.clone(),
        aliases: entity.aliases.clone(),
        fetched_at: entity.fetched_at,
        title: required(string(&v["title"]))?,
        subtitle: string(&v["subtitle"]),
        description: string(&v["description"]),
        first_publish_year: text(&v["first_publish_date"]).and_then(year),
        subjects: list(&v["subjects"]).filter_map(string).take(50).collect(),
        cover_ids: images(&v["covers"]),
        author_ids,
        links: links(v),
    })
}

fn isbns(value: &Value, len: usize) -> Vec<String> {
    list(value)
        .filter_map(text)
        .map(query::clean)
        .filter(|s| {
            s.len() == len
                && s.bytes()
                    .enumerate()
                    .all(|(i, b)| b.is_ascii_digit() || (len == 10 && i == 9 && b == b'X'))
        })
        .collect()
}

pub fn edition(entity: &Entity) -> Result<Edition, Error> {
    let v = &entity.body;
    Ok(Edition {
        id: entity.id.clone(),
        aliases: entity.aliases.clone(),
        fetched_at: entity.fetched_at,
        work_id: key(&v["works"][0]).and_then(|k| id(k, 'W')),
        title: required(string(&v["title"]))?,
        subtitle: string(&v["subtitle"]),
        isbn_10: isbns(&v["isbn_10"], 10),
        isbn_13: isbns(&v["isbn_13"], 13),
        languages: list(&v["languages"])
            .filter_map(key)
            .map(|s| s.trim_start_matches("/languages/").into())
            .collect(),
        publishers: strings(&v["publishers"]),
        publish_date: string(&v["publish_date"]),
        pages: number(&v["number_of_pages"]),
        physical_format: string(&v["physical_format"]),
        cover_ids: images(&v["covers"]),
        external_ids: v["identifiers"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, value)| (key.clone(), strings(value)))
            .collect(),
    })
}

pub fn author(entity: &Entity) -> Result<Author, Error> {
    let v = &entity.body;
    Ok(Author {
        id: entity.id.clone(),
        aliases: entity.aliases.clone(),
        fetched_at: entity.fetched_at,
        name: required(string(&v["name"]))?,
        alternate_names: strings(&v["alternate_names"]),
        bio: string(&v["bio"]),
        birth_date: string(&v["birth_date"]),
        death_date: string(&v["death_date"]),
        photo_ids: images(&v["photos"]),
        links: links(v),
        external_ids: v["remote_ids"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), string(v)?)))
            .collect(),
    })
}

pub fn rating(v: &Value) -> Result<Option<Rating>, Error> {
    let summary = &v["summary"];
    if !summary.is_object() {
        return Err(Error::Invalid("missing rating summary".into()));
    }
    Ok(
        match (summary["average"].as_f64(), number(&summary["count"])) {
            (Some(average), Some(count)) if count > 0 => Some(Rating { average, count }),
            _ => None,
        },
    )
}

pub fn work_ref(v: &Value) -> Option<WorkRef> {
    Some(WorkRef {
        id: id(key(v)?, 'W')?,
        title: string(&v["title"])?,
        cover_id: images(&v["covers"]).first().copied(),
    })
}

pub fn work_summary(v: &Value) -> Option<WorkSummary> {
    let authors = list(&v["author_key"])
        .zip(list(&v["author_name"]))
        .filter_map(|(a, n)| {
            Some(AuthorRef {
                id: id(key(a)?, 'A')?,
                name: string(n)?,
            })
        })
        .chain(list(&v["authors"]).filter_map(|a| {
            Some(AuthorRef {
                id: id(key(a)?, 'A')?,
                name: string(&a["name"])?,
            })
        }))
        .collect();
    Some(WorkSummary {
        id: id(key(v)?, 'W')?,
        title: string(&v["title"])?,
        subtitle: string(&v["subtitle"]),
        authors,
        first_publish_year: v["first_publish_year"]
            .as_i64()
            .and_then(|n| n.try_into().ok()),
        edition_count: number(&v["edition_count"]),
        languages: strings(&v["language"]),
        cover_id: v["cover_i"]
            .as_i64()
            .or_else(|| v["cover_id"].as_i64())
            .filter(|n| *n > 0),
        edition_id: None,
    })
}

pub fn author_summary(v: &Value) -> Option<AuthorSummary> {
    Some(AuthorSummary {
        id: id(key(v)?, 'A')?,
        name: string(&v["name"])?,
        alternate_names: strings(&v["alternate_names"]),
        birth_date: string(&v["birth_date"]),
        death_date: string(&v["death_date"]),
        top_work: string(&v["top_work"]),
        work_count: number(&v["work_count"]),
    })
}

pub fn page<T>(
    v: &Value,
    count: &str,
    items: &str,
    convert: impl Fn(&Value) -> Option<T>,
) -> Result<Page<T>, Error> {
    let total = v[count]
        .as_u64()
        .ok_or_else(|| Error::Invalid("missing total".into()))?;
    if !v[items].is_array() && total != 0 {
        return Err(Error::Invalid("missing page".into()));
    }
    let mut seen = HashSet::new();
    let items = list(&v[items])
        .filter_map(|v| {
            let item = convert(v)?;
            seen.insert(key(v)?.rsplit('/').next()?.to_ascii_uppercase())
                .then_some(item)
        })
        .collect();
    Ok(Page { total, items })
}

pub fn entry(v: &Value, fetched_at: i64) -> Option<Entity> {
    Some(Entity {
        body: v.clone(),
        id: id(key(v)?, 'M')?,
        aliases: vec![],
        fetched_at,
    })
}

pub fn editions(v: &Value, fetched_at: i64) -> Result<Page<Edition>, Error> {
    page(v, "size", "entries", |v| {
        edition(&entry(v, fetched_at)?).ok()
    })
}

#[cfg(test)]
mod tests;
