use std::time::Duration;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use axum_extra::extract::Query;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, types::Json as Jsonb};
use uuid::Uuid;

use crate::{
    App,
    auth::{Input, Member},
    error::{Error, Result},
    places, text,
};

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Shelf {
    games: Vec<String>,
    movies: Vec<String>,
    shows: Vec<String>,
    books: Vec<String>,
}

/// What members see of each other: an age, never a birthdate, and no email.
#[derive(Serialize, FromRow)]
pub struct Profile {
    id: Uuid,
    name: String,
    age: i32,
    gender: Option<String>,
    city: String,
    /// Between their city and yours, if both are known.
    miles: Option<i32>,
    bio: String,
    looking_for: Vec<String>,
    platforms: Vec<String>,
    hobbies: Vec<String>,
    pets: Option<String>,
    kids: Option<String>,
    drinking: Option<String>,
    theme: String,
    shelf: Jsonb<Shelf>,
    /// The main photo comes first.
    photos: Vec<Uuid>,
    /// Only for its owner.
    #[serde(skip)]
    interested_in: Vec<String>,
}

#[derive(Serialize)]
pub struct Me {
    #[serde(flatten)]
    profile: Profile,
    interested_in: Vec<String>,
    email: String,
    appearance: String,
    /// Email when someone writes while they're away.
    message_emails: bool,
    /// Can review reports.
    admin: bool,
}

/// Every profile query starts here, so people who haven't confirmed their email never show up. $1 is who is asking.
macro_rules! profiles {
    ($rest:literal) => {
        concat!(
            "select p.user_id as id, p.name, a.age, p.gender, p.city, round(d.miles)::int as miles, p.bio,
                    p.looking_for, p.platforms, p.hobbies, p.pets, p.kids, p.drinking, p.theme, p.interested_in,
                    array(select id from photos where user_id = p.user_id order by position, id) as photos,
                    (select coalesce(jsonb_object_agg(kind, titles), '{}') from (
                        select kind, jsonb_agg(title order by position) as titles
                        from shelf_items where user_id = p.user_id group by kind) s) as shelf,
                    count(*) over () as total
             from profiles p
             join profiles me on me.user_id = $1
             -- Blocks hide people from each other both ways. Offset 0 makes Postgres look up each person's account by id. Left to guess, it once took 45 seconds.
             cross join lateral (
                 select created_at from users where id = p.user_id and email_verified_at is not null and suspended_at is null
                   and not exists (select from blocks where (blocker, blocked) in (($1, p.user_id), (p.user_id, $1)))
                 offset 0) u
             cross join lateral (select date_part('year', age(p.birthdate))::int as age) a
             cross join lateral (select miles_between(me.lat, me.lon, p.lat, p.lon) as miles) d ",
            $rest
        )
    };
}

pub async fn me(State(app): State<App>, Member(id): Member) -> Result<Json<Me>> {
    let mut profile = find(&app, id, id).await?;
    let interested_in = std::mem::take(&mut profile.interested_in);
    let (email, appearance, message_emails, admin) = sqlx::query_as(
        "select email, appearance, message_emails, is_admin from users where id = $1",
    )
    .bind(id)
    .fetch_one(&app.db)
    .await?;
    Ok(Json(Me {
        profile,
        interested_in,
        email,
        appearance,
        message_emails,
        admin,
    }))
}

/// Everything on the edit page except photos, which are saved as soon as they're added.
#[derive(Deserialize)]
pub struct Edit {
    name: String,
    gender: Option<String>,
    interested_in: Vec<String>,
    looking_for: Vec<String>,
    city: String,
    bio: String,
    platforms: Vec<String>,
    hobbies: Vec<String>,
    pets: Option<String>,
    kids: Option<String>,
    drinking: Option<String>,
    theme: String,
    shelf: Shelf,
}

// The website has the same lists in web/src/options.ts.
const GENDERS: &[&str] = &["Woman", "Man", "Nonbinary"];
const GOALS: &[&str] = &["Dating", "Friends", "Someone to play with"];
const PLATFORMS: &[&str] = &["PC", "Switch", "PlayStation", "Xbox", "Mobile", "Tabletop"];
const PETS: &[&str] = &[
    "Dog",
    "Cat",
    "Dog and cat",
    "Other pets",
    "No pets",
    "Want someday",
];
const KIDS: &[&str] = &[
    "Have kids",
    "Want kids",
    "Don't want kids",
    "Open to kids",
    "Not sure",
];
const DRINKING: &[&str] = &["Never", "Sometimes", "Often", "Sober"];

pub async fn save(
    State(app): State<App>,
    Member(me): Member,
    Input(edit): Input<Edit>,
) -> Result<StatusCode> {
    let name = text::line("first name", &edit.name, 40)?;
    if name.is_empty() {
        return Err(Error::invalid("Add your first name."));
    }
    if edit.city.trim().is_empty() {
        return Err(Error::invalid("Add your city so people can find you."));
    }
    let city = places::find(&edit.city).ok_or(Error::invalid(
        "We don't know that city. Pick one from the list, or a bigger place nearby.",
    ))?;
    let goals = choices(edit.looking_for, GOALS)?;
    if goals.is_empty() {
        return Err(Error::invalid("Pick what you're looking for."));
    }
    let bio = text::paragraphs("bio", &edit.bio, 1000)?;
    let hobbies = titles("hobbies", "hobby", edit.hobbies, 10, 24)?;
    let (mut kinds, mut positions, mut names) = (vec![], vec![], vec![]);
    for (kind, label, one, list, max) in [
        ("games", "games", "game", edit.shelf.games, 5),
        ("movies", "movies", "movie", edit.shelf.movies, 3),
        ("shows", "TV shows", "TV show", edit.shelf.shows, 3),
        ("books", "books", "book", edit.shelf.books, 3),
    ] {
        for (i, title) in titles(label, one, list, max, 26)?.into_iter().enumerate() {
            kinds.push(kind);
            positions.push(i as i16 + 1);
            names.push(title);
        }
    }

    let mut tx = app.db.begin().await?;
    sqlx::query(
        "update profiles set name = $2, gender = $3, interested_in = $4, looking_for = $5, city = $6, bio = $7,
             platforms = $8, hobbies = $9, pets = $10, kids = $11, drinking = $12, theme = $13, lat = $14, lon = $15, updated_at = now()
         where user_id = $1",
    )
    .bind(me)
    .bind(name)
    .bind(choice(edit.gender, GENDERS)?)
    .bind(choices(edit.interested_in, GENDERS)?)
    .bind(goals)
    .bind(city.name)
    .bind(bio)
    .bind(choices(edit.platforms, PLATFORMS)?)
    .bind(hobbies)
    .bind(choice(edit.pets, PETS)?)
    .bind(choice(edit.kids, KIDS)?)
    .bind(choice(edit.drinking, DRINKING)?)
    // The website shows its default for a name it doesn't know, so a theme can be dropped later.
    .bind(text::line("theme", &edit.theme, 40)?)
    .bind(city.lat)
    .bind(city.lon)
    .execute(&mut *tx)
    .await?;
    sqlx::query("delete from shelf_items where user_id = $1")
        .bind(me)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "insert into shelf_items (user_id, kind, position, title)
         select $1, * from unnest($2::text[], $3::smallint[], $4::text[])",
    )
    .bind(me)
    .bind(kinds)
    .bind(positions)
    .bind(names)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

fn choice(value: Option<String>, allowed: &[&str]) -> Result<Option<String>> {
    match value {
        Some(v) if !allowed.contains(&v.as_str()) => Err(not_listed()),
        v => Ok(v),
    }
}

/// Keeps the website's order, whatever order they were picked in.
fn choices(picked: Vec<String>, allowed: &[&str]) -> Result<Vec<String>> {
    if picked.iter().any(|p| !allowed.contains(&p.as_str())) {
        return Err(not_listed());
    }
    let kept = allowed.iter().filter(|a| picked.iter().any(|p| p == *a));
    Ok(kept.map(|a| a.to_string()).collect())
}

fn not_listed() -> Error {
    Error::invalid("One of those choices isn't available. Reload the page and try again.")
}

/// Free text such as game names, without empty ones and repeats.
fn titles(
    label: &str,
    one: &str,
    list: Vec<String>,
    max: usize,
    length: usize,
) -> Result<Vec<String>> {
    let mut kept: Vec<String> = vec![];
    for title in list.iter().take(50) {
        let title = text::line(one, title, length)?;
        if !title.is_empty()
            && !kept
                .iter()
                .any(|k| k.to_lowercase() == title.to_lowercase())
        {
            kept.push(title);
        }
    }
    if kept.len() > max {
        return Err(Error::invalid(format!("You can pick up to {max} {label}.")));
    }
    Ok(kept)
}

pub async fn show(
    State(app): State<App>,
    Member(me): Member,
    Path(id): Path<String>,
) -> Result<Json<Profile>> {
    find(&app, me, id.parse().map_err(|_| Error::NotFound)?)
        .await
        .map(Json)
}

async fn find(app: &App, me: Uuid, id: Uuid) -> Result<Profile> {
    sqlx::query_as(profiles!("where p.user_id = $2"))
        .bind(me)
        .bind(id)
        .fetch_optional(&app.db)
        .await?
        .ok_or(Error::NotFound)
}

/// Everything is optional, and people have to match all of it.
#[derive(Deserialize)]
pub struct Search {
    /// Every word has to be somewhere in their name, city, hobbies or shelf.
    #[serde(default)]
    q: String,
    /// Any of these.
    #[serde(default)]
    gender: Vec<String>,
    miles: Option<i32>,
    youngest: Option<i32>,
    oldest: Option<i32>,
    platform: Option<String>,
    goal: Option<String>,
    /// All of these.
    #[serde(default)]
    game: Vec<String>,
    /// How many people to skip.
    #[serde(default)]
    from: u32,
}

#[derive(FromRow)]
struct Match {
    #[sqlx(flatten)]
    profile: Profile,
    total: i64,
}

#[derive(Serialize)]
pub struct Found {
    /// How many people match, not only the ones sent now.
    total: i64,
    people: Vec<Profile>,
}

/// The nearest people first, then the newest members.
pub async fn search(
    State(app): State<App>,
    Member(me): Member,
    Query(search): Query<Search>,
) -> Result<Json<Found>> {
    // Far more than anyone looks through by hand, but slows down copying everyone's profile.
    app.limits
        .check(format!("search:{me}"), 120, Duration::from_secs(60))?;
    let q = search.q.replace('’', "'");
    let words: Vec<&str> = q.split_whitespace().take(10).collect();
    let games: Vec<&String> = search.game.iter().take(10).collect();

    // A profile without a city or a goal isn't finished, so it isn't shown yet.
    let found: Vec<Match> = sqlx::query_as(profiles!(
        "where p.user_id <> $1 and p.city <> '' and p.looking_for <> '{}'
           and ($2::text[] = '{}' or p.gender = any($2))
           and ($3::int is null or d.miles <= $3)
           and a.age between coalesce($4, 18) and coalesce($5, 200)
           and ($6::text is null or $6 = any(p.platforms))
           and ($7::text is null or $7 = any(p.looking_for))
           and not exists (
               select from unnest($8::text[]) game where not exists (
                   select from shelf_items
                   where user_id = p.user_id and kind = 'games' and lower(title) = lower(game)))
           and ($9::text[] = '{}' or not exists (
               select from unnest($9) word where strpos(
                   (select unaccent(lower(concat_ws(' ', p.name, p.city, array_to_string(p.hobbies, ' '), string_agg(title, ' '))))
                    from shelf_items where user_id = p.user_id),
                   unaccent(lower(word))) = 0))
         order by d.miles nulls last, u.created_at desc, p.user_id
         limit 24 offset $10"
    ))
    .bind(me)
    .bind(search.gender)
    .bind(search.miles)
    .bind(search.youngest)
    .bind(search.oldest)
    .bind(search.platform)
    .bind(search.goal)
    .bind(games)
    .bind(words)
    .bind(i64::from(search.from))
    .fetch_all(&app.db)
    .await?;
    Ok(Json(Found {
        total: found.first().map_or(0, |f| f.total),
        people: found.into_iter().map(|f| f.profile).collect(),
    }))
}
