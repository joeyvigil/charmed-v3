mod account;
mod admin;
mod alerts;
mod auth;
mod config;
mod demo;
mod email;
mod error;
mod limit;
mod live;
mod messages;
mod people;
mod photos;
mod places;
mod text;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderName, HeaderValue, header},
    routing::{get, post, put},
};
use sqlx::PgPool;
use tower_http::{
    compression::CompressionLayer,
    services::{ServeDir, ServeFile},
    set_header::SetResponseHeaderLayer,
    trace::TraceLayer,
};

pub use config::Config;
pub use email::{Kind, Mail, Mailer};

#[derive(Clone)]
pub struct App(Arc<Inner>);

pub struct Inner {
    db: PgPool,
    config: Config,
    pub mailer: Mailer,
    limits: limit::Limits,
    live: live::Hub,
    logins: auth::Logins,
    /// Hashing a password takes about 19 MB. Two at a time keeps a burst of logins from filling a small server.
    hashing: tokio::sync::Semaphore,
    /// A large photo can take over 100 MB while it is being resized, so they go one at a time.
    resizing: tokio::sync::Semaphore,
}

impl std::ops::Deref for App {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl App {
    /// Removes what is no longer needed. Safe to call at any time.
    pub async fn clean_up(&self) -> anyhow::Result<()> {
        self.limits.forget_expired();
        for sql in [
            "delete from sessions where expires_at < now()",
            "delete from email_tokens where expires_at < now()",
            "delete from reset_tokens where expires_at < now()",
        ] {
            sqlx::query(sql).execute(&self.db).await?;
        }
        if self.config.demo {
            demo::clean_up(self).await?;
        }
        photos::empty_trash(self).await
    }

    /// After some or all of a member's sessions end, or they're suspended or gone, once that is saved. Nobody stays
    /// logged in or keeps receiving messages; pages that are still logged in connect again by themselves.
    fn sessions_ended(&self, member: uuid::Uuid) {
        self.logins.forget(member);
        self.live.close(member);
    }

    pub fn new(db: PgPool, config: Config) -> Self {
        App(Arc::new(Inner {
            mailer: Mailer::new(db.clone(), &config),
            db,
            config,
            limits: limit::Limits::default(),
            live: live::Hub::default(),
            logins: auth::Logins::default(),
            hashing: tokio::sync::Semaphore::new(2),
            resizing: tokio::sync::Semaphore::new(1),
        }))
    }
}

pub fn router(app: App) -> Router {
    let demo = app.config.demo;
    let mut api = Router::new()
        .route("/health", get(health))
        .route("/auth/signup", post(auth::signup))
        .route("/auth/resend", post(auth::resend))
        .route("/auth/verify", post(auth::verify))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/forgot", post(account::forgot))
        .route("/auth/reset", post(account::reset))
        .route("/me/password", put(account::change_password))
        .route("/me/appearance", put(account::appearance))
        .route("/me/message-emails", put(account::message_emails))
        .route("/me/delete", post(account::delete))
        .route("/me", get(people::me).put(people::save))
        .route(
            "/me/photos",
            put(photos::reorder)
                .merge(post(photos::add).layer(DefaultBodyLimit::max(photos::MAX_UPLOAD))),
        )
        .route("/me/photos/{id}", axum::routing::delete(photos::remove))
        .route("/people", get(people::search))
        .route("/people/{id}", get(people::show))
        .route("/places", get(places::list))
        .route("/people/{id}/block", post(messages::block))
        .route("/people/{id}/report", post(messages::report))
        .route("/messages", get(messages::conversations))
        .route("/messages/unread", get(messages::unread))
        .route("/messages/{id}", get(messages::thread).post(messages::send))
        .route("/messages/{id}/decline", post(messages::decline))
        .route("/live", get(live::connect))
        .route("/admin/reports", get(admin::reports))
        .route("/admin/suspended", get(admin::suspended))
        .route("/admin/people/{id}/resolve", post(admin::resolve))
        .route("/admin/people/{id}/suspend", post(admin::suspend))
        .route("/admin/people/{id}/unsuspend", post(admin::unsuspend))
        .route(
            "/admin/photos/{id}",
            axum::routing::delete(admin::remove_photo),
        )
        .fallback(|| async { error::Error::NotFound })
        .layer(DefaultBodyLimit::max(64 * 1024))
        // Everything here depends on who is asking.
        .layer(header_layer(header::CACHE_CONTROL, "no-store"));

    if demo {
        api = api.layer(axum::middleware::from_fn(demo::refuse));
    }

    let web = &app.config.web_dir;
    let assets = Router::new()
        .fallback_service(ServeDir::new(web.join("assets")))
        .layer(header_layer(
            header::CACHE_CONTROL,
            "public, max-age=31536000, immutable",
        ));
    // Anyone who has a photo's address can open it, but the addresses are random and only members are told them.
    let photos = Router::new()
        .fallback_service(ServeDir::new(&app.config.photo_dir))
        .layer(header_layer(
            header::CACHE_CONTROL,
            "private, max-age=31536000, immutable",
        ));
    // Any other path is a page of the website, which picks the screen itself.
    let site = ServeDir::new(web).fallback(ServeFile::new(web.join("index.html")));

    Router::new()
        .nest("/api", api)
        .nest("/assets", assets)
        .nest("/photos", photos)
        .fallback_service(site)
        .layer(header_layer(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(header_layer(header::REFERRER_POLICY, "same-origin"))
        .layer(header_layer(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; \
             object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        ))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(app)
}

/// Adds a header unless the response already set it.
fn header_layer(name: HeaderName, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value))
}

/// Fails if the database can't answer, so a deploy or monitor notices.
async fn health(State(app): State<App>) -> error::Result<Json<serde_json::Value>> {
    sqlx::query("select 1").execute(&app.db).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}
