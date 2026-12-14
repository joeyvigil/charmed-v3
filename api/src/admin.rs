//! Reviewing reports. Only admins get here; for anyone else these pages don't exist.

use axum::{
    Json,
    extract::{FromRequestParts, Path, State},
    http::{StatusCode, request::Parts},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    App,
    auth::{Input, Member},
    error::{Error, Result},
    live::Event,
};

pub struct Admin(pub Uuid);

impl FromRequestParts<App> for Admin {
    type Rejection = Error;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        let Member(id) = Member::from_request_parts(parts, app).await?;
        let admin: bool = sqlx::query_scalar("select is_admin from users where id = $1")
            .bind(id)
            .fetch_one(&app.db)
            .await?;
        if admin {
            Ok(Admin(id))
        } else {
            Err(Error::NotFound)
        }
    }
}

#[derive(Serialize, FromRow)]
pub struct Person {
    id: Uuid,
    name: String,
    age: i32,
    city: String,
    bio: String,
    photos: Vec<Uuid>,
}

#[derive(Serialize, FromRow)]
pub struct Report {
    reason: String,
    note: String,
    at: DateTime<Utc>,
    /// Null if they've since deleted their account.
    reporter: Option<Uuid>,
    reporter_name: Option<String>,
}

/// What the reported person wrote to the people who reported them. They shared it by reporting; nothing else is shown.
#[derive(Serialize, FromRow)]
pub struct Sent {
    to: String,
    body: String,
    at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct Case {
    person: Person,
    reports: Vec<Report>,
    messages: Vec<Sent>,
}

/// Everyone with open reports, the longest waiting first.
pub async fn reports(State(app): State<App>, _: Admin) -> Result<Json<Vec<Case>>> {
    let people: Vec<Person> = sqlx::query_as(
        "select p.user_id as id, p.name, date_part('year', age(p.birthdate))::int as age, p.city, p.bio,
                array(select id from photos where user_id = p.user_id order by position, id) as photos
         from profiles p
         join (select reported, min(created_at) as first from reports where closed_at is null group by reported) r
           on r.reported = p.user_id
         order by r.first limit 50",
    )
    .fetch_all(&app.db)
    .await?;
    let mut cases = vec![];
    for person in people {
        let reports = sqlx::query_as(
            "select r.reason, r.note, r.created_at as at, r.reporter, p.name as reporter_name
             from reports r left join profiles p on p.user_id = r.reporter
             where r.reported = $1 and r.closed_at is null order by r.id",
        )
        .bind(person.id)
        .fetch_all(&app.db)
        .await?;
        let mut messages: Vec<Sent> = sqlx::query_as(
            "select p.name as to, m.body, m.created_at as at
             from messages m
             join conversations c on c.id = m.conversation
             join profiles p on p.user_id = case when c.a = $1 then c.b else c.a end
             where m.sender = $1
               and p.user_id in (select reporter from reports where reported = $1 and closed_at is null)
             order by m.id desc limit 30",
        )
        .bind(person.id)
        .fetch_all(&app.db)
        .await?;
        // The newest 30, read oldest first like a conversation.
        messages.reverse();
        cases.push(Case {
            person,
            reports,
            messages,
        });
    }
    Ok(Json(cases))
}

#[derive(Deserialize)]
pub struct Decision {
    /// Such as "No problem found" or the reason for a suspension. Kept with the reports.
    note: String,
}

fn note(decision: &Decision) -> Result<String> {
    let note = decision.note.trim();
    if note.is_empty() || note.chars().count() > 200 {
        return Err(Error::invalid("Write a short note, up to 200 characters."));
    }
    Ok(note.to_owned())
}

async fn close(
    db: impl sqlx::PgExecutor<'_>,
    admin: Uuid,
    person: Uuid,
    outcome: &str,
) -> Result<u64> {
    Ok(sqlx::query(
        "update reports set closed_at = now(), closed_by = $2, outcome = $3 where reported = $1 and closed_at is null",
    )
    .bind(person)
    .bind(admin)
    .bind(outcome)
    .execute(db)
    .await?
    .rows_affected())
}

/// Closes someone's open reports without suspending them.
pub async fn resolve(
    State(app): State<App>,
    Admin(me): Admin,
    Path(person): Path<Uuid>,
    Input(decision): Input<Decision>,
) -> Result<StatusCode> {
    if close(&app.db, me, person, &note(&decision)?).await? == 0 {
        return Err(Error::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Logs them out, stops them logging in and hides them everywhere. Their account and messages stay, so it can be undone.
pub async fn suspend(
    State(app): State<App>,
    Admin(me): Admin,
    Path(person): Path<Uuid>,
    Input(decision): Input<Decision>,
) -> Result<StatusCode> {
    let reason = note(&decision)?;
    if person == me {
        return Err(Error::invalid("You can't suspend yourself."));
    }
    let mut tx = app.db.begin().await?;
    let done = sqlx::query(
        "update users set suspended_at = now(), suspended_reason = $2 where id = $1 and not is_admin and suspended_at is null",
    )
    .bind(person)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    sqlx::query("delete from sessions where user_id = $1")
        .bind(person)
        .execute(&mut *tx)
        .await?;
    close(&mut *tx, me, person, &format!("Suspended: {reason}")).await?;
    tx.commit().await?;
    app.logins.forget(person);
    tracing::info!("an admin suspended an account");
    // Their open pages notice they've been logged out.
    app.live.tell::<()>(person, &Event::Changed);
    Ok(StatusCode::NO_CONTENT)
}

pub async fn unsuspend(
    State(app): State<App>,
    _: Admin,
    Path(person): Path<Uuid>,
) -> Result<StatusCode> {
    let done = sqlx::query(
        "update users set suspended_at = null, suspended_reason = '' where id = $1 and suspended_at is not null",
    )
    .bind(person)
    .execute(&app.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, FromRow)]
pub struct Suspended {
    id: Uuid,
    name: String,
    age: i32,
    city: String,
    reason: String,
    at: DateTime<Utc>,
}

pub async fn suspended(State(app): State<App>, _: Admin) -> Result<Json<Vec<Suspended>>> {
    Ok(Json(
        sqlx::query_as(
            "select u.id, p.name, date_part('year', age(p.birthdate))::int as age, p.city,
                    u.suspended_reason as reason, u.suspended_at as at
             from users u join profiles p on p.user_id = u.id
             where u.suspended_at is not null order by u.suspended_at desc limit 200",
        )
        .fetch_all(&app.db)
        .await?,
    ))
}

/// Deletes one photo from anyone's profile, such as an offensive one.
pub async fn remove_photo(
    State(app): State<App>,
    _: Admin,
    Path(photo): Path<Uuid>,
) -> Result<StatusCode> {
    let done = sqlx::query("delete from photos where id = $1")
        .bind(photo)
        .execute(&app.db)
        .await?;
    if done.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    // Its files go with the next cleanup.
    crate::photos::empty_trash(&app).await?;
    Ok(StatusCode::NO_CONTENT)
}
