use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    Json,
    extract::{FromRequest, FromRequestParts, Request, State},
    http::{StatusCode, request::Parts},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use chrono::{Months, NaiveDate, TimeDelta, Utc};
use serde::{Deserialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    App, demo,
    email::{Kind, Mail},
    error::{Error, Result},
    limit::ClientIp,
    text,
};

const COOKIE: &str = "session";
const SESSION_DAYS: i64 = 60;
const QUARTER_HOUR: Duration = Duration::from_secs(15 * 60);
const HOUR: Duration = Duration::from_secs(60 * 60);

/// JSON input whose errors look like all our other errors. It insists on a JSON content type, which other
/// websites can't send here from a visitor's browser.
pub struct Input<T>(pub T);

impl<T: DeserializeOwned> FromRequest<App> for Input<T> {
    type Rejection = Error;
    async fn from_request(req: Request, app: &App) -> Result<Self> {
        match Json::<T>::from_request(req, app).await {
            Ok(Json(v)) => Ok(Input(v)),
            Err(_) => Err(Error::invalid(
                "Something in that form is missing or not valid.",
            )),
        }
    }
}

/// The signed-in member. A handler that takes this can't be reached without logging in.
pub struct Member(pub Uuid);

/// Logins looked up recently, so most requests don't ask the database who they're from. There is one server, so
/// forgetting here is enough: everything that ends sessions calls `App::sessions_ended`, after its change is saved.
#[derive(Default)]
pub struct Logins {
    /// By the token's hash: the member, and when the database last said so.
    known: Mutex<HashMap<Vec<u8>, (Uuid, Instant)>>,
    /// Counts forgettings. A lookup that started before one doesn't remember what it found, since the session may
    /// have ended in between.
    forgotten: AtomicU64,
}

/// A login is asked about again after this. An expired session can last this much longer; ending one is immediate.
const REMEMBER: Duration = Duration::from_secs(5 * 60);

impl Logins {
    fn get(&self, hash: &[u8]) -> Option<Uuid> {
        let known = self.known.lock().unwrap();
        known
            .get(hash)
            .filter(|(_, at)| at.elapsed() < REMEMBER)
            .map(|(member, _)| *member)
    }

    fn remember(&self, hash: Vec<u8>, member: Uuid, since: u64) {
        let mut known = self.known.lock().unwrap();
        if self.forgotten.load(Ordering::SeqCst) != since {
            return;
        }
        if known.len() > 100_000 {
            known.retain(|_, (_, at)| at.elapsed() < REMEMBER);
        }
        known.insert(hash, (member, Instant::now()));
    }

    /// Use `App::sessions_ended`, which also closes their live connections.
    pub fn forget(&self, member: Uuid) {
        let mut known = self.known.lock().unwrap();
        self.forgotten.fetch_add(1, Ordering::SeqCst);
        known.retain(|_, (m, _)| *m != member);
    }
}

impl FromRequestParts<App> for Member {
    type Rejection = Error;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        member(app, &CookieJar::from_headers(&parts.headers))
            .await
            .map(Member)
    }
}

/// Who is logged in with these cookies.
pub async fn member(app: &App, jar: &CookieJar) -> Result<Uuid> {
    let token = session_token(jar).ok_or(Error::LoggedOut)?;
    let hash = hash_token(token);
    if let Some(member) = app.logins.get(&hash) {
        return Ok(member);
    }
    let since = app.logins.forgotten.load(Ordering::SeqCst);
    let member: Uuid = sqlx::query_scalar(
            "select s.user_id from sessions s join users u on u.id = s.user_id and u.suspended_at is null
             where s.token_hash = $1 and s.expires_at > now()",
        )
        .bind(&hash)
        .fetch_optional(&app.db)
        .await?
        .ok_or(Error::LoggedOut)?;
    app.logins.remember(hash, member, since);
    Ok(member)
}

#[derive(Deserialize)]
pub struct Signup {
    name: String,
    email: String,
    password: String,
    birthdate: NaiveDate,
}

/// Answers the same whether or not the address has an account. Only its owner finds out, by email.
pub async fn signup(
    State(app): State<App>,
    ip: ClientIp,
    Input(form): Input<Signup>,
) -> Result<StatusCode> {
    let name = text::line("first name", &form.name, 40)?;
    if name.is_empty() {
        return Err(Error::invalid("Add your first name."));
    }
    let email = clean_email(&form.email)?;
    check_new_password(&form.password)?;
    if !is_adult(form.birthdate) {
        return Err(Error::invalid("You need to be 18 or older to join."));
    }
    app.limits.check(format!("signup {ip}"), 20, HOUR)?;
    app.limits.check(format!("mail {email}"), 5, HOUR)?;

    let hash = hash_password(&app, form.password).await?;
    let mut tx = app.db.begin().await?;
    // An address nobody confirmed can be signed up again. The new details win, and the old link stops working,
    // so signing up with someone else's address doesn't reserve it.
    let id: Option<Uuid> = sqlx::query_scalar(
        "insert into users (email, password_hash) values ($1, $2)
         on conflict (email) do update set password_hash = excluded.password_hash
         where users.email_verified_at is null
         returning id",
    )
    .bind(&email)
    .bind(hash)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(id) = id else {
        app.mailer.send(Mail {
            to: email,
            subject: "You already have a Charmed account".into(),
            body: format!(
                "Someone tried to create a Charmed account with this address, but you already have one.\n\n\
                 Log in here: {}/login\n\nIf this wasn't you, you can ignore this email.",
                app.config.public_url
            ),
        }, Kind::Account)
        .await?;
        return Ok(StatusCode::ACCEPTED);
    };
    sqlx::query(
        "insert into profiles (user_id, name, birthdate) values ($1, $2, $3)
         on conflict (user_id) do update set name = excluded.name, birthdate = excluded.birthdate",
    )
    .bind(id)
    .bind(name)
    .bind(form.birthdate)
    .execute(&mut *tx)
    .await?;
    let token = new_email_token(&mut tx, id).await?;
    tx.commit().await?;
    send_link(&app, email, &token).await?;
    Ok(StatusCode::ACCEPTED)
}

#[derive(Deserialize)]
pub struct Resend {
    email: String,
}

pub async fn resend(
    State(app): State<App>,
    ip: ClientIp,
    Input(form): Input<Resend>,
) -> Result<StatusCode> {
    let email = clean_email(&form.email)?;
    app.limits.check(format!("signup {ip}"), 20, HOUR)?;
    app.limits.check(format!("mail {email}"), 5, HOUR)?;
    let id =
        sqlx::query_scalar("select id from users where email = $1 and email_verified_at is null")
            .bind(&email)
            .fetch_optional(&app.db)
            .await?;
    if let Some(id) = id {
        renew_link(&app, id, email).await?;
    }
    Ok(StatusCode::ACCEPTED)
}

#[derive(Deserialize)]
pub struct Verify {
    token: String,
}

/// Confirms the address and logs the person in.
pub async fn verify(
    State(app): State<App>,
    jar: CookieJar,
    Input(form): Input<Verify>,
) -> Result<(CookieJar, StatusCode)> {
    let mut tx = app.db.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "delete from email_tokens where token_hash = $1 and expires_at > now() returning user_id",
    )
    .bind(hash_token(&form.token))
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::BadLink)?;
    sqlx::query(
        "update users set email_verified_at = coalesce(email_verified_at, now()) where id = $1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((start_session(&app, jar, id).await?, StatusCode::NO_CONTENT))
}

#[derive(Deserialize)]
pub struct Login {
    email: String,
    password: String,
}

pub async fn login(
    State(app): State<App>,
    ip: ClientIp,
    jar: CookieJar,
    Input(form): Input<Login>,
) -> Result<(CookieJar, StatusCode)> {
    let email = clean_email(&form.email)?;
    app.limits.check(format!("login {ip}"), 50, QUARTER_HOUR)?;
    if app.config.demo {
        return demo::enter(&app, jar, form.password).await;
    }
    app.limits
        .check(format!("login {email}"), 10, QUARTER_HOUR)?;

    let user: Option<(Uuid, String, bool, bool)> = sqlx::query_as(
        "select id, password_hash, email_verified_at is not null, suspended_at is not null from users where email = $1",
    )
    .bind(&email)
    .fetch_optional(&app.db)
    .await?;
    let Some((id, hash, verified, suspended)) = user else {
        // Do the same work as for a real account, so the response time doesn't reveal which addresses exist.
        hash_password(&app, form.password).await?;
        return Err(Error::BadLogin);
    };
    if !password_matches(&app, form.password, hash).await? {
        return Err(Error::BadLogin);
    }
    // Only after the right password, so this doesn't reveal anything about an address.
    if suspended {
        return Err(Error::Suspended);
    }
    if !verified {
        app.limits.check(format!("mail {email}"), 5, HOUR)?;
        renew_link(&app, id, email).await?;
        return Err(Error::Unverified);
    }
    Ok((start_session(&app, jar, id).await?, StatusCode::NO_CONTENT))
}

pub async fn logout(State(app): State<App>, jar: CookieJar) -> Result<(CookieJar, StatusCode)> {
    if let Some(cookie) = jar.get(COOKIE) {
        let ended: Option<Uuid> =
            sqlx::query_scalar("delete from sessions where token_hash = $1 returning user_id")
                .bind(hash_token(cookie.value()))
                .fetch_optional(&app.db)
                .await?;
        if let Some(member) = ended {
            app.sessions_ended(member);
        }
    }
    Ok((end_session_cookie(jar), StatusCode::NO_CONTENT))
}

pub fn session_token(jar: &CookieJar) -> Option<&str> {
    jar.get(COOKIE).map(|c| c.value())
}

pub fn end_session_cookie(jar: CookieJar) -> CookieJar {
    jar.remove(Cookie::build(COOKIE).path("/"))
}

pub async fn start_session(app: &App, jar: CookieJar, user: Uuid) -> Result<CookieJar> {
    let token = new_token()?;
    sqlx::query("insert into sessions (token_hash, user_id, expires_at) values ($1, $2, $3)")
        .bind(hash_token(&token))
        .bind(user)
        .bind(Utc::now() + TimeDelta::days(SESSION_DAYS))
        .execute(&app.db)
        .await?;
    let cookie = Cookie::build((COOKIE, token))
        .path("/")
        .http_only(true)
        .secure(app.config.secure())
        .same_site(SameSite::Lax)
        .max_age(time::Duration::days(SESSION_DAYS));
    Ok(jar.add(cookie))
}

async fn renew_link(app: &App, user: Uuid, email: String) -> Result<()> {
    let mut tx = app.db.begin().await?;
    let token = new_email_token(&mut tx, user).await?;
    tx.commit().await?;
    send_link(app, email, &token).await?;
    Ok(())
}

/// Replaces any earlier link, so only the newest email works.
async fn new_email_token(tx: &mut sqlx::PgTransaction<'_>, user: Uuid) -> Result<String> {
    let token = new_token()?;
    sqlx::query("delete from email_tokens where user_id = $1")
        .bind(user)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "insert into email_tokens (token_hash, user_id, expires_at) values ($1, $2, now() + interval '1 day')",
    )
    .bind(hash_token(&token))
    .bind(user)
    .execute(&mut **tx)
    .await?;
    Ok(token)
}

async fn send_link(app: &App, to: String, token: &str) -> Result<()> {
    // After the #, the token stays in the browser and out of server logs.
    let link = format!("{}/verify#{token}", app.config.public_url);
    app.mailer.send(Mail {
        to,
        subject: "Confirm your email for Charmed".into(),
        body: format!(
            "Welcome to Charmed! Open this link to confirm your email and set up your profile:\n\n{link}\n\n\
             It works for 24 hours. If you didn't sign up, ignore this email and don't open the link."
        ),
    }, Kind::Account)
    .await?;
    Ok(())
}

pub fn clean_email(email: &str) -> Result<String> {
    let email = email.trim().to_lowercase();
    let good = email.len() <= 254
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
        && email.split_once('@').is_some_and(|(user, host)| {
            !user.is_empty()
                && !host.contains('@')
                && host.contains('.')
                && host.split('.').all(|part| !part.is_empty())
        });
    if good {
        Ok(email)
    } else {
        Err(Error::invalid(
            "Enter a full email address, like name@example.com.",
        ))
    }
}

pub fn check_new_password(password: &str) -> Result<()> {
    match password.chars().count() {
        0..8 => Err(Error::invalid(
            "Use at least 8 characters for your password.",
        )),
        8..=200 => Ok(()),
        _ => Err(Error::invalid(
            "Use at most 200 characters for your password.",
        )),
    }
}

/// Uses the date in Hawaii, the last US state to start a new day.
fn is_adult(birthdate: NaiveDate) -> bool {
    let today = (Utc::now() - TimeDelta::hours(10)).date_naive();
    birthdate >= NaiveDate::from_ymd_opt(1900, 1, 1).unwrap()
        && birthdate
            .checked_add_months(Months::new(18 * 12))
            .is_some_and(|eighteen| eighteen <= today)
}

pub async fn hash_password(app: &App, password: String) -> Result<String> {
    let _turn = app.hashing.acquire().await?;
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|h| h.to_string())
            .map_err(|e| Error::Internal(anyhow::anyhow!("hashing a password: {e}")))
    })
    .await?
}

pub async fn password_matches(app: &App, password: String, hash: String) -> Result<bool> {
    let _turn = app.hashing.acquire().await?;
    Ok(tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash).is_ok_and(|h| {
            Argon2::default()
                .verify_password(password.as_bytes(), &h)
                .is_ok()
        })
    })
    .await?)
}

/// 256 random bits as text.
pub fn new_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| Error::Internal(anyhow::anyhow!("randomness: {e}")))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

#[cfg(test)]
mod login_tests {
    use super::*;

    #[test]
    fn forgetting_wins_over_a_lookup_that_started_before() {
        let logins = Logins::default();
        let (sam, ana) = (Uuid::new_v4(), Uuid::new_v4());
        logins.remember(vec![1], sam, 0);
        logins.remember(vec![2], ana, 0);
        assert_eq!(logins.get(&[1]), Some(sam));

        let since = logins.forgotten.load(Ordering::SeqCst);
        logins.forget(sam);
        assert_eq!(logins.get(&[1]), None, "forgotten");
        assert_eq!(logins.get(&[2]), Some(ana), "others stay");
        // This lookup read the database before Sam's sessions ended.
        logins.remember(vec![1], sam, since);
        assert_eq!(logins.get(&[1]), None, "not brought back");
    }
}
