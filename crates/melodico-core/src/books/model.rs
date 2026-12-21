//! Provider identifiers are scoped to a catalog. Timestamps are Unix seconds.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use utoipa::ToSchema;

#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
#[schema(as=BookWork)]
pub struct Work {
    pub id: String,
    #[serde(skip)]
    pub aliases: Vec<String>,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub first_publish_year: Option<i32>,
    pub subjects: Vec<String>,
    pub cover_ids: Vec<i64>,
    pub author_ids: Vec<String>,
    pub links: Vec<Link>,
    pub fetched_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
#[schema(as=BookEdition)]
pub struct Edition {
    pub id: String,
    #[serde(skip)]
    pub aliases: Vec<String>,
    pub work_id: Option<String>,
    pub title: String,
    pub subtitle: Option<String>,
    pub isbn_10: Vec<String>,
    pub isbn_13: Vec<String>,
    pub languages: Vec<String>,
    pub publishers: Vec<String>,
    pub publish_date: Option<String>,
    pub pages: Option<u32>,
    pub physical_format: Option<String>,
    pub cover_ids: Vec<i64>,
    pub external_ids: BTreeMap<String, Vec<String>>,
    pub fetched_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
#[schema(as=BookAuthor)]
pub struct Author {
    pub id: String,
    #[serde(skip)]
    pub aliases: Vec<String>,
    pub name: String,
    pub alternate_names: Vec<String>,
    pub bio: Option<String>,
    pub birth_date: Option<String>,
    pub death_date: Option<String>,
    pub photo_ids: Vec<i64>,
    pub links: Vec<Link>,
    pub external_ids: BTreeMap<String, String>,
    pub fetched_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, ToSchema)]
#[schema(as=BookRating)]
pub struct Rating {
    pub average: f64,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[schema(as=BookLink)]
pub struct Link {
    pub title: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
#[schema(as=BookAuthorRef)]
pub struct AuthorRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[schema(as=BookWorkRef)]
pub struct WorkRef {
    pub id: String,
    pub title: String,
    pub cover_id: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
#[schema(as=BookWorkSummary)]
pub struct WorkSummary {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub authors: Vec<AuthorRef>,
    pub first_publish_year: Option<i32>,
    pub edition_count: Option<u32>,
    pub languages: Vec<String>,
    pub cover_id: Option<i64>,
    pub edition_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, ToSchema)]
#[schema(as=BookAuthorSummary)]
pub struct AuthorSummary {
    pub id: String,
    pub name: String,
    pub alternate_names: Vec<String>,
    pub birth_date: Option<String>,
    pub death_date: Option<String>,
    pub top_work: Option<String>,
    pub work_count: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Page<T> {
    pub total: u64,
    pub items: Vec<T>,
}
