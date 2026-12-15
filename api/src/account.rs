//! Forgot password, change password and delete account.

use std::time::Duration;

use axum::{extract::State, http::StatusCode};
use axum_extra::extract::cookie::CookieJar;
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    App, Kind,
    auth::{
        Input, Member, check_new_password, clean_email, end_session_cookie, hash_password,
        hash_token, new_token, password_matches, session_token, start_session,
    },
    email::Mail,
    error::{Error, Result},
    limit::ClientIp,
    live::Event,
};

const HOUR: Duration = Duration::from_secs(60 * 60);
const QUARTER_HOUR: Duration = Duration::from_secs(15 * 60);

#[derive(Deserialize)]
pub struct Forgot {
    email: String,
}

/// Answers the same whether or not the address has an account. Only its owner finds out, by email.
pub async fn forgot(
    State(app): State<App>,
    ip: ClientIp,
    Input(form): Input<Forgot>,
) -> Result<StatusCode> {
    let email = clean_email(&form.email)?;
    app.limits.check(format!("signup {ip}"), 20, HOUR)?;
    app.limits.check(format!("mail {email}"), 5, HOUR)?;
    let id: Option<Uuid> =
        sqlx::query_scalar("select id from users where email = $1 and suspended_at is null")
            .bind(&email)
            .fetch_optional(&app.db)
            .await?;
    let Some(id) = id else {
        return Ok(StatusCode::ACCEPTED);
    };
    let token = new_token()?;
    let mut tx = app.db.begin().await?;
    // Only the newest link works.
    sqlx::query("delete from reset_tokens where user_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("insert into reset_tokens (token_hash, user_id, expires_at) values ($1, $2, now() + interval '1 hour')")
        .bind(hash_token(&token))
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    app.mailer.send(Mail {
        to: email,
        subject: "Reset your Charmed password".into(),
        body: format!(
            "Open this link to choose a new password:\n\n{}/reset#{token}\n\n\
             It works once, for one hour. If you didn't ask for this, ignore this email: your password stays the same.",
            app.config.public_url
        ),
    }, Kind::Account)
    .await?;
    Ok(StatusCode::ACCEPTED)
}

#[derive(Deserialize)]
pub struct Reset {
    token: String,
    password: String,
}

/// Sets the new password, logs out everywhere else and logs in here. The email proves the address too.
pub async fn reset(
    State(app): State<App>,
    jar: CookieJar,
    Input(form): Input<Reset>,
) -> Result<(CookieJar, StatusCode)> {
    check_new_password(&form.password)?;
    let hash = hash_password(&app, form.password).await?;
    let mut tx = app.db.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "delete from reset_tokens where token_hash = $1 and expires_at > now() returning user_id",
    )
    .bind(hash_token(&form.token))
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::BadLink)?;
    let suspended: bool = sqlx::query_scalar(
        "update users set password_hash = $2, email_verified_at = coalesce(email_verified_at, now())
         where id = $1 returning suspended_at is not null",
    )
    .bind(id)
    .bind(hash)
    .fetch_one(&mut *tx)
    .await?;
    if suspended {
        return Err(Error::Suspended);
    }
    for sql in [
        "delete from sessions where user_id = $1",
        "delete from email_tokens where user_id = $1",
    ] {
        sqlx::query(sql).bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    app.sessions_ended(id);
    Ok((start_session(&app, jar, id).await?, StatusCode::NO_CONTENT))
}

async fn check_password(app: &App, me: Uuid, password: String) -> Result<()> {
    app.limits
        .check(format!("password {me}"), 10, QUARTER_HOUR)?;
    let hash: String = sqlx::query_scalar("select password_hash from users where id = $1")
        .bind(me)
        .fetch_one(&app.db)
        .await?;
    if password_matches(app, password, hash).await? {
        Ok(())
    } else {
        Err(Error::invalid("That isn't your current password."))
    }
}

#[derive(Deserialize)]
pub struct NewPassword {
    current: String,
    new: String,
}

/// Keeps you logged in here and logs you out everywhere else.
pub async fn change_password(
    State(app): State<App>,
    Member(me): Member,
    jar: CookieJar,
    Input(form): Input<NewPassword>,
) -> Result<StatusCode> {
    check_new_password(&form.new)?;
    check_password(&app, me, form.current).await?;
    let hash = hash_password(&app, form.new).await?;
    let mut tx = app.db.begin().await?;
    sqlx::query("update users set password_hash = $2 where id = $1")
        .bind(me)
        .bind(hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query("delete from sessions where user_id = $1 and token_hash <> $2")
        .bind(me)
        .bind(session_token(&jar).map(hash_token).unwrap_or_default())
        .execute(&mut *tx)
        .await?;
    sqlx::query("delete from reset_tokens where user_id = $1")
        .bind(me)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    // Their other sessions ended. This one is looked up again, and still works.
    app.sessions_ended(me);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Goodbye {
    password: String,
}

/// Deletes the account and everything in it: profile, photos, messages on both sides, blocks and their reports.
/// Reports they made stay, without their name, so the reviews still make sense.
pub async fn delete(
    State(app): State<App>,
    Member(me): Member,
    jar: CookieJar,
    Input(form): Input<Goodbye>,
) -> Result<(CookieJar, StatusCode)> {
    check_password(&app, me, form.password).await?;
    let others: Vec<Uuid> = sqlx::query_scalar(
        "select case when a = $1 then b else a end from conversations where $1 in (a, b)",
    )
    .bind(me)
    .fetch_all(&app.db)
    .await?;
    sqlx::query("delete from users where id = $1")
        .bind(me)
        .execute(&app.db)
        .await?;
    app.sessions_ended(me);
    tracing::info!("an account was deleted");
    // Their photo files go now, not at the next cleanup.
    crate::photos::empty_trash(&app).await?;
    for other in others {
        app.live.tell::<()>(other, &Event::Changed);
    }
    Ok((end_session_cookie(jar), StatusCode::NO_CONTENT))
}

#[derive(Deserialize)]
pub struct Appearance {
    appearance: String,
}

/// Saved on the account, so it follows you to every device.
pub async fn appearance(
    State(app): State<App>,
    Member(me): Member,
    Input(form): Input<Appearance>,
) -> Result<StatusCode> {
    if !["charmed", "dark", "device"].contains(&form.appearance.as_str()) {
        return Err(Error::invalid("Pick one of the choices."));
    }
    sqlx::query("update users set appearance = $2 where id = $1")
        .bind(me)
        .bind(form.appearance)
        .execute(&app.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct MessageEmails {
    on: bool,
}

/// "Email me when someone writes and I'm away."
pub async fn message_emails(
    State(app): State<App>,
    Member(me): Member,
    Input(form): Input<MessageEmails>,
) -> Result<StatusCode> {
    sqlx::query("update users set message_emails = $2 where id = $1")
        .bind(me)
        .bind(form.on)
        .execute(&app.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
