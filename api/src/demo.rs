//! The demo (demo.charmed.lol): the same site with DEMO=true and its own database of made-up people, filled by
//! `dev/seed.py --demo`. Every login gets a fresh copy of the demo member with their conversations, so visitors can try
//! anything without seeing each other. Copies are deleted after a day.

use axum::{extract::Request, http::StatusCode, middleware::Next, response::Response};
use axum_extra::extract::cookie::CookieJar;
use sqlx::PgTransaction;
use uuid::Uuid;

use crate::{
    App,
    auth::{hash_password, start_session},
    error::{Error, Result},
    photos,
};

/// The member every visitor gets a copy of. Search only shows people at sample.invalid, so never this one or a copy.
const MEMBER: &str = "demo@charmed.lol";

/// Everything that would send an email or store a visitor's picture where anyone can open it.
pub async fn refuse(req: Request, next: Next) -> Result<Response> {
    let path = req.uri().path();
    let adds_photo = path == "/me/photos" && req.method() == "POST";
    if adds_photo || ["/auth/signup", "/auth/resend", "/auth/forgot"].contains(&path) {
        return Err(Error::invalid(
            "That's turned off in the demo. The real site is at charmed.lol.",
        ));
    }
    Ok(next.run(req).await)
}

/// Logs a visitor in as their own copy. Whatever password they sent becomes the copy's, so changing it works too.
pub async fn enter(app: &App, jar: CookieJar, password: String) -> Result<(CookieJar, StatusCode)> {
    let hash = hash_password(app, password).await?;
    let mut tx = app.db.begin().await?;
    let (template, seeded): (Uuid, chrono::DateTime<chrono::Utc>) =
        sqlx::query_as("select id, created_at from users where email = $1")
            .bind(MEMBER)
            .fetch_one(&mut *tx)
            .await?;
    let me: Uuid = sqlx::query_scalar(
        "insert into users (email, password_hash, email_verified_at, message_emails)
         values ('demo-' || left(gen_random_uuid()::text, 13) || '@demo.invalid', $1, now(), false) returning id",
    )
    .bind(hash)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "insert into profiles (user_id, name, birthdate, gender, interested_in, looking_for, city, lat, lon, bio,
                               platforms, hobbies, pets, kids, drinking, theme, shelf, words, games)
         select $2, name, birthdate, gender, interested_in, looking_for, city, lat, lon, bio,
                platforms, hobbies, pets, kids, drinking, theme, shelf, words, games
         from profiles where user_id = $1",
    )
    .bind(template)
    .bind(me)
    .execute(&mut *tx)
    .await?;
    let pictures: Vec<(Uuid, i16)> =
        sqlx::query_as("select id, position from photos where user_id = $1")
            .bind(template)
            .fetch_all(&mut *tx)
            .await?;
    for (picture, position) in pictures {
        let copy = Uuid::new_v4();
        photos::link(app, picture, copy).await?;
        sqlx::query("insert into photos (id, user_id, position) values ($1, $2, $3)")
            .bind(copy)
            .bind(me)
            .bind(position)
            .execute(&mut *tx)
            .await?;
    }
    let conversations: Vec<Uuid> =
        sqlx::query_scalar("select id from conversations where $1 in (a, b)")
            .bind(template)
            .fetch_all(&mut *tx)
            .await?;
    for conversation in conversations {
        copy_conversation(&mut tx, conversation, template, me, seeded).await?;
    }
    tx.commit().await?;
    Ok((start_session(app, jar, me).await?, StatusCode::NO_CONTENT))
}

/// Times move along, so what was said an hour before the demo was filled was said an hour ago.
async fn copy_conversation(
    tx: &mut PgTransaction<'_>,
    original: Uuid,
    template: Uuid,
    me: Uuid,
    seeded: chrono::DateTime<chrono::Utc>,
) -> Result<()> {
    let (copy, person): (Uuid, Uuid) = sqlx::query_as(
        "insert into conversations (a, b, started_by, created_at, last_at, replied_at)
         select least($3, o.id), greatest($3, o.id), case when started_by = $2 then $3 else o.id end,
                created_at + (now() - $4), last_at + (now() - $4), replied_at + (now() - $4)
         from conversations, lateral (select case when a = $2 then b else a end as id) o
         where conversations.id = $1
         returning id, case when a = $3 then b else a end",
    )
    .bind(original)
    .bind(template)
    .bind(me)
    .bind(seeded)
    .fetch_one(&mut **tx)
    .await?;
    sqlx::query(
        "insert into messages (conversation, sender, body, photo, created_at)
         select $2, case when sender = $3 then $4 else sender end, body, photo, created_at + (now() - $5)
         from messages where conversation = $1 order by id",
    )
    .bind(original)
    .bind(copy)
    .bind(template)
    .bind(me)
    .bind(seeded)
    .execute(&mut **tx)
    .await?;
    // What they wrote after my last message is still unread.
    sqlx::query(
        "update conversations c set last_id = m.id, last_sender = m.sender, last_preview = left(m.body, 200),
             a_read = case when a = $2 then mine.id else m.id end,
             b_read = case when b = $2 then mine.id else m.id end
         from (select * from messages where conversation = $1 order by id desc limit 1) m,
              (select coalesce(max(id), 0) as id from messages where conversation = $1 and sender <> $3) mine
         where c.id = $1",
    )
    .bind(copy)
    .bind(me)
    .bind(person)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Deletes yesterday's copies, with everything they did.
pub async fn clean_up(app: &App) -> anyhow::Result<()> {
    let gone: Vec<Uuid> = sqlx::query_scalar(
        "delete from users where email like '%@demo.invalid' and created_at < now() - interval '1 day' returning id",
    )
    .fetch_all(&app.db)
    .await?;
    for member in gone {
        app.sessions_ended(member);
    }
    sqlx::query("delete from reports where reporter is null")
        .execute(&app.db)
        .await?;
    Ok(())
}
