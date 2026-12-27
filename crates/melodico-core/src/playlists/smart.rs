//! Smart playlists: rules on the library, evaluated with the data of the owner each time
//! the playlist opens. The rules are a versioned JSON document, kept in `playlists.rules`: see
//! docs/smart-playlists.md, which the AI that writes rules follows too.

mod eval;
mod name;
mod sql;
mod store;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use eval::{Context, Outcome, evaluate, seed, tracks, until_midnight};
pub use name::{Names, artists};
pub use store::{PREVIEW, Preview, create, preview};
pub(crate) use store::{collage_tracks, columns, count, ordered_ids, page};

/// The version of the schema of the rules.
pub const VERSION: u32 = 1;
/// The most rules of a playlist.
pub const MAX_RULES: usize = 50;
/// The most ids in a genre or artist rule.
const MAX_IDS: usize = 50;
/// The largest "Solo i primi".
pub const MAX_LIMIT: u32 = 1000;
/// The first year a rule may name; the last is the current year.
pub const FIRST_YEAR: i64 = 1950;
/// The most plays a rule may name.
pub const MAX_PLAYS: i64 = 500;
/// The longest duration a rule may name, in minutes; the shortest is 1.
pub const MAX_MINUTES: i64 = 30;
/// The periods of "Ultimo ascolto" and "Aggiunto", in days: 7 and 30 days, 3 and 6 months, 1 year.
pub const DAYS: [i64; 5] = [7, 30, 90, 180, 365];

/// "tutte le regole" or "almeno una".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = SmartMatch)]
pub enum Match {
    #[default]
    All,
    Any,
}

/// The order of the tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = SmartOrder)]
pub enum Order {
    /// "voto più alto", then the most plays.
    Rating,
    /// "numero di ascolti", the most first.
    Plays,
    /// "durata, dai più lunghi".
    Longest,
    /// "durata, dai più corti".
    Shortest,
    /// "aggiunti di recente".
    Added,
    /// "ascoltati di recente"; tracks never played last.
    LastPlayed,
    /// "anno, dai più recenti".
    Year,
    /// "titolo, dalla A alla Z".
    Title,
    /// "artista e album": the main artist of the album, the year, the album, the disc, the number.
    ArtistAlbum,
    /// "a caso": the same order all day long.
    Random,
}

/// A rule as written: a field, an operator and a value (docs/smart-playlists.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = SmartRule)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub field: String,
    pub op: String,
    /// Null for `plays` `never`.
    #[serde(default)]
    #[schema(schema_with = value_schema)]
    pub value: Value,
}

/// The `OpenAPI` schema of [`Rule::value`].
fn value_schema() -> utoipa::openapi::schema::OneOfBuilder {
    use utoipa::openapi::schema::{ArrayBuilder, ObjectBuilder, OneOfBuilder, SchemaType, Type};
    let types = [Type::Integer, Type::Boolean, Type::String, Type::Null];
    OneOfBuilder::new()
        .description(Some("An integer, bool or string by field, null for plays never, or 1 to 50 ids for genre and artist."))
        .item(ObjectBuilder::new().schema_type(types.into_iter().collect::<SchemaType>()).build())
        .item(ArrayBuilder::new()
            .items(ObjectBuilder::new().schema_type(Type::Integer).build())
            .min_items(Some(1))
            .max_items(Some(MAX_IDS))
            .build())
}

/// The rules of a smart playlist, its order and its limit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = SmartRules)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    /// The version of the schema: 1.
    pub v: u32,
    /// `all`: a track meets every rule; `any`: at least one.
    #[serde(rename = "match")]
    pub matching: Match,
    /// No rules: the whole library.
    pub rules: Vec<Rule>,
    pub order: Order,
    /// "Solo i primi": at most this many tracks, 1 to 1000; null for every track.
    #[serde(default)]
    pub limit: Option<u32>,
}

/// What is wrong with a definition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = SmartProblem)]
pub struct Problem {
    /// The rule, from 0; null for the definition as a whole.
    pub rule: Option<usize>,
    /// For people.
    pub message: String,
}

/// A comparison of a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmp {
    Gte,
    Lte,
    Eq,
    Gt,
    Lt,
}

/// "Qualità": the three classes do not overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /// "Alta risoluzione": lossless with more than 16 bits or more than 48 kHz.
    Hires,
    /// "Lossless", but not high resolution.
    Lossless,
    /// "Compresso (MP3, AAC, Opus…)": every lossy format.
    Lossy,
}

/// A checked rule. A `bool` is true for "è", "negli ultimi" or "sì".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cond {
    /// The rating of the owner, 0 when not rated.
    Rating(Cmp, i64),
    /// The genre ids, main or not.
    Genre(bool, Vec<i64>),
    /// The artist ids, main or guest.
    Artist(bool, Vec<i64>),
    /// The year of the track, else of its album.
    Year(Cmp, i64),
    /// The plays of the owner: "mai ascoltato" is `Eq` 0.
    Plays(Cmp, i64),
    /// Played by the owner in the last days, or not.
    LastPlayed(bool, i64),
    /// Added in the last days, or before them.
    Added(bool, i64),
    /// A favorite of the owner, or not.
    Favorite(bool),
    Quality(bool, Quality),
    /// Minutes.
    Duration(Cmp, i64),
}

/// A checked definition, ready to evaluate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub matching: Match,
    /// The rules, in order.
    pub conds: Vec<Cond>,
    pub order: Order,
    pub limit: Option<u32>,
}

impl Definition {
    /// The checked definition, or every problem.
    pub fn check(&self) -> Result<Checked, Vec<Problem>> {
        self.check_in(i64::from(jiff::ZonedDateTime::now().year()))
    }

    /// [`Definition::check`] when the current year is `this_year`.
    pub fn check_in(&self, this_year: i64) -> Result<Checked, Vec<Problem>> {
        let mut problems = Vec::new();
        let mut whole = |message: &str| {
            problems.push(Problem {
                rule: None,
                message: message.to_owned(),
            });
        };
        if self.v != VERSION {
            whole("the version of the rules is 1");
        }
        if self.rules.len() > MAX_RULES {
            whole("a smart playlist has at most 50 rules");
        }
        if self.limit.is_some_and(|n| !(1..=MAX_LIMIT).contains(&n)) {
            whole("the limit goes from 1 to 1000 tracks");
        }
        let mut conds = Vec::with_capacity(self.rules.len());
        for (i, rule) in self.rules.iter().enumerate() {
            match rule.check(this_year) {
                Ok(cond) => conds.push(cond),
                Err(message) => problems.push(Problem {
                    rule: Some(i),
                    message: message.to_owned(),
                }),
            }
        }
        if problems.is_empty() {
            Ok(Checked {
                matching: self.matching,
                conds,
                order: self.order,
                limit: self.limit,
            })
        } else {
            Err(problems)
        }
    }
}

const BAD_OP: &str = "this operator does not apply to this field";

impl Rule {
    fn ids(&self, invalid: &'static str) -> Result<Vec<i64>, &'static str> {
        let values = self
            .value
            .as_array()
            .map_or_else(|| std::slice::from_ref(&self.value), Vec::as_slice);
        if !(1..=MAX_IDS).contains(&values.len()) {
            return Err("select 1 to 50 ids");
        }
        let mut ids = Vec::with_capacity(values.len());
        for value in values {
            let id = value.as_i64().filter(|id| *id > 0).ok_or(invalid)?;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        Ok(ids)
    }

    fn check(&self, this_year: i64) -> Result<Cond, &'static str> {
        use Cmp::{Eq, Gt, Gte, Lt, Lte};
        let op = self.op.as_str();
        let cmp = |ops: &[(&str, Cmp)]| {
            ops.iter()
                .find(|(o, _)| *o == op)
                .map(|(_, c)| *c)
                .ok_or(BAD_OP)
        };
        let pick = |yes: &str, no: &str| match op {
            o if o == yes => Ok(true),
            o if o == no => Ok(false),
            _ => Err(BAD_OP),
        };
        let int = |low: i64, high: i64, message| {
            self.value
                .as_i64()
                .filter(|v| (low..=high).contains(v))
                .ok_or(message)
        };
        let days = || {
            self.value
                .as_i64()
                .filter(|d| DAYS.contains(d))
                .ok_or("a period is 7, 30, 90, 180 or 365 days")
        };
        let order = [("gte", Gte), ("lte", Lte), ("eq", Eq)];
        Ok(match self.field.as_str() {
            "rating" => Cond::Rating(cmp(&order)?, int(1, 5, "a rating has 1 to 5 stars")?),
            "genre" => Cond::Genre(pick("is", "not")?, self.ids("a genre is a genre id")?),
            "artist" => Cond::Artist(pick("is", "not")?, self.ids("an artist is an artist id")?),
            "year" => Cond::Year(
                cmp(&order)?,
                int(FIRST_YEAR, this_year, "a year goes from 1950 to this year")?,
            ),
            "plays" if op == "never" => match self.value {
                Value::Null => Cond::Plays(Eq, 0),
                _ => return Err("never takes no value"),
            },
            "plays" => Cond::Plays(
                cmp(&[("gte", Gte), ("lte", Lte)])?,
                int(0, MAX_PLAYS, "plays go from 0 to 500")?,
            ),
            "last_played" => Cond::LastPlayed(pick("within", "not_within")?, days()?),
            "added" => Cond::Added(pick("within", "before")?, days()?),
            "favorite" if op == "is" => {
                Cond::Favorite(self.value.as_bool().ok_or("favorite is true or false")?)
            }
            "favorite" => return Err(BAD_OP),
            "quality" => Cond::Quality(
                pick("is", "not")?,
                match self.value.as_str() {
                    Some("hires") => Quality::Hires,
                    Some("lossless") => Quality::Lossless,
                    Some("lossy") => Quality::Lossy,
                    _ => return Err("a quality is hires, lossless or lossy"),
                },
            ),
            "duration" => Cond::Duration(
                cmp(&[("gt", Gt), ("lt", Lt)])?,
                int(1, MAX_MINUTES, "a duration goes from 1 to 30 minutes")?,
            ),
            _ => return Err("unknown field"),
        })
    }
}

#[cfg(test)]
mod tests;
