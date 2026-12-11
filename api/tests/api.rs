//! Runs against a real Postgres. Each test gets its own empty database, made by sqlx.

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use charmed::{App, Config, router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

struct Site {
    app: App,
    router: Router,
    db: PgPool,
}

struct Reply {
    status: StatusCode,
    cookie: Option<String>,
    body: Value,
}

impl Site {
    fn new(db: PgPool) -> Self {
        let app = App::new(
            db.clone(),
            Config {
                database_url: String::new(),
                listen: String::new(),
                public_url: "http://site.test".into(),
                web_dir: "does-not-exist".into(),
                trust_proxy: false,
            },
        );
        Site {
            router: router(app.clone()),
            app,
            db,
        }
    }

    async fn send(
        &self,
        method: &str,
        path: &str,
        cookie: Option<&str>,
        body: Option<Value>,
    ) -> Reply {
        let mut req = Request::builder().method(method).uri(format!("/api{path}"));
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        let req = match body {
            Some(b) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        };
        let res = self.router.clone().oneshot(req.unwrap()).await.unwrap();
        let status = res.status();
        let cookie = res
            .headers()
            .get(header::SET_COOKIE)
            .map(|c| c.to_str().unwrap().to_owned());
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Reply {
            status,
            cookie,
            body,
        }
    }

    async fn post(&self, path: &str, body: Value) -> Reply {
        self.send("POST", path, None, Some(body)).await
    }

    async fn get(&self, path: &str, cookie: &str) -> Reply {
        self.send("GET", path, Some(cookie), None).await
    }

    /// The token in the newest confirmation email.
    fn token(&self) -> String {
        let mail = self.app.mailer.sent().pop().expect("an email was sent");
        let (_, rest) = mail.body.split_once("/verify#").expect("it has a link");
        rest.split_whitespace().next().unwrap().to_owned()
    }

    /// Signs up, confirms the email and returns the session cookie.
    async fn member(&self, name: &str) -> String {
        let res = self.post("/auth/signup", form(name)).await;
        assert_eq!(res.status, StatusCode::ACCEPTED);
        let res = self
            .post("/auth/verify", json!({ "token": self.token() }))
            .await;
        assert_eq!(res.status, StatusCode::NO_CONTENT);
        session(&res)
    }
}

fn form(name: &str) -> Value {
    json!({ "name": name, "email": format!("{name}@example.com"), "password": "correct horse", "birthdate": "1995-06-01" })
}

fn with(mut form: Value, key: &str, value: &str) -> Value {
    form[key] = value.into();
    form
}

fn login(name: &str, password: &str) -> Value {
    json!({ "email": format!("{name}@example.com"), "password": password })
}

fn session(res: &Reply) -> String {
    let cookie = res.cookie.as_deref().expect("a cookie was set");
    cookie.split(';').next().unwrap().to_owned()
}

#[sqlx::test]
async fn sign_up_confirm_and_log_in(db: PgPool) {
    let site = Site::new(db);
    let res = site
        .post(
            "/auth/signup",
            with(form("sam"), "email", " Sam@Example.com "),
        )
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
    assert!(
        res.cookie.is_none(),
        "no session before the email is confirmed"
    );

    let res = site
        .post("/auth/verify", json!({ "token": site.token() }))
        .await;
    let flags = res.cookie.clone().unwrap();
    assert!(
        flags.contains("HttpOnly") && flags.contains("SameSite=Lax"),
        "{flags}"
    );

    let me = site.get("/me", &session(&res)).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["name"], "sam");
    assert!(me.body["age"].as_i64().unwrap() >= 31);
    assert_eq!(
        me.body["shelf"],
        json!({ "games": [], "movies": [], "shows": [], "books": [] })
    );
    assert!(
        !me.body.to_string().contains("1995"),
        "the birthdate stays private"
    );
    assert!(
        !me.body.to_string().contains("example.com"),
        "the email stays private"
    );

    let res = site
        .post("/auth/login", login("SAM", "correct horse"))
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(site.get("/me", &session(&res)).await.status, StatusCode::OK);
}

#[sqlx::test]
async fn logging_out_ends_the_session(db: PgPool) {
    let site = Site::new(db);
    let cookie = site.member("sam").await;
    let res = site.send("POST", "/auth/logout", Some(&cookie), None).await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(
        site.get("/me", &cookie).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test]
async fn expired_sessions_and_links_stop_working(db: PgPool) {
    let site = Site::new(db);
    let cookie = site.member("sam").await;
    sqlx::query("update sessions set expires_at = now()")
        .execute(&site.db)
        .await
        .unwrap();
    assert_eq!(
        site.get("/me", &cookie).await.status,
        StatusCode::UNAUTHORIZED
    );

    site.post("/auth/signup", form("ana")).await;
    sqlx::query("update email_tokens set expires_at = now()")
        .execute(&site.db)
        .await
        .unwrap();
    let res = site
        .post("/auth/verify", json!({ "token": site.token() }))
        .await;
    assert_eq!((res.status, res.cookie), (StatusCode::GONE, None));
}

#[sqlx::test]
async fn signup_checks_the_form(db: PgPool) {
    let site = Site::new(db);
    let this_year = chrono::Datelike::year(&chrono::Utc::now());
    for (key, value) in [
        ("name", "  "),
        ("email", "sam"),
        ("email", "sam@host"),
        ("email", "sam@example.com\nBcc: x@example.com"),
        ("password", "short"),
        ("birthdate", &format!("{}-01-01", this_year - 17)),
        ("birthdate", "1803-01-01"),
        ("birthdate", "yesterday"),
    ] {
        let res = site
            .post("/auth/signup", with(form("sam"), key, value))
            .await;
        assert_eq!(
            res.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{key}: {value:?}"
        );
        assert!(res.body["message"].is_string());
    }
    assert!(site.app.mailer.sent().is_empty());
}

#[sqlx::test]
async fn eighteen_today_is_old_enough_and_tomorrow_is_not(db: PgPool) {
    let site = Site::new(db);
    let today = (chrono::Utc::now() - chrono::TimeDelta::hours(10)).date_naive();
    let birthday = today
        .checked_sub_months(chrono::Months::new(18 * 12))
        .unwrap();
    let res = site
        .post(
            "/auth/signup",
            with(form("sam"), "birthdate", &birthday.to_string()),
        )
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
    let tomorrow = birthday + chrono::TimeDelta::days(2);
    let res = site
        .post(
            "/auth/signup",
            with(form("ana"), "birthdate", &tomorrow.to_string()),
        )
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn signup_does_not_reveal_or_change_existing_accounts(db: PgPool) {
    let site = Site::new(db);
    site.member("sam").await;
    let res = site
        .post(
            "/auth/signup",
            with(form("sam"), "password", "someone else's"),
        )
        .await;
    assert_eq!((res.status, res.body), (StatusCode::ACCEPTED, Value::Null));
    let mail = site.app.mailer.sent().pop().unwrap();
    assert!(mail.subject.contains("already have"), "{}", mail.subject);
    assert!(!mail.body.contains("/verify#"));

    let res = site
        .post("/auth/login", login("sam", "someone else's"))
        .await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
}

/// Someone who signs up with another person's address can't hold on to it.
#[sqlx::test]
async fn the_newest_signup_wins_until_the_email_is_confirmed(db: PgPool) {
    let site = Site::new(db);
    site.post(
        "/auth/signup",
        with(form("sam"), "password", "the impostor's"),
    )
    .await;
    let old = site.token();
    site.post("/auth/signup", with(form("sam"), "name", "Real Sam"))
        .await;

    let res = site.post("/auth/verify", json!({ "token": old })).await;
    assert_eq!(res.status, StatusCode::GONE);
    let res = site
        .post("/auth/verify", json!({ "token": site.token() }))
        .await;
    assert_eq!(
        site.get("/me", &session(&res)).await.body["name"],
        "Real Sam"
    );
    let res = site
        .post("/auth/login", login("sam", "the impostor's"))
        .await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn wrong_password_and_unknown_email_look_the_same(db: PgPool) {
    let site = Site::new(db);
    site.member("sam").await;
    let wrong = site
        .post("/auth/login", login("sam", "wrong password"))
        .await;
    let unknown = site
        .post("/auth/login", login("nobody", "wrong password"))
        .await;
    assert_eq!((wrong.status, &wrong.body), (unknown.status, &unknown.body));
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn logging_in_before_confirming_sends_a_new_link(db: PgPool) {
    let site = Site::new(db);
    site.post("/auth/signup", form("sam")).await;
    // Only the right password reveals that the account is waiting.
    let res = site
        .post("/auth/login", login("sam", "wrong password"))
        .await;
    assert_eq!(res.body["code"], "bad_login");
    let res = site
        .post("/auth/login", login("sam", "correct horse"))
        .await;
    assert_eq!((res.status, res.cookie), (StatusCode::FORBIDDEN, None));
    assert_eq!(res.body["code"], "unverified");
    assert_eq!(site.app.mailer.sent().len(), 2);
    let res = site
        .post("/auth/verify", json!({ "token": site.token() }))
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
}

#[sqlx::test]
async fn asking_for_another_link_never_reveals_accounts(db: PgPool) {
    let site = Site::new(db);
    site.member("sam").await;
    for email in ["sam@example.com", "nobody@example.com"] {
        let res = site.post("/auth/resend", json!({ "email": email })).await;
        assert_eq!((res.status, res.body), (StatusCode::ACCEPTED, Value::Null));
    }
    assert_eq!(site.app.mailer.sent().len(), 1, "only the signup email");
}

#[sqlx::test]
async fn guessing_passwords_and_flooding_inboxes_is_limited(db: PgPool) {
    let site = Site::new(db);
    site.member("sam").await;
    for _ in 0..10 {
        let res = site
            .post("/auth/login", login("sam", "wrong password"))
            .await;
        assert_eq!(res.status, StatusCode::UNAUTHORIZED);
    }
    let res = site
        .post("/auth/login", login("sam", "correct horse"))
        .await;
    assert_eq!(res.status, StatusCode::TOO_MANY_REQUESTS);

    for _ in 0..5 {
        site.post("/auth/signup", form("ana")).await;
    }
    let res = site
        .post("/auth/resend", json!({ "email": "ana@example.com" }))
        .await;
    assert_eq!(res.status, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test]
async fn profiles_are_for_members_only(db: PgPool) {
    let site = Site::new(db);
    let sam = site.member("sam").await;
    let id = site.get("/me", &sam).await.body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for path in ["/me", "/people", &format!("/people/{id}")] {
        for cookie in [None, Some("session=made-up")] {
            let res = site.send("GET", path, cookie, None).await;
            assert_eq!(res.status, StatusCode::UNAUTHORIZED, "{path}");
        }
    }
}

#[sqlx::test]
async fn viewing_people(db: PgPool) {
    let site = Site::new(db);
    let sam = site.member("sam").await;
    let ana = site.member("ana").await;
    let id = site.get("/me", &ana).await.body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        site.get("/people", &sam).await.body,
        json!([]),
        "unfinished profiles aren't listed"
    );

    sqlx::raw_sql(
        "update profiles set city = 'Austin, TX', looking_for = '{Dating}' where name = 'ana';
         insert into shelf_items select user_id, 'games', 2, 'Hades' from profiles where name = 'ana';
         insert into shelf_items select user_id, 'games', 1, 'Catan' from profiles where name = 'ana';",
    )
    .execute(&site.db)
    .await
    .unwrap();

    let list = site.get("/people", &sam).await.body;
    assert_eq!(list[0]["name"], "ana");
    assert_eq!(
        site.get("/people", &ana).await.body,
        json!([]),
        "you aren't in your own list"
    );
    let res = site.get(&format!("/people/{id}"), &sam).await;
    assert_eq!(
        res.body["shelf"]["games"],
        json!(["Catan", "Hades"]),
        "in shelf order"
    );

    sqlx::query("update users set email_verified_at = null where id::text = $1")
        .bind(&id)
        .execute(&site.db)
        .await
        .unwrap();
    for id in [&*id, "00000000-0000-0000-0000-000000000000", "not-an-id"] {
        assert_eq!(
            site.get(&format!("/people/{id}"), &sam).await.status,
            StatusCode::NOT_FOUND,
            "{id}"
        );
    }
}

#[sqlx::test]
async fn deleting_a_user_deletes_everything_about_them(db: PgPool) {
    let site = Site::new(db);
    site.member("sam").await;
    sqlx::query("insert into shelf_items select user_id, 'books', 1, 'Dune' from profiles")
        .execute(&site.db)
        .await
        .unwrap();
    sqlx::query("delete from users")
        .execute(&site.db)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar(
        "select (select count(*) from profiles) + (select count(*) from sessions) + (select count(*) from shelf_items)",
    )
    .fetch_one(&site.db)
    .await
    .unwrap();
    assert_eq!(left, 0);
}
