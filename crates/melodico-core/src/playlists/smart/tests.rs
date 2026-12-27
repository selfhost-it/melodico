use serde_json::json;

use super::*;

/// The checked rule of `field`, `op` and `value`, in 2026.
fn one(field: &str, op: &str, value: Value) -> Result<Cond, String> {
    let def = Definition {
        v: 1,
        matching: Match::All,
        rules: vec![Rule {
            field: field.to_owned(),
            op: op.to_owned(),
            value,
        }],
        order: Order::Random,
        limit: None,
    };
    match def.check_in(2026) {
        Ok(checked) => Ok(checked.conds[0].clone()),
        Err(problems) => {
            assert_eq!(problems.len(), 1);
            assert_eq!(problems[0].rule, Some(0));
            Err(problems[0].message.clone())
        }
    }
}

fn wrong(field: &str, op: &str, value: Value) -> String {
    one(field, op, value).expect_err("must be refused")
}

#[test]
fn rating_takes_1_to_5_stars() {
    assert_eq!(
        one("rating", "gte", json!(4)),
        Ok(Cond::Rating(Cmp::Gte, 4))
    );
    assert_eq!(
        one("rating", "lte", json!(1)),
        Ok(Cond::Rating(Cmp::Lte, 1))
    );
    assert_eq!(one("rating", "eq", json!(5)), Ok(Cond::Rating(Cmp::Eq, 5)));
    for value in [json!(0), json!(6), json!(4.5), json!("4"), Value::Null] {
        assert_eq!(wrong("rating", "gte", value), "a rating has 1 to 5 stars");
    }
    assert_eq!(wrong("rating", "is", json!(4)), BAD_OP);
}

#[test]
fn genre_and_artist_take_an_id() {
    assert_eq!(one("genre", "is", json!(3)), Ok(Cond::Genre(true, vec![3])));
    assert_eq!(
        one("genre", "not", json!(3)),
        Ok(Cond::Genre(false, vec![3]))
    );
    assert_eq!(
        one("artist", "is", json!(7)),
        Ok(Cond::Artist(true, vec![7]))
    );
    assert_eq!(
        one("artist", "not", json!(7)),
        Ok(Cond::Artist(false, vec![7]))
    );
    assert_eq!(wrong("genre", "is", json!("Jazz")), "a genre is a genre id");
    assert_eq!(wrong("genre", "is", json!(0)), "a genre is a genre id");
    assert_eq!(
        wrong("artist", "is", json!(-1)),
        "an artist is an artist id"
    );
    assert_eq!(wrong("artist", "gte", json!(7)), BAD_OP);
}

#[test]
fn year_goes_from_1950_to_this_year() {
    assert_eq!(
        one("year", "gte", json!(1950)),
        Ok(Cond::Year(Cmp::Gte, 1950))
    );
    assert_eq!(
        one("year", "lte", json!(2026)),
        Ok(Cond::Year(Cmp::Lte, 2026))
    );
    assert_eq!(
        one("year", "eq", json!(1999)),
        Ok(Cond::Year(Cmp::Eq, 1999))
    );
    for value in [json!(1949), json!(2027)] {
        assert_eq!(
            wrong("year", "eq", value),
            "a year goes from 1950 to this year"
        );
    }
    assert_eq!(wrong("year", "gt", json!(2000)), BAD_OP);
}

#[test]
fn plays_go_from_0_to_500_and_never_takes_no_value() {
    assert_eq!(one("plays", "gte", json!(0)), Ok(Cond::Plays(Cmp::Gte, 0)));
    assert_eq!(
        one("plays", "lte", json!(500)),
        Ok(Cond::Plays(Cmp::Lte, 500))
    );
    assert_eq!(
        one("plays", "never", Value::Null),
        Ok(Cond::Plays(Cmp::Eq, 0))
    );
    assert_eq!(wrong("plays", "never", json!(0)), "never takes no value");
    assert_eq!(wrong("plays", "gte", json!(501)), "plays go from 0 to 500");
    assert_eq!(wrong("plays", "gte", json!(-1)), "plays go from 0 to 500");
    assert_eq!(wrong("plays", "eq", json!(3)), BAD_OP);
}

#[test]
fn last_played_and_added_take_a_fixed_period() {
    for days in DAYS {
        assert_eq!(
            one("last_played", "within", json!(days)),
            Ok(Cond::LastPlayed(true, days))
        );
        assert_eq!(
            one("added", "before", json!(days)),
            Ok(Cond::Added(false, days))
        );
    }
    assert_eq!(
        one("last_played", "not_within", json!(90)),
        Ok(Cond::LastPlayed(false, 90))
    );
    assert_eq!(one("added", "within", json!(30)), Ok(Cond::Added(true, 30)));
    let period = "a period is 7, 30, 90, 180 or 365 days";
    assert_eq!(wrong("last_played", "within", json!(10)), period);
    assert_eq!(wrong("added", "within", json!("30")), period);
    assert_eq!(wrong("added", "not_within", json!(30)), BAD_OP);
    assert_eq!(wrong("last_played", "before", json!(30)), BAD_OP);
}

#[test]
fn favorite_is_yes_or_no() {
    assert_eq!(one("favorite", "is", json!(true)), Ok(Cond::Favorite(true)));
    assert_eq!(
        one("favorite", "is", json!(false)),
        Ok(Cond::Favorite(false))
    );
    assert_eq!(
        wrong("favorite", "is", json!(1)),
        "favorite is true or false"
    );
    assert_eq!(wrong("favorite", "not", json!(true)), BAD_OP);
}

#[test]
fn quality_is_one_of_three_classes() {
    assert_eq!(
        one("quality", "is", json!("hires")),
        Ok(Cond::Quality(true, Quality::Hires))
    );
    assert_eq!(
        one("quality", "not", json!("lossless")),
        Ok(Cond::Quality(false, Quality::Lossless))
    );
    assert_eq!(
        one("quality", "is", json!("lossy")),
        Ok(Cond::Quality(true, Quality::Lossy))
    );
    assert_eq!(
        wrong("quality", "is", json!("mp3")),
        "a quality is hires, lossless or lossy"
    );
    assert_eq!(wrong("quality", "gte", json!("hires")), BAD_OP);
}

#[test]
fn duration_goes_from_1_to_30_minutes() {
    assert_eq!(
        one("duration", "gt", json!(5)),
        Ok(Cond::Duration(Cmp::Gt, 5))
    );
    assert_eq!(
        one("duration", "lt", json!(30)),
        Ok(Cond::Duration(Cmp::Lt, 30))
    );
    for value in [json!(0), json!(31)] {
        assert_eq!(
            wrong("duration", "gt", value),
            "a duration goes from 1 to 30 minutes"
        );
    }
    assert_eq!(wrong("duration", "gte", json!(5)), BAD_OP);
}

#[test]
fn an_unknown_field_is_refused() {
    assert_eq!(wrong("mood", "is", json!("happy")), "unknown field");
}

#[test]
fn every_problem_names_its_rule() {
    let def: Definition = serde_json::from_value(json!({
        "v": 2, "match": "any", "order": "rating", "limit": 0,
        "rules": [
            {"field": "rating", "op": "gte", "value": 4},
            {"field": "year", "op": "gte", "value": 1900},
            {"field": "plays", "op": "never"},
            {"field": "genre", "op": "maybe", "value": 1}
        ]
    }))
    .unwrap();
    let problems = def.check_in(2026).unwrap_err();
    let at: Vec<Option<usize>> = problems.iter().map(|p| p.rule).collect();
    assert_eq!(at, [None, None, Some(1), Some(3)]);
    assert_eq!(problems[0].message, "the version of the rules is 1");
    assert_eq!(problems[1].message, "the limit goes from 1 to 1000 tracks");
}

#[test]
fn a_definition_has_at_most_50_rules() {
    let rule = json!({"field": "favorite", "op": "is", "value": true});
    let def = |n: usize| -> Definition {
        serde_json::from_value(json!({
            "v": 1, "match": "all", "order": "title", "limit": 1000, "rules": vec![rule.clone(); n]
        }))
        .unwrap()
    };
    assert_eq!(def(50).check_in(2026).unwrap().conds.len(), 50);
    let problems = def(51).check_in(2026).unwrap_err();
    assert_eq!(problems[0].message, "a smart playlist has at most 50 rules");
}

#[test]
fn the_json_keeps_its_shape_and_refuses_unknown_keys() {
    let json = json!({
        "v": 1, "match": "all", "order": "artist_album", "limit": null,
        "rules": [{"field": "plays", "op": "never", "value": null}]
    });
    let def: Definition = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(def.matching, Match::All);
    assert_eq!(def.order, Order::ArtistAlbum);
    assert_eq!(serde_json::to_value(&def).unwrap(), json);
    let every: Vec<Order> = serde_json::from_value(json!([
        "rating",
        "plays",
        "longest",
        "shortest",
        "added",
        "last_played",
        "year",
        "title",
        "artist_album",
        "random"
    ]))
    .unwrap();
    assert_eq!(every.len(), 10);
    let extra = json!({"v": 1, "match": "all", "order": "title", "rules": [], "sql": "x"});
    assert!(serde_json::from_value::<Definition>(extra).is_err());
    let extra = json!({"v": 1, "match": "all", "order": "title",
                       "rules": [{"field": "rating", "op": "gte", "value": 1, "x": 1}]});
    assert!(serde_json::from_value::<Definition>(extra).is_err());
    let no_limit: Definition =
        serde_json::from_value(json!({"v": 1, "match": "any", "order": "title", "rules": []}))
            .unwrap();
    assert_eq!(no_limit.limit, None);
    assert_eq!(no_limit.check_in(2026).unwrap().conds, []);
}

#[test]
fn only_artist_and_genre_accept_one_to_fifty_positive_ids() {
    for field in ["artist", "genre"] {
        let ids = (1..=50).collect::<Vec<i64>>();
        assert!(one(field, "is", json!(ids)).is_ok());
        for value in [
            json!([]),
            json!(vec![1; 51]),
            json!([1, 0]),
            json!([true]),
            json!([1.5]),
            json!([[1]]),
        ] {
            assert!(one(field, "not", value).is_err());
        }
    }
    assert!(one("rating", "gte", json!([4])).is_err());
}

#[test]
fn smart_names_fit_even_when_a_single_genre_is_too_long() {
    let names = name::phrase(Some(&"è".repeat(205)), Some(4));
    for name in [names.it, names.en] {
        assert_eq!(name.chars().count(), 200);
    }
}
