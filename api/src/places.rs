//! The US places people pick their city from. The list is made by dev/places.py from public Census files.

use std::sync::LazyLock;

use axum::{Json, extract::Query};
use serde::Deserialize;

use crate::auth::Member;

pub struct Place {
    /// Such as "Richardson, TX".
    pub name: &'static str,
    pub lat: f64,
    pub lon: f64,
    key: String,
}

/// The places with the most people come first.
static PLACES: LazyLock<Vec<Place>> = LazyLock::new(|| {
    include_str!("places.tsv")
        .lines()
        .map(|line| {
            let mut parts = line.split('\t');
            let mut next = || parts.next().expect("places.tsv has three columns");
            let name = next();
            Place {
                name,
                lat: next().parse().expect("a latitude"),
                lon: next().parse().expect("a longitude"),
                key: key(name),
            }
        })
        .collect()
});

/// The way people type a place: "st louis mo" and "Saint Louis, MO" are the same.
fn key(text: &str) -> String {
    let plain: String = text
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'á' => Some('a'),
            'č' => Some('c'),
            'é' => Some('e'),
            'í' => Some('i'),
            'ñ' => Some('n'),
            'ó' => Some('o'),
            'ú' | 'ü' => Some('u'),
            '.' | '\'' | '’' | '\u{307}' => None,
            c if c.is_alphanumeric() => Some(c),
            _ => Some(' '),
        })
        .collect();
    let words = plain.split_whitespace().map(|w| match w {
        "saint" => "st",
        "fort" => "ft",
        "mount" => "mt",
        w => w,
    });
    words.collect::<Vec<_>>().join(" ")
}

pub fn find(name: &str) -> Option<&'static Place> {
    let key = key(name);
    PLACES.iter().find(|p| p.key == key)
}

fn suggest(typed: &str) -> Vec<&'static str> {
    let key = key(typed);
    if key.len() < 2 {
        return vec![];
    }
    let later_word = format!(" {key}");
    let starts = PLACES.iter().filter(|p| p.key.starts_with(&key));
    let contains = PLACES
        .iter()
        .filter(|p| !p.key.starts_with(&key) && p.key.contains(&later_word));
    starts.chain(contains).take(6).map(|p| p.name).collect()
}

#[derive(Deserialize)]
pub struct Typed {
    q: String,
}

pub async fn list(_: Member, Query(typed): Query<Typed>) -> Json<Vec<&'static str>> {
    Json(suggest(&typed.q))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_big_places_first() {
        assert_eq!(suggest("rich")[0], "Richmond, VA");
        assert_eq!(suggest("Richardson")[0], "Richardson, TX");
        assert_eq!(suggest("saint louis")[0], "St. Louis, MO");
        assert_eq!(suggest("ft worth")[0], "Fort Worth, TX");
        assert_eq!(suggest("mayaguez")[0], "Mayagüez, PR");
        assert_eq!(suggest("brooklyn")[0], "Brooklyn, NY");
        assert!(suggest("vegas").contains(&"Las Vegas, NV"));
        assert!(suggest("portland me").contains(&"Portland, ME"));
        assert!(suggest("r").is_empty() && suggest("qqqq").is_empty());
    }

    #[test]
    fn every_place_can_be_picked() {
        let mut keys = std::collections::HashSet::new();
        for p in PLACES.iter() {
            assert!(p.name.chars().count() <= 80 && (-180.0..=180.0).contains(&p.lon));
            assert!((15.0..=72.0).contains(&p.lat), "{}", p.name);
            assert!(keys.insert(&p.key), "{} is hidden by another place", p.name);
        }
        assert_eq!(find("richardson, tx").unwrap().name, "Richardson, TX");
        assert!(find("Richardson").is_none() && find("").is_none());
    }
}
