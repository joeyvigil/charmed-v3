use axum::{
    Json,
    extract::{Path, State},
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, types::Json as Jsonb};
use uuid::Uuid;

use crate::{
    App,
    auth::Member,
    error::{Error, Result},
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
    bio: String,
    looking_for: Vec<String>,
    platforms: Vec<String>,
    hobbies: Vec<String>,
    pets: Option<String>,
    kids: Option<String>,
    drinking: Option<String>,
    theme: String,
    shelf: Jsonb<Shelf>,
}

/// Every profile query starts here, so people who haven't confirmed their email never show up.
macro_rules! profiles {
    ($rest:literal) => {
        concat!(
            "select p.user_id as id, p.name, date_part('year', age(p.birthdate))::int as age, p.gender, p.city, p.bio,
                    p.looking_for, p.platforms, p.hobbies, p.pets, p.kids, p.drinking, p.theme,
                    (select coalesce(jsonb_object_agg(kind, titles), '{}') from (
                        select kind, jsonb_agg(title order by position) as titles
                        from shelf_items where user_id = p.user_id group by kind) s) as shelf
             from profiles p join users u on u.id = p.user_id and u.email_verified_at is not null ",
            $rest
        )
    };
}

pub async fn me(State(app): State<App>, Member(id): Member) -> Result<Json<Profile>> {
    find(&app, id).await
}

pub async fn show(
    State(app): State<App>,
    _: Member,
    Path(id): Path<String>,
) -> Result<Json<Profile>> {
    find(&app, id.parse().map_err(|_| Error::NotFound)?).await
}

async fn find(app: &App, id: Uuid) -> Result<Json<Profile>> {
    sqlx::query_as(profiles!("where p.user_id = $1"))
        .bind(id)
        .fetch_optional(&app.db)
        .await?
        .map(Json)
        .ok_or(Error::NotFound)
}

/// Newest members first. Stands in for search, which comes next.
pub async fn list(State(app): State<App>, Member(me): Member) -> Result<Json<Vec<Profile>>> {
    // A profile without a city or a goal isn't finished, so it isn't shown yet.
    let people = sqlx::query_as(profiles!(
        "where p.user_id <> $1 and p.city <> '' and p.looking_for <> '{}'
         order by u.created_at desc, u.id limit 24"
    ))
    .bind(me)
    .fetch_all(&app.db)
    .await?;
    Ok(Json(people))
}
