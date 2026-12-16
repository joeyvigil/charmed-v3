//! Runs against a real Postgres. Each test gets its own empty database, made by sqlx.

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use charmed::{App, Config, Mail, router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

struct Site {
    app: App,
    router: Router,
    db: PgPool,
    photos: tempfile::TempDir,
}

struct Reply {
    status: StatusCode,
    cookie: Option<String>,
    body: Value,
}

impl Site {
    fn new(db: PgPool) -> Self {
        Self::with(db, |_| {})
    }

    fn with(db: PgPool, change: impl FnOnce(&mut Config)) -> Self {
        let photos = tempfile::tempdir().unwrap();
        let mut config = Config {
            database_url: String::new(),
            listen: String::new(),
            public_url: "http://site.test".into(),
            web_dir: "does-not-exist".into(),
            photo_dir: photos.path().into(),
            trust_proxy: false,
            demo: false,
            resend_api_key: None,
            resend_url: String::new(),
            mail_from: "Charmed <support@charmed.lol>".into(),
            mail_daily_limit: 100,
            mail_retry: std::time::Duration::from_millis(10),
        };
        change(&mut config);
        let app = App::new(db.clone(), config);
        Site {
            router: router(app.clone()),
            app,
            db,
            photos,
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

    async fn put(&self, path: &str, cookie: &str, body: Value) -> Reply {
        self.send("PUT", path, Some(cookie), Some(body)).await
    }

    async fn upload(&self, cookie: &str, kind: &str, bytes: Vec<u8>) -> Reply {
        let req = Request::post("/api/me/photos")
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, kind)
            .body(Body::from(bytes));
        let res = self.router.clone().oneshot(req.unwrap()).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        Reply {
            status,
            cookie: None,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    fn files(&self) -> usize {
        std::fs::read_dir(self.photos.path()).unwrap().count()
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
        json!({ "games": [], "movies": [], "shows": [], "books": [], "hobbies": [], "sports": [] })
    );
    assert!(
        !me.body.to_string().contains("1995"),
        "the birthdate stays private"
    );
    assert_eq!(
        me.body["email"], "sam@example.com",
        "only you see your address"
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
    for path in [
        "/me",
        "/people",
        "/places?q=dallas",
        &format!("/people/{id}"),
    ] {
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
        json!({ "total": 0, "people": [] }),
        "unfinished profiles aren't listed"
    );

    sqlx::raw_sql(
        "update profiles set city = 'Austin, TX', looking_for = '{Dating}' where name = 'ana';
         update profiles set shelf = jsonb_build_object('games', jsonb_build_array('Catan', 'Hades')) where name = 'ana';",
    )
    .execute(&site.db)
    .await
    .unwrap();

    let list = site.get("/people", &sam).await.body;
    assert_eq!(list["people"][0]["name"], "ana");
    assert!(list["people"][0].get("interested_in").is_none());
    assert_eq!(
        site.get("/people", &ana).await.body["total"],
        0,
        "you aren't in your own list"
    );
    let res = site.get(&format!("/people/{id}"), &sam).await;
    assert!(
        !res.body.to_string().contains("example.com"),
        "nobody else sees your email"
    );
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
    sqlx::query("insert into photos (id, user_id, position) select gen_random_uuid(), user_id, 1 from profiles")
        .execute(&site.db)
        .await
        .unwrap();
    sqlx::query("delete from users")
        .execute(&site.db)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar(
        "select (select count(*) from profiles) + (select count(*) from sessions) + (select count(*) from photos)",
    )
    .fetch_one(&site.db)
    .await
    .unwrap();
    assert_eq!(left, 0);
}

fn edit() -> Value {
    json!({
        "name": "Sam", "gender": "Nonbinary", "interested_in": ["Man", "Woman"], "looking_for": ["Friends", "Dating"],
        "city": "Austin, TX", "bio": "One.\n\nTwo.", "platforms": ["PC"], "pets": "Cat",
        "kids": null, "drinking": null, "theme": "Nord",
        "shelf": { "games": ["Hades", "Catan"], "movies": ["Dune"], "shows": [], "books": ["Dune"], "hobbies": ["Hiking"], "sports": [] }
    })
}

#[sqlx::test]
async fn editing_a_profile(db: PgPool) {
    let site = Site::new(db);
    let sam = site.member("sam").await;
    let ana = site.member("ana").await;
    let res = site.put("/me", &sam, edit()).await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.body);

    let me = site.get("/me", &sam).await.body;
    assert_eq!(me["bio"], "One.\n\nTwo.");
    assert_eq!(
        me["looking_for"],
        json!(["Dating", "Friends"]),
        "in the website's order"
    );
    assert_eq!(me["interested_in"], json!(["Woman", "Man"]));
    assert_eq!(me["shelf"]["games"], json!(["Hades", "Catan"]));

    let seen = site
        .get(&format!("/people/{}", me["id"].as_str().unwrap()), &ana)
        .await
        .body;
    assert_eq!(seen["theme"], "Nord");
    assert!(seen.get("interested_in").is_none(), "that stays private");

    // Saving again replaces the shelf, and tidies up what was typed.
    let mut next = edit();
    next["shelf"]["games"] = json!(["  Elden   Ring ", "elden ring", ""]);
    assert_eq!(
        site.put("/me", &sam, next).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        site.get("/me", &sam).await.body["shelf"]["games"],
        json!(["Elden Ring"])
    );
    assert_eq!(
        site.get("/me", &ana).await.body["name"],
        "ana",
        "nobody else changed"
    );
}

#[sqlx::test]
async fn editing_checks_everything(db: PgPool) {
    let site = Site::new(db);
    let sam = site.member("sam").await;
    site.put("/me", &sam, edit()).await;
    for (path, value) in [
        ("/name", json!(" ")),
        ("/name", json!("x".repeat(41))),
        ("/city", json!("")),
        ("/city", json!("Nowhere, ZZ")),
        ("/looking_for", json!([])),
        ("/looking_for", json!(["Money"])),
        ("/gender", json!("Wizard")),
        ("/bio", json!("x".repeat(1001))),
        ("/bio", json!("you r.e.t.a.r.d")),
        ("/shelf/games", json!(["a", "b", "c", "d", "e", "f"])),
        ("/shelf/sports", json!(["a", "b", "c", "d", "e", "f"])),
        ("/shelf/books", json!(["x".repeat(27)])),
        ("/shelf", json!("none")),
        // Five of each is fine, but not of everything.
        ("/shelf", {
            let five = json!(["a", "b", "c", "d", "e"]);
            json!({ "games": five, "movies": five, "shows": five, "books": five, "hobbies": ["f"] })
        }),
    ] {
        let mut body = edit();
        *body.pointer_mut(path).unwrap() = value;
        body["theme"] = "Dracula".into();
        let res = site.put("/me", &sam, body).await;
        assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY, "{path}");
    }
    assert_eq!(
        site.get("/me", &sam).await.body["theme"],
        "Nord",
        "nothing was half saved"
    );
}

/// A picture that is red on its left half and blue on its right.
fn picture(w: u32, h: u32, format: image::ImageFormat) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |x, _| {
        image::Rgb(if x < w / 2 {
            [220, 30, 30]
        } else {
            [30, 30, 220]
        })
    });
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, format).unwrap();
    out.into_inner()
}

/// Adds what a phone adds: a note to turn the picture a quarter clockwise, and where it was taken.
fn with_phone_data(jpeg: Vec<u8>) -> Vec<u8> {
    let mut exif =
        b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();
    exif.extend(b"GPS 30.2672N 97.7431W");
    let mut out = vec![0xff, 0xd8, 0xff, 0xe1];
    out.extend((exif.len() as u16 + 2).to_be_bytes());
    out.extend(exif);
    out.extend(&jpeg[2..]);
    out
}

#[sqlx::test]
async fn photos_lose_their_location_and_stand_upright(db: PgPool) {
    let site = Site::new(db);
    let sam = site.member("sam").await;
    let upload = with_phone_data(picture(2400, 1200, image::ImageFormat::Jpeg));
    assert!(upload.windows(3).any(|w| w == b"GPS"));
    let res = site.upload(&sam, "image/jpeg", upload).await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    let id = res.body["id"].as_str().unwrap().to_owned();
    assert_eq!(site.get("/me", &sam).await.body["photos"], json!([id]));

    for (name, size) in [("", (800, 1600)), ("-small", (320, 640))] {
        let saved = std::fs::read(site.photos.path().join(format!("{id}{name}.jpg"))).unwrap();
        for secret in [&b"GPS"[..], b"Exif"] {
            assert!(!saved.windows(secret.len()).any(|w| w == secret));
        }
        let img = image::load_from_memory(&saved).unwrap().into_rgb8();
        assert_eq!(img.dimensions(), size);
        // Left became top when it was turned upright.
        let (top, bottom) = (
            img.get_pixel(size.0 / 2, 20),
            img.get_pixel(size.0 / 2, size.1 - 20),
        );
        assert!(top[0] > 180 && bottom[2] > 180, "{top:?} {bottom:?}");
    }

    let req = Request::get(format!("/photos/{id}-small.jpg"))
        .body(Body::empty())
        .unwrap();
    let res = site.router.clone().oneshot(req).await.unwrap();
    assert_eq!(
        (res.status(), &res.headers()["content-type"]),
        (StatusCode::OK, &"image/jpeg".parse().unwrap())
    );
}

#[sqlx::test]
async fn only_real_photos_are_accepted(db: PgPool) {
    use image::ImageFormat::{Jpeg, Png, WebP};
    let site = Site::new(db);
    let sam = site.member("sam").await;
    for (kind, bytes) in [
        ("image/png", b"<svg onload=alert(1)>".to_vec()),
        ("image/jpeg", vec![]),
        ("image/jpeg", picture(400, 400, Jpeg)[..600].to_vec()),
        ("image/png", picture(100, 400, Png)),
        ("image/png", picture(5100, 5000, Png)),
        ("text/plain", picture(400, 400, Png)),
    ] {
        let res = site.upload(&sam, kind, bytes).await;
        assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY, "{kind}");
    }
    assert_eq!(site.files(), 0);
    for format in [Png, WebP] {
        assert_eq!(
            site.upload(&sam, "image/x", picture(400, 400, format))
                .await
                .status,
            StatusCode::CREATED
        );
    }
    let req = Request::post("/api/me/photos")
        .header("content-type", "image/png")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        site.router.clone().oneshot(req).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test]
async fn six_photos_at_most_even_at_the_same_moment(db: PgPool) {
    let site = Site::new(db);
    let sam = site.member("sam").await;
    let small = picture(200, 200, image::ImageFormat::Png);
    let tries = (0..9).map(|_| site.upload(&sam, "image/png", small.clone()));
    let results = futures_util::future::join_all(tries).await;
    assert_eq!(
        results
            .iter()
            .filter(|r| r.status == StatusCode::CREATED)
            .count(),
        6
    );
    site.app.clean_up().await.unwrap();
    assert_eq!(site.files(), 12, "two files per photo and none left over");
}

#[sqlx::test]
async fn ordering_and_removing_photos(db: PgPool) {
    let site = Site::new(db);
    let sam = site.member("sam").await;
    let ana = site.member("ana").await;
    let mut ids = vec![];
    for _ in 0..3 {
        let res = site
            .upload(
                &sam,
                "image/png",
                picture(200, 200, image::ImageFormat::Png),
            )
            .await;
        ids.push(res.body["id"].as_str().unwrap().to_owned());
    }
    let order = json!([ids[2], ids[0], ids[1]]);
    assert_eq!(
        site.put("/me/photos", &sam, order.clone()).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(site.get("/me", &sam).await.body["photos"], order);

    // Someone else's photos are out of reach.
    site.put("/me/photos", &ana, json!([ids[1], ids[0], ids[2]]))
        .await;
    let res = site
        .send(
            "DELETE",
            &format!("/me/photos/{}", ids[0]),
            Some(&ana),
            None,
        )
        .await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);
    assert_eq!(site.get("/me", &sam).await.body["photos"], order);

    let res = site
        .send(
            "DELETE",
            &format!("/me/photos/{}", ids[0]),
            Some(&sam),
            None,
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(
        site.get("/me", &sam).await.body["photos"],
        json!([ids[2], ids[1]])
    );
    assert_eq!(site.files(), 4, "the files are gone too");

    sqlx::query("delete from users")
        .execute(&site.db)
        .await
        .unwrap();
    site.app.clean_up().await.unwrap();
    assert_eq!(site.files(), 0, "deleting an account deletes its photos");
}

/// Adds people without going through sign-up. Everyone is 30 and looking for friends unless `more` says otherwise.
async fn add(site: &Site, name: &str, city: &str, more: Value) -> String {
    let cookie = site.member(name).await;
    let mut body = edit();
    body["name"] = name.into();
    body["city"] = city.into();
    for (key, value) in more.as_object().unwrap() {
        body[key] = value.clone();
    }
    let res = site.put("/me", &cookie, body).await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.body);
    cookie
}

#[sqlx::test]
async fn searching(db: PgPool) {
    let site = Site::new(db);
    let shelf =
        |games: Value| json!({ "games": games, "movies": [], "shows": [], "books": ["Piranesi"] });
    add(&site, "Far", "Seattle, WA", json!({ "gender": "Woman", "platforms": ["Switch"], "shelf": shelf(json!(["Pokémon Go", "Hades"])) })).await;
    add(&site, "Near", "plano tx", json!({ "gender": "Man", "looking_for": ["Dating"], "shelf": shelf(json!(["hades", "Catan"])) })).await;
    add(&site, "Mid", "Austin, TX", json!({ "gender": null, "shelf": { "games": ["Baldur’s Gate 3"], "hobbies": ["Baking"], "sports": ["Tennis"] } })).await;
    let sam = site.member("sam").await;
    for (name, age) in [("Far", 22), ("Near", 30), ("Mid", 45)] {
        sqlx::query("update profiles set birthdate = current_date - make_interval(years => $2, days => 9) where name = $1")
            .bind(name).bind(age).execute(&site.db).await.unwrap();
    }

    // Without a city of your own there are no distances, and everyone still shows up.
    let all = site.get("/people", &sam).await.body;
    assert_eq!(
        (&all["total"], &all["people"][0]["miles"]),
        (&json!(3), &Value::Null)
    );

    let mut body = edit();
    body["city"] = "Richardson, TX".into();
    assert_eq!(
        site.put("/me", &sam, body).await.status,
        StatusCode::NO_CONTENT
    );
    let all = site.get("/people", &sam).await.body;
    assert_eq!(
        all["people"][0]["city"], "Plano, TX",
        "saved the way the list writes it"
    );
    let miles: Vec<i64> = (0..3)
        .map(|i| all["people"][i]["miles"].as_i64().unwrap())
        .collect();
    assert!(
        (4..12).contains(&miles[0])
            && (170..210).contains(&miles[1])
            && (1650..1720).contains(&miles[2]),
        "{miles:?}"
    );
    let one = site
        .get(
            &format!("/people/{}", all["people"][2]["id"].as_str().unwrap()),
            &sam,
        )
        .await
        .body;
    assert_eq!(one["miles"], miles[2]);

    for (query, names) in [
        ("", vec!["Near", "Mid", "Far"]),
        ("gender=Woman", vec!["Far"]),
        ("gender=Woman&gender=Man", vec!["Near", "Far"]),
        ("miles=25", vec!["Near"]),
        ("miles=0", vec![]),
        ("miles=500", vec!["Near", "Mid"]),
        ("youngest=23&oldest=45", vec!["Near", "Mid"]),
        ("oldest=22", vec!["Far"]),
        ("platform=Switch", vec!["Far"]),
        ("goal=Dating", vec!["Near", "Mid", "Far"]),
        ("goal=Friends", vec!["Mid", "Far"]),
        ("shelf=games:Hades", vec!["Near", "Far"]),
        ("shelf=games:Hades&shelf=games:Catan", vec!["Near"]),
        ("shelf=games:Hades&shelf=games:HADES", vec!["Near", "Far"]),
        ("shelf=sports:tennis&shelf=hobbies:Baking", vec!["Mid"]),
        ("shelf=games:Tennis", vec![]),
        ("shelf=games:Pok%C3%A9mon+Go", vec!["Far"]),
        ("shelf=games:Pok%C3%A9mon", vec![]),
        ("shelf=books:Piranesi&q=hades", vec!["Near", "Far"]),
        ("shelf=movies:Piranesi", vec![]),
        ("shelf=games:%25", vec![]),
        ("q=near", vec!["Near"]),
        ("q=seattle", vec!["Far"]),
        ("q=pokemon", vec!["Far"]),
        ("q=BAKING+austin", vec!["Mid"]),
        ("q=baking+seattle", vec![]),
        ("q=baldur's", vec!["Mid"]),
        ("q=baldur%E2%80%99s", vec!["Mid"]),
        ("q=piranesi&miles=100", vec!["Near"]),
        ("q=%25", vec![]),
        ("q=_", vec![]),
        ("from=2", vec!["Far"]),
        ("from=3", vec![]),
    ] {
        let res = site.get(&format!("/people?{query}"), &sam).await;
        assert_eq!(res.status, StatusCode::OK, "{query}");
        let found: Vec<&str> = res.body["people"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(found, names, "{query}");
    }
    assert_eq!(site.get("/people?from=2", &sam).await.body["total"], 3);
    let unknown = site.get("/people?shelf=secrets:x", &sam).await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        site.get("/places?q=richardso", &sam).await.body[0],
        "Richardson, TX"
    );

    // In the same place, the newest member comes first.
    let twin = add(&site, "Twin", "Plano, TX", json!({})).await;
    assert_eq!(
        site.get("/people?miles=0", &twin).await.body["people"][0]["name"],
        "Near",
        "0 miles is your own city"
    );
    let names = |body: &Value| -> Vec<String> {
        body["people"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().into())
            .collect()
    };
    assert_eq!(
        names(&site.get("/people", &sam).await.body),
        ["Twin", "Near", "Mid", "Far"]
    );
    sqlx::query("update profiles set joined = now() - interval '2 years' where name = 'Twin'")
        .execute(&site.db)
        .await
        .unwrap();
    assert_eq!(
        names(&site.get("/people", &sam).await.body),
        ["Near", "Twin", "Mid", "Far"],
        "Twin joined long before Near"
    );

    // Counting stops past 100: the website shows "100+".
    sqlx::raw_sql(
        "insert into users (email, password_hash, email_verified_at)
             select 'many' || n || '@example.com', 'none', now() from generate_series(1, 150) n;
         insert into profiles (user_id, name, birthdate, city, lat, lon, looking_for)
             select id, 'Many', '1990-01-01', 'Boston, MA', 42.338, -71.018, '{Friends}'
             from users where email like 'many%@example.com';",
    )
    .execute(&site.db)
    .await
    .unwrap();
    let crowd = site.get("/people", &sam).await.body;
    assert_eq!(
        (
            crowd["total"].as_i64(),
            crowd["people"].as_array().unwrap().len()
        ),
        (Some(101), 24)
    );
    assert_eq!(
        names(&crowd)[..4],
        ["Near", "Twin", "Mid", "Many"],
        "Boston is nearer than Seattle"
    );

    // Going on past 100 keeps saying there are more until there aren't: 154 people here.
    for (from, total, sent) in [(96, 121, 24), (120, 145, 24), (144, 154, 10)] {
        let page = site.get(&format!("/people?from={from}"), &sam).await.body;
        let people = page["people"].as_array().unwrap().len();
        assert_eq!((page["total"].as_i64(), people), (Some(total), sent));
    }

    // Words that very many people have are looked for another way (`FEW_HOLD_WORDS`), and find the same people.
    sqlx::raw_sql(
        "insert into users (email, password_hash, email_verified_at)
             select 'crowd' || n || '@example.com', 'none', now() from generate_series(1, 6000) n;
         insert into profiles (user_id, name, birthdate, city, lat, lon, looking_for, words)
             select id, 'Crowd', '1990-01-01', 'Boston, MA', 42.338, -71.018, '{Friends}', 'crowd 100% zorp'
             from users where email like 'crowd%@example.com';
         update profiles set words = words || ' zorp' where name in ('Near', 'Mid');
         analyze profiles;",
    )
    .execute(&site.db)
    .await
    .unwrap();
    let plan: serde_json::Value = sqlx::query_scalar(
        "explain (format json) select from profiles p where p.words like '%zorp%'",
    )
    .fetch_one(&site.db)
    .await
    .unwrap();
    assert!(plan[0]["Plan"]["Plan Rows"].as_i64().unwrap() > 5000);
    let crowd = site.get("/people?q=Zorp", &sam).await.body;
    assert_eq!(crowd["total"], 101);
    assert_eq!(names(&crowd)[..3], ["Near", "Mid", "Crowd"]);
    // Up to about 1,000 people, and no further.
    let last = site.get("/people?from=984", &sam).await.body;
    assert_eq!(last["total"], 1008);
    assert_eq!(last["people"].as_array().unwrap().len(), 24);
    let further = site.get("/people?from=1008", &sam).await;
    assert_eq!(further.status, StatusCode::UNPROCESSABLE_ENTITY);
    let exact = site.get("/people?q=100%25+zorp", &sam).await.body;
    assert_eq!(names(&exact)[..2], ["Crowd", "Crowd"], "% is only a %");
}

async fn id_of(site: &Site, cookie: &str) -> String {
    site.get("/me", cookie).await.body["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn say(site: &Site, from: &str, to: &str, body: &str) -> Reply {
    site.send(
        "POST",
        &format!("/messages/{to}"),
        Some(from),
        Some(json!({ "body": body })),
    )
    .await
}

async fn act(site: &Site, who: &str, path: &str) -> StatusCode {
    site.send("POST", path, Some(who), None).await.status
}

fn bodies(thread: &Value) -> Vec<(&str, bool)> {
    let list = thread["messages"].as_array().unwrap();
    list.iter()
        .map(|m| (m["body"].as_str().unwrap(), m["mine"].as_bool().unwrap()))
        .collect()
}

#[sqlx::test]
async fn a_first_message_is_a_request_until_answered(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let (sam_id, ana_id) = (id_of(&site, &sam).await, id_of(&site, &ana).await);
    assert_eq!(site.get("/messages", &sam).await.body, json!([]));
    assert_eq!(
        site.get(&format!("/messages/{ana_id}"), &sam).await.body["messages"],
        json!([])
    );

    for text in [
        "Hi!",
        "Do you play Catan?",
        "  I have a group\n\non Fridays ",
    ] {
        assert_eq!(
            say(&site, &sam, &ana_id, text).await.status,
            StatusCode::CREATED
        );
    }
    let res = say(&site, &sam, &ana_id, "Hello?").await;
    assert_eq!(
        res.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "three before a reply"
    );
    assert_eq!(
        res.body["message"],
        "Wait for Ana to reply before you send more."
    );

    let mine = &site.get("/messages", &sam).await.body[0];
    assert_eq!(
        (
            &mine["name"],
            &mine["waiting"],
            &mine["request"],
            &mine["unread"]
        ),
        (&json!("Ana"), &json!(true), &json!(false), &json!(false))
    );
    let theirs = &site.get("/messages", &ana).await.body[0];
    assert_eq!(
        (&theirs["id"], &theirs["request"], &theirs["unread"]),
        (&json!(sam_id), &json!(true), &json!(true))
    );
    assert_eq!(theirs["last"]["body"], "I have a group\n\non Fridays");
    assert_eq!(site.get("/messages/unread", &ana).await.body, 1);

    let thread = site.get(&format!("/messages/{sam_id}"), &ana).await.body;
    assert_eq!(bodies(&thread)[0], ("Hi!", false));
    assert_eq!(
        site.get("/messages/unread", &ana).await.body,
        0,
        "opening it read it"
    );

    assert_eq!(
        say(&site, &ana, &sam_id, "Yes! Fridays work").await.status,
        StatusCode::CREATED
    );
    let thread = site.get(&format!("/messages/{ana_id}"), &sam).await.body;
    assert_eq!(
        (&thread["request"], &thread["waiting"]),
        (&json!(false), &json!(false))
    );
    assert_eq!(
        bodies(&thread).last().unwrap(),
        &("Yes! Fridays work", false)
    );
    assert_eq!(
        say(&site, &sam, &ana_id, "Great").await.status,
        StatusCode::CREATED,
        "no limit after a reply"
    );

    let long = "x".repeat(2001);
    for (body, why) in [
        ("   ", "empty"),
        (long.as_str(), "too long"),
        ("you f4ggot", "a blocked word"),
    ] {
        assert_eq!(
            say(&site, &sam, &ana_id, body).await.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{why}"
        );
    }
    assert_eq!(
        say(&site, &sam, &sam_id, "me").await.status,
        StatusCode::NOT_FOUND,
        "not to yourself"
    );
    let res = site
        .send(
            "POST",
            &format!("/messages/{ana_id}"),
            None,
            Some(json!({ "body": "hi" })),
        )
        .await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);

    // The list shows how a long message starts, and the conversation shows all of it.
    let long = format!("Fridays {}", "é".repeat(300));
    say(&site, &ana, &sam_id, &long).await;
    let last = &site.get("/messages", &sam).await.body[0]["last"];
    assert_eq!(last["body"].as_str().unwrap().chars().count(), 200);
    assert!(long.starts_with(last["body"].as_str().unwrap()));
    assert_eq!(last["mine"], false);
    let thread = site.get(&format!("/messages/{ana_id}"), &sam).await.body;
    assert_eq!(bodies(&thread).last().unwrap().0, long);
}

#[sqlx::test]
async fn older_messages_come_in_pages(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let ana_id = id_of(&site, &ana).await;
    say(&site, &sam, &ana_id, "0").await;
    sqlx::query("insert into messages (conversation, sender, body) select id, $1, n::text from conversations, generate_series(1, 69) n")
        .bind(uuid::Uuid::parse_str(&ana_id).unwrap())
        .execute(&site.db)
        .await
        .unwrap();
    let newest = site.get(&format!("/messages/{ana_id}"), &sam).await.body;
    assert_eq!((bodies(&newest).len(), &newest["more"]), (60, &json!(true)));
    assert_eq!(bodies(&newest)[59].0, "69");
    let first = newest["messages"][0]["id"].as_i64().unwrap();
    let older = site
        .get(&format!("/messages/{ana_id}?before={first}"), &sam)
        .await
        .body;
    assert_eq!(
        (bodies(&older).len(), bodies(&older)[0], &older["more"]),
        (10, ("0", true), &json!(false))
    );
}

#[sqlx::test]
async fn declining_ends_a_request(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let (sam_id, ana_id) = (id_of(&site, &sam).await, id_of(&site, &ana).await);
    say(&site, &sam, &ana_id, "Hi").await;
    let status = act(&site, &sam, &format!("/messages/{ana_id}/decline")).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "only the person asked can decline"
    );
    assert_eq!(
        act(&site, &ana, &format!("/messages/{sam_id}/decline")).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(site.get("/messages", &ana).await.body, json!([]));
    assert_eq!(site.get("/messages", &sam).await.body[0]["ended"], true);
    assert_eq!(
        say(&site, &sam, &ana_id, "Please?").await.body["message"],
        "This conversation has ended."
    );
    assert_eq!(
        say(&site, &ana, &sam_id, "Hi").await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[sqlx::test]
async fn blocking_hides_both_people_everywhere(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let (sam_id, ana_id) = (id_of(&site, &sam).await, id_of(&site, &ana).await);
    say(&site, &sam, &ana_id, "Hi").await;
    say(&site, &ana, &sam_id, "Hey").await;
    assert_eq!(
        act(&site, &ana, &format!("/people/{sam_id}/block")).await,
        StatusCode::NO_CONTENT
    );
    for (me, other) in [(&sam, &ana_id), (&ana, &sam_id)] {
        assert_eq!(site.get("/people", me).await.body["total"], 0);
        assert_eq!(
            site.get(&format!("/people/{other}"), me).await.status,
            StatusCode::NOT_FOUND
        );
        assert_eq!(site.get("/messages", me).await.body, json!([]));
        assert_eq!(
            site.get(&format!("/messages/{other}"), me).await.status,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            say(&site, me, other, "Hello?").await.status,
            StatusCode::NOT_FOUND
        );
    }
}

#[sqlx::test]
async fn fifteen_new_conversations_a_day(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    sqlx::raw_sql(
        "insert into users (email, password_hash, email_verified_at)
             select 'p' || n || '@example.com', 'none', now() from generate_series(1, 16) n;
         insert into profiles (user_id, name, birthdate, city, looking_for)
             select id, 'P', '1990-01-01', 'Austin, TX', '{Friends}' from users where email like 'p%@example.com';",
    )
    .execute(&site.db)
    .await
    .unwrap();
    let people: Vec<String> =
        sqlx::query_scalar("select id::text from users where email like 'p%@example.com'")
            .fetch_all(&site.db)
            .await
            .unwrap();
    let tries = people.iter().map(|p| say(&site, &sam, p, "Hi"));
    let results = futures_util::future::join_all(tries).await;
    assert_eq!(
        results
            .iter()
            .filter(|r| r.status == StatusCode::CREATED)
            .count(),
        15,
        "even all at once"
    );
    // Older ones stop counting after a day, and conversations already started never count.
    sqlx::query("update conversations set created_at = now() - interval '25 hours'")
        .execute(&site.db)
        .await
        .unwrap();
    for p in &people[14..] {
        assert_eq!(
            say(&site, &sam, p, "Hi again").await.status,
            StatusCode::CREATED
        );
    }
}

#[sqlx::test]
async fn who_can_write_to_whom(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let new = site.member("new").await;
    let (sam_id, new_id) = (id_of(&site, &sam).await, id_of(&site, &new).await);
    assert_eq!(
        say(&site, &sam, &new_id, "Hi").await.status,
        StatusCode::NOT_FOUND,
        "an unfinished profile can't be found"
    );
    assert_eq!(
        say(&site, &new, &sam_id, "Hi").await.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "finish your own first"
    );
    assert_eq!(site.get("/messages", &sam).await.body, json!([]));
}

#[sqlx::test]
async fn asking_about_a_photo(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let ana_id = id_of(&site, &ana).await;
    let mut ids = vec![];
    for who in [&ana, &sam] {
        let res = site
            .upload(who, "image/png", picture(300, 300, image::ImageFormat::Png))
            .await;
        ids.push(res.body["id"].as_str().unwrap().to_owned());
    }
    let (hers, his) = (&ids[0], &ids[1]);
    for (photo, status) in [
        (his, StatusCode::UNPROCESSABLE_ENTITY),
        (hers, StatusCode::CREATED),
    ] {
        let body = json!({ "body": "Where is this?", "photo": photo });
        let res = site
            .send(
                "POST",
                &format!("/messages/{ana_id}"),
                Some(&sam),
                Some(body),
            )
            .await;
        assert_eq!(res.status, status, "only their own photos");
    }
    site.send("DELETE", &format!("/me/photos/{hers}"), Some(&ana), None)
        .await;
    let thread = site.get(&format!("/messages/{ana_id}"), &sam).await.body;
    assert_eq!(bodies(&thread), vec![("Where is this?", true)]);
    assert_eq!(
        thread["messages"][0]["photo"],
        Value::Null,
        "the message stays when the photo goes"
    );
}

#[sqlx::test]
async fn reporting(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let path = format!("/people/{}/report", id_of(&site, &ana).await);
    let res = site
        .send("POST", &path, Some(&sam), Some(json!({ "reason": "Rude" })))
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    let body = json!({ "reason": "Seems under 18", "note": " Said she's 16 " });
    assert_eq!(
        site.send("POST", &path, Some(&sam), Some(body))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    let saved: (String, String) = sqlx::query_as("select reason, note from reports")
        .fetch_one(&site.db)
        .await
        .unwrap();
    assert_eq!(saved, ("Seems under 18".into(), "Said she's 16".into()));
    assert_eq!(
        site.get("/people", &sam).await.body["total"],
        1,
        "reporting alone doesn't hide anyone"
    );
}

#[sqlx::test]
async fn new_messages_arrive_live(db: PgPool) {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let (sam_id, ana_id) = (id_of(&site, &sam).await, id_of(&site, &ana).await);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service =
        router(site.app.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let ours = format!("http://{address}");
    for (cookie, origin) in [
        (ana.as_str(), "https://evil.example"),
        ("session=made-up", ours.as_str()),
    ] {
        let mut req = format!("ws://{address}/api/live")
            .into_client_request()
            .unwrap();
        req.headers_mut().insert("cookie", cookie.parse().unwrap());
        req.headers_mut().insert("origin", origin.parse().unwrap());
        assert!(
            tokio_tungstenite::connect_async(req).await.is_err(),
            "{origin}"
        );
    }
    let mut req = format!("ws://{address}/api/live")
        .into_client_request()
        .unwrap();
    req.headers_mut().insert("cookie", ana.parse().unwrap());
    req.headers_mut().insert("origin", ours.parse().unwrap());
    let (mut live, _) = tokio_tungstenite::connect_async(req).await.unwrap();

    say(&site, &sam, &ana_id, "Are you there?").await;
    let next = tokio::time::timeout(std::time::Duration::from_secs(5), live.next())
        .await
        .unwrap();
    let Some(Ok(Message::Text(text))) = next else {
        panic!("{next:?}")
    };
    let event: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (
            &event["type"],
            &event["with"],
            &event["message"]["body"],
            &event["message"]["mine"]
        ),
        (
            &json!("message"),
            &json!(sam_id),
            &json!("Are you there?"),
            &json!(false)
        )
    );

    // Changing the password ends other logins, and their open connections with them. Ana's own page comes back.
    let connect = async |cookie: &str| {
        let mut req = format!("ws://{address}/api/live")
            .into_client_request()
            .unwrap();
        req.headers_mut().insert("cookie", cookie.parse().unwrap());
        req.headers_mut().insert("origin", ours.parse().unwrap());
        tokio_tungstenite::connect_async(req).await
    };
    let other = site
        .post("/auth/login", login("ana", "correct horse"))
        .await
        .cookie
        .unwrap();
    let (mut thief, _) = connect(&other).await.unwrap();
    let change = json!({ "current": "correct horse", "new": "a new password" });
    let res = site.put("/me/password", &ana, change).await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    say(&site, &sam, &ana_id, "Just for you").await;
    let mut got = vec![];
    while let Ok(Some(Ok(message))) =
        tokio::time::timeout(std::time::Duration::from_secs(5), thief.next()).await
    {
        got.push(message.to_string());
    }
    // Told to look again, then closed.
    assert_eq!(got, [r#"{"type":"changed"}"#]);
    assert!(connect(&other).await.is_err());
    assert!(connect(&ana).await.is_ok());
}

async fn make_admin(site: &Site, cookie: &str) {
    let id = uuid::Uuid::parse_str(&id_of(site, cookie).await).unwrap();
    sqlx::query("update users set is_admin = true where id = $1")
        .bind(id)
        .execute(&site.db)
        .await
        .unwrap();
}

async fn decide(site: &Site, who: &str, path: &str, note: &str) -> Reply {
    site.send("POST", path, Some(who), Some(json!({ "note": note })))
        .await
}

#[sqlx::test]
async fn admin_pages_are_for_admins_only(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let ana_id = id_of(&site, &ana).await;
    assert_eq!(site.get("/me", &sam).await.body["admin"], false);
    for path in ["/admin/reports", "/admin/suspended"] {
        assert_eq!(
            site.get(path, &sam).await.status,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    let res = decide(
        &site,
        &sam,
        &format!("/admin/people/{ana_id}/suspend"),
        "Spam",
    )
    .await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);
    make_admin(&site, &sam).await;
    assert_eq!(site.get("/me", &sam).await.body["admin"], true);
    assert_eq!(site.get("/admin/reports", &sam).await.body, json!([]));
    assert_eq!(site.get("/me", &ana).await.body["admin"], false);
}

#[sqlx::test]
async fn reviewing_reports(db: PgPool) {
    let site = Site::new(db);
    let boss = add(&site, "Boss", "Austin, TX", json!({})).await;
    make_admin(&site, &boss).await;
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let kim = add(&site, "Kim", "Plano, TX", json!({})).await;
    let (sam_id, ana_id, kim_id) = (
        id_of(&site, &sam).await,
        id_of(&site, &ana).await,
        id_of(&site, &kim).await,
    );
    say(&site, &sam, &ana_id, "Hi Ana").await;
    say(&site, &sam, &kim_id, "Hi Kim").await;
    say(&site, &ana, &sam_id, "Hello").await;
    let report = async |who: &str, reason: &str| {
        let body = json!({ "reason": reason, "note": "Keeps writing" });
        site.send(
            "POST",
            &format!("/people/{sam_id}/report"),
            Some(who),
            Some(body),
        )
        .await
        .status
    };
    assert_eq!(
        report(&ana, "Unwanted messages").await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(report(&kim, "Fake profile").await, StatusCode::NO_CONTENT);

    let cases = site.get("/admin/reports", &boss).await.body;
    assert_eq!(
        cases.as_array().unwrap().len(),
        1,
        "one card per person reported"
    );
    let case = &cases[0];
    assert_eq!(case["person"]["name"], "Sam");
    let reports: Vec<(&str, &str)> = case["reports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["reason"].as_str().unwrap(),
                r["reporter_name"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        reports,
        vec![("Unwanted messages", "Ana"), ("Fake profile", "Kim")]
    );
    let sent: Vec<&str> = case["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["body"].as_str().unwrap())
        .collect();
    assert_eq!(
        sent,
        vec!["Hi Ana", "Hi Kim"],
        "only what Sam sent to the people who reported him"
    );

    let resolve = format!("/admin/people/{sam_id}/resolve");
    assert_eq!(
        decide(&site, &boss, &resolve, " ").await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        decide(&site, &boss, &resolve, "Just friendly").await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(site.get("/admin/reports", &boss).await.body, json!([]));
    assert_eq!(
        decide(&site, &boss, &resolve, "Again").await.status,
        StatusCode::NOT_FOUND,
        "nothing left open"
    );
    let outcome: String = sqlx::query_scalar("select distinct outcome from reports")
        .fetch_one(&site.db)
        .await
        .unwrap();
    assert_eq!(outcome, "Just friendly");
    assert_eq!(
        site.get(&format!("/people/{sam_id}"), &ana).await.status,
        StatusCode::OK,
        "closing changes nothing for Sam"
    );
}

#[sqlx::test]
async fn suspending_and_undoing_it(db: PgPool) {
    let site = Site::new(db);
    let boss = add(&site, "Boss", "Austin, TX", json!({})).await;
    make_admin(&site, &boss).await;
    let sam = add(&site, "sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let (sam_id, ana_id, boss_id) = (
        id_of(&site, &sam).await,
        id_of(&site, &ana).await,
        id_of(&site, &boss).await,
    );
    say(&site, &sam, &ana_id, "Hi").await;
    site.send(
        "POST",
        &format!("/people/{sam_id}/report"),
        Some(&ana),
        Some(json!({ "reason": "Seems under 18" })),
    )
    .await;

    let suspend = format!("/admin/people/{sam_id}/suspend");
    assert_eq!(
        decide(
            &site,
            &boss,
            &format!("/admin/people/{boss_id}/suspend"),
            "Oops"
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        decide(&site, &boss, &suspend, "Said he's 16").await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        decide(&site, &boss, &suspend, "Twice").await.status,
        StatusCode::NOT_FOUND
    );

    assert_eq!(
        site.get("/me", &sam).await.status,
        StatusCode::UNAUTHORIZED,
        "logged out everywhere"
    );
    let res = site
        .post("/auth/login", login("sam", "correct horse"))
        .await;
    assert_eq!(
        (res.status, &res.body["code"]),
        (StatusCode::FORBIDDEN, &json!("suspended"))
    );
    let res = site
        .post("/auth/login", login("sam", "wrong password"))
        .await;
    assert_eq!(
        res.body["code"], "bad_login",
        "only the right password finds out"
    );
    assert_eq!(
        site.get("/people", &ana).await.body["total"],
        1,
        "only Boss is left to see"
    );
    assert_eq!(
        site.get(&format!("/people/{sam_id}"), &ana).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(site.get("/messages", &ana).await.body, json!([]));
    assert_eq!(
        say(&site, &ana, &sam_id, "Hi?").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        site.get("/admin/reports", &boss).await.body,
        json!([]),
        "his reports were closed"
    );
    let list = site.get("/admin/suspended", &boss).await.body;
    assert_eq!(
        (&list[0]["name"], &list[0]["reason"]),
        (&json!("sam"), &json!("Said he's 16"))
    );

    let res = site
        .send(
            "POST",
            &format!("/admin/people/{sam_id}/unsuspend"),
            Some(&boss),
            None,
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(
        site.post("/auth/login", login("sam", "correct horse"))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        site.get("/messages", &ana).await.body[0]["name"],
        "sam",
        "everything is back"
    );
}

#[sqlx::test]
async fn admins_can_remove_a_photo(db: PgPool) {
    let site = Site::new(db);
    let boss = add(&site, "Boss", "Austin, TX", json!({})).await;
    make_admin(&site, &boss).await;
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let res = site
        .upload(
            &sam,
            "image/png",
            picture(300, 300, image::ImageFormat::Png),
        )
        .await;
    let photo = res.body["id"].as_str().unwrap().to_owned();
    assert_eq!(
        site.send(
            "DELETE",
            &format!("/admin/photos/{photo}"),
            Some(&sam),
            None
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        site.send(
            "DELETE",
            &format!("/admin/photos/{photo}"),
            Some(&boss),
            None
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(site.get("/me", &sam).await.body["photos"], json!([]));
    assert_eq!(site.files(), 0, "the files are gone right away");
}

fn reset_token(site: &Site) -> String {
    let mail = site.app.mailer.sent().pop().expect("an email was sent");
    let (_, rest) = mail
        .body
        .split_once("/reset#")
        .expect("it has a reset link");
    rest.split_whitespace().next().unwrap().to_owned()
}

#[sqlx::test]
async fn forgetting_a_password(db: PgPool) {
    let site = Site::new(db);
    let old = site.member("sam").await;
    let other_device = site
        .post("/auth/login", login("sam", "correct horse"))
        .await;
    let other_device = session(&other_device);

    let before = site.app.mailer.sent().len();
    let res = site
        .post("/auth/forgot", json!({ "email": "nobody@example.com" }))
        .await;
    assert_eq!(
        (res.status, site.app.mailer.sent().len()),
        (StatusCode::ACCEPTED, before),
        "no account, no email"
    );
    let res = site
        .post("/auth/forgot", json!({ "email": " Sam@Example.com " }))
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED, "the same answer");
    let first = reset_token(&site);
    site.post("/auth/forgot", json!({ "email": "sam@example.com" }))
        .await;
    let token = reset_token(&site);

    let reset = |token: &str, password: &str| {
        site.post(
            "/auth/reset",
            json!({ "token": token, "password": password }),
        )
    };
    assert_eq!(
        reset(&first, "new password").await.status,
        StatusCode::GONE,
        "only the newest link works"
    );
    assert_eq!(
        reset(&token, "short").await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let res = reset(&token, "new password").await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let fresh = session(&res);
    assert_eq!(
        site.get("/me", &fresh).await.status,
        StatusCode::OK,
        "logged in"
    );
    for cookie in [&old, &other_device] {
        assert_eq!(
            site.get("/me", cookie).await.status,
            StatusCode::UNAUTHORIZED,
            "logged out everywhere else"
        );
    }
    assert_eq!(
        reset(&token, "another one").await.status,
        StatusCode::GONE,
        "links work once"
    );
    assert_eq!(
        site.post("/auth/login", login("sam", "correct horse"))
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        site.post("/auth/login", login("sam", "new password"))
            .await
            .status,
        StatusCode::NO_CONTENT
    );

    site.post("/auth/forgot", json!({ "email": "sam@example.com" }))
        .await;
    let token = reset_token(&site);
    sqlx::query("update reset_tokens set expires_at = now() - interval '1 second'")
        .execute(&site.db)
        .await
        .unwrap();
    assert_eq!(
        reset(&token, "new password").await.status,
        StatusCode::GONE,
        "an hour at most"
    );
}

#[sqlx::test]
async fn a_reset_link_also_confirms_the_email(db: PgPool) {
    let site = Site::new(db);
    site.post("/auth/signup", form("sam")).await;
    site.post("/auth/forgot", json!({ "email": "sam@example.com" }))
        .await;
    let res = site
        .post(
            "/auth/reset",
            json!({ "token": reset_token(&site), "password": "new password" }),
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(
        site.post("/auth/login", login("sam", "new password"))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
}

#[sqlx::test]
async fn changing_a_password(db: PgPool) {
    let site = Site::new(db);
    let here = site.member("sam").await;
    let elsewhere = session(
        &site
            .post("/auth/login", login("sam", "correct horse"))
            .await,
    );
    assert_eq!(
        site.get("/me", &here).await.body["email"],
        "sam@example.com",
        "you see your own address"
    );
    let change = |current: &str, new: &str| {
        site.put(
            "/me/password",
            &here,
            json!({ "current": current, "new": new }),
        )
    };
    let res = change("wrong one", "new password").await;
    assert_eq!(
        (res.status, &res.body["message"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("That isn't your current password.")
        )
    );
    assert_eq!(
        change("correct horse", "short").await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        change("correct horse", "new password").await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        site.get("/me", &here).await.status,
        StatusCode::OK,
        "still logged in here"
    );
    assert_eq!(
        site.get("/me", &elsewhere).await.status,
        StatusCode::UNAUTHORIZED,
        "but nowhere else"
    );
    assert_eq!(
        site.post("/auth/login", login("sam", "new password"))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
}

#[sqlx::test]
async fn deleting_an_account(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let (sam_id, ana_id) = (id_of(&site, &sam).await, id_of(&site, &ana).await);
    site.upload(
        &sam,
        "image/png",
        picture(300, 300, image::ImageFormat::Png),
    )
    .await;
    say(&site, &sam, &ana_id, "Hi").await;
    site.send(
        "POST",
        &format!("/people/{ana_id}/report"),
        Some(&sam),
        Some(json!({ "reason": "Fake profile" })),
    )
    .await;
    let goodbye = |password: &str| {
        site.send(
            "POST",
            "/me/delete",
            Some(&sam),
            Some(json!({ "password": password })),
        )
    };

    assert_eq!(
        goodbye("wrong one").await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(site.files(), 2, "nothing happened");
    let res = goodbye("correct horse").await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let cookie = res.cookie.unwrap_or_default();
    assert!(
        cookie.starts_with("session=;") && cookie.contains("Max-Age=0"),
        "the cookie is cleared: {cookie}"
    );

    assert_eq!(site.files(), 0, "photos are gone right away");
    assert_eq!(site.get("/me", &sam).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        site.get(&format!("/people/{sam_id}"), &ana).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        site.get("/messages", &ana).await.body,
        json!([]),
        "the conversation is gone for both"
    );
    assert_eq!(
        site.post("/auth/login", login("sam", "correct horse"))
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    let left: i64 = sqlx::query_scalar("select count(*) from reports where reporter is null")
        .fetch_one(&site.db)
        .await
        .unwrap();
    assert_eq!(left, 1, "their report stays, without them");
    let res = site.post("/auth/signup", form("sam")).await;
    assert_eq!(
        res.status,
        StatusCode::ACCEPTED,
        "the address can join again"
    );
}

#[sqlx::test]
async fn appearance_is_saved_on_the_account(db: PgPool) {
    let site = Site::new(db);
    let sam = site.member("sam").await;
    assert_eq!(
        site.get("/me", &sam).await.body["appearance"],
        "charmed",
        "the site as designed, to start"
    );
    for (choice, status) in [
        ("dark", StatusCode::NO_CONTENT),
        ("device", StatusCode::NO_CONTENT),
        ("neon", StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let res = site
            .put("/me/appearance", &sam, json!({ "appearance": choice }))
            .await;
        assert_eq!(res.status, status, "{choice}");
    }
    let phone = session(
        &site
            .post("/auth/login", login("sam", "correct horse"))
            .await,
    );
    assert_eq!(
        site.get("/me", &phone).await.body["appearance"],
        "device",
        "the same on another device"
    );
}

/// Makes every message, and every alert already sent, `minutes` older.
async fn wait_minutes(site: &Site, minutes: i32) {
    for sql in [
        "update messages set created_at = created_at - make_interval(mins => $1)",
        "update conversations set last_at = last_at - make_interval(mins => $1)",
        "update reports set created_at = created_at - make_interval(mins => $1)",
        "update users set messages_alerted_at = messages_alerted_at - make_interval(mins => $1),
                          reports_alerted_at = reports_alerted_at - make_interval(mins => $1)",
    ] {
        sqlx::query(sql)
            .bind(minutes)
            .execute(&site.db)
            .await
            .unwrap();
    }
}

/// The emails one round of alerts sends.
async fn alerts(site: &Site) -> Vec<Mail> {
    let before = site.app.mailer.sent().len();
    site.app.send_alerts().await.unwrap();
    site.app.mailer.sent()[before..].to_vec()
}

#[sqlx::test]
async fn emails_about_messages_while_away(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let kim = add(&site, "Kim", "Plano, TX", json!({})).await;
    let (sam_id, kim_id) = (id_of(&site, &sam).await, id_of(&site, &kim).await);
    let ana_id = id_of(&site, &ana).await;
    assert_eq!(
        site.get("/me", &ana).await.body["message_emails"],
        true,
        "on to start"
    );

    say(&site, &sam, &ana_id, "Hi Ana, secret plans").await;
    assert!(
        alerts(&site).await.is_empty(),
        "not while it's new: she may be about to read it"
    );
    wait_minutes(&site, 11).await;
    let sent = alerts(&site).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, "ana@example.com");
    assert_eq!(
        sent[0].subject, "New message on Charmed",
        "no names on lock screens"
    );
    assert!(
        sent[0].body.contains("Sam wrote to you"),
        "{}",
        sent[0].body
    );
    assert!(
        sent[0].body.contains("http://site.test/messages/"),
        "{}",
        sent[0].body
    );
    assert!(
        !sent[0].body.contains("secret"),
        "never what the message says"
    );
    assert!(alerts(&site).await.is_empty(), "once per conversation");

    say(&site, &sam, &ana_id, "Hello?").await;
    say(&site, &kim, &ana_id, "Hey").await;
    wait_minutes(&site, 11).await;
    assert!(alerts(&site).await.is_empty(), "at most one an hour");
    wait_minutes(&site, 60).await;
    let sent = alerts(&site).await;
    assert_eq!(sent.len(), 1);
    assert!(sent[0].body.contains("Kim wrote"), "{}", sent[0].body);
    assert!(
        !sent[0].body.contains("Sam"),
        "Sam's is still unread since the last email"
    );

    // Reading starts it over.
    site.get(&format!("/messages/{sam_id}"), &ana).await;
    site.get(&format!("/messages/{kim_id}"), &ana).await;
    say(&site, &sam, &ana_id, "Still there?").await;
    say(&site, &kim, &ana_id, "Ping").await;
    wait_minutes(&site, 61).await;
    let sent = alerts(&site).await;
    assert_eq!(sent.len(), 1, "one email for both");
    assert_eq!(sent[0].subject, "New messages on Charmed");
    assert!(
        sent[0].body.contains("wrote to you")
            && sent[0].body.contains("Sam")
            && sent[0].body.contains("Kim")
    );
    assert!(
        sent[0].body.contains("http://site.test/messages\n"),
        "{}",
        sent[0].body
    );

    // Turned off.
    let res = site
        .put("/me/message-emails", &ana, json!({ "on": false }))
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(site.get("/me", &ana).await.body["message_emails"], false);
    site.get(&format!("/messages/{sam_id}"), &ana).await;
    say(&site, &sam, &ana_id, "Last one").await;
    wait_minutes(&site, 61).await;
    assert!(alerts(&site).await.is_empty());

    // Nothing about someone blocked.
    site.put("/me/message-emails", &ana, json!({ "on": true }))
        .await;
    assert_eq!(
        act(&site, &ana, &format!("/people/{sam_id}/block")).await,
        StatusCode::NO_CONTENT
    );
    wait_minutes(&site, 61).await;
    assert!(alerts(&site).await.is_empty());
}

#[sqlx::test]
async fn emails_admins_about_new_reports(db: PgPool) {
    let site = Site::new(db);
    let boss = add(&site, "Boss", "Austin, TX", json!({})).await;
    make_admin(&site, &boss).await;
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let kim = add(&site, "Kim", "Plano, TX", json!({})).await;
    let sam_id = id_of(&site, &sam).await;
    let report = async |who: &str| {
        let body = json!({ "reason": "Fake profile", "note": "" });
        let path = format!("/people/{sam_id}/report");
        site.send("POST", &path, Some(who), Some(body)).await.status
    };
    assert!(alerts(&site).await.is_empty());
    assert_eq!(report(&ana).await, StatusCode::NO_CONTENT);
    let sent = alerts(&site).await;
    assert_eq!(sent.len(), 1, "only admins");
    assert_eq!(
        (sent[0].to.as_str(), sent[0].subject.as_str()),
        ("boss@example.com", "New reports on Charmed")
    );
    assert!(
        sent[0]
            .body
            .contains("There is a new report to review: http://site.test/admin"),
        "{}",
        sent[0].body
    );
    assert!(alerts(&site).await.is_empty());
    assert_eq!(report(&kim).await, StatusCode::NO_CONTENT);
    assert!(alerts(&site).await.is_empty(), "at most one an hour");
    wait_minutes(&site, 61).await;
    let sent = alerts(&site).await;
    assert!(
        sent[0].body.contains("There is a new report"),
        "only the one since: {}",
        sent[0].body
    );
}

#[sqlx::test]
async fn account_emails_come_first_when_the_day_runs_low(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let ana = add(&site, "Ana", "Plano, TX", json!({})).await;
    let ana_id = id_of(&site, &ana).await;
    say(&site, &sam, &ana_id, "Hi").await;
    wait_minutes(&site, 11).await;
    let today = |sent: i32| {
        sqlx::query("update mail_days set sent = $1 where day = (now() at time zone 'utc')::date")
            .bind(sent)
            .execute(&site.db)
    };
    today(70).await.unwrap();
    assert!(alerts(&site).await.is_empty(), "alerts stop at 70 of 100");
    let forgot = async || {
        let before = site.app.mailer.sent().len();
        site.post("/auth/forgot", json!({ "email": "sam@example.com" }))
            .await;
        site.app.mailer.sent().len() - before
    };
    assert_eq!(forgot().await, 1, "account emails still go");
    today(100).await.unwrap();
    assert_eq!(forgot().await, 0, "until the day's allowance is used up");
    sqlx::query("update mail_days set day = day - 1")
        .execute(&site.db)
        .await
        .unwrap();
    assert_eq!(
        alerts(&site).await.len(),
        1,
        "a new day: Ana's alert was waiting"
    );
}

#[sqlx::test]
async fn sends_through_resend(db: PgPool) {
    use axum::{extract::State, http::HeaderMap, routing::post};
    use std::sync::{Arc, Mutex};
    type Seen = Arc<Mutex<Vec<(HeaderMap, Value)>>>;
    // A stand-in for Resend: fails once, then takes one email, then refuses one as invalid.
    let seen: Seen = Arc::default();
    let answers = Arc::new(Mutex::new(vec![422, 200, 500]));
    let fake = Router::new()
        .route(
            "/emails",
            post(
                async |State((seen, answers)): State<(Seen, Arc<Mutex<Vec<u16>>>)>,
                       headers: HeaderMap,
                       axum::Json(body): axum::Json<Value>| {
                    seen.lock().unwrap().push((headers, body));
                    let status =
                        StatusCode::from_u16(answers.lock().unwrap().pop().unwrap()).unwrap();
                    (
                        status,
                        axum::Json(json!({ "id": "1", "name": "validation_error" })),
                    )
                },
            ),
        )
        .with_state((seen.clone(), answers));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    let site = Site::with(db, |config| {
        config.resend_api_key = Some("re_test".into());
        config.resend_url = format!("http://{address}/emails");
    });
    let wait_for = async |count: usize| {
        for _ in 0..200 {
            if seen.lock().unwrap().len() >= count {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!(
            "Resend was asked {} times, not {count}",
            seen.lock().unwrap().len()
        );
    };

    let real = |name: &str| with(form(name), "email", &format!("{name}@charmed.lol"));
    assert_eq!(
        site.post("/auth/signup", real("sam")).await.status,
        StatusCode::ACCEPTED
    );
    wait_for(2).await;
    {
        let seen = seen.lock().unwrap();
        let ((first, body), (again, _)) = (&seen[0], &seen[1]);
        assert_eq!(first["authorization"], "Bearer re_test");
        assert_eq!(
            first["idempotency-key"], again["idempotency-key"],
            "a retry can't send it twice"
        );
        assert_eq!(body["from"], "Charmed <support@charmed.lol>");
        assert_eq!(body["to"], json!(["sam@charmed.lol"]));
        assert_eq!(body["subject"], "Confirm your email for Charmed");
        assert!(
            body["text"]
                .as_str()
                .unwrap()
                .contains("http://site.test/verify#")
        );
    }
    assert!(site.app.mailer.sent().is_empty(), "not kept in memory");

    assert_eq!(
        site.post("/auth/signup", real("ana")).await.status,
        StatusCode::ACCEPTED
    );
    wait_for(3).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    assert_eq!(
        seen.lock().unwrap().len(),
        3,
        "a refused email isn't retried"
    );

    // Made-up addresses are only printed, even with a key.
    site.post("/auth/signup", form("kim")).await;
    assert_eq!(site.app.mailer.sent().len(), 1);
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(seen.lock().unwrap().len(), 3);
}

#[sqlx::test]
async fn every_visitor_to_the_demo_gets_their_own_copy(db: PgPool) {
    // The people are made as on the real site, then moved to the addresses the demo looks for.
    let real = Site::new(db.clone());
    let alex = add(&real, "alex", "Chicago, IL", json!({})).await;
    let rosa = add(&real, "rosa", "Chicago, IL", json!({})).await;
    let (alex_id, rosa_id) = (id_of(&real, &alex).await, id_of(&real, &rosa).await);
    assert_eq!(
        real.upload(
            &alex,
            "image/png",
            picture(300, 300, image::ImageFormat::Png)
        )
        .await
        .status,
        StatusCode::CREATED
    );
    say(&real, &rosa, &alex_id, "Catan on Sunday?").await;
    say(&real, &alex, &rosa_id, "Yes!").await;
    say(&real, &rosa, &alex_id, "I'll bring tarts").await;
    sqlx::raw_sql(
        "update users set email = 'demo@charmed.lol' where email like 'alex%';
         update users set email = 'rosa@sample.invalid' where email like 'rosa%'",
    )
    .execute(&db)
    .await
    .unwrap();
    let site = Site::with(db, |c| {
        c.demo = true;
        c.photo_dir = real.photos.path().into();
    });

    let enter = async || {
        let res = site
            .post(
                "/auth/login",
                json!({ "email": "demo@charmed.lol", "password": "playertwo" }),
            )
            .await;
        assert_eq!(res.status, StatusCode::NO_CONTENT);
        res.cookie.unwrap().split(';').next().unwrap().to_owned()
    };
    let (one, two) = (enter().await, enter().await);
    let me = site.get("/me", &one).await.body;
    assert_eq!(me["name"], "alex");
    assert_ne!(me["id"], alex_id.as_str());
    assert_ne!(me["id"], site.get("/me", &two).await.body["id"]);
    // Their own photo: deleting it leaves the other copies' alone.
    let photo = me["photos"][0].as_str().unwrap();
    assert_eq!(
        site.send("DELETE", &format!("/me/photos/{photo}"), Some(&one), None)
            .await
            .status,
        StatusCode::NO_CONTENT
    );

    // The conversation came along, with the last message unread.
    assert_eq!(site.get("/messages/unread", &one).await.body, 1);
    let thread = site.get(&format!("/messages/{rosa_id}"), &one).await.body;
    let said: Vec<_> = thread["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["mine"].as_bool().unwrap(), m["body"].as_str().unwrap()))
        .collect();
    assert_eq!(
        said,
        [
            (false, "Catan on Sunday?"),
            (true, "Yes!"),
            (false, "I'll bring tarts")
        ]
    );
    assert_eq!(site.get("/messages/unread", &one).await.body, 0);

    // What one visitor writes, the other doesn't see; nor do they find each other.
    assert_eq!(
        say(&site, &one, &rosa_id, "Secret").await.status,
        StatusCode::CREATED
    );
    let other = site.get(&format!("/messages/{rosa_id}"), &two).await.body;
    assert_eq!(other["messages"].as_array().unwrap().len(), 3);
    let found = site.get("/people", &two).await.body;
    assert_eq!(found["total"], 1);
    assert_eq!(found["people"][0]["name"], "rosa");

    // Nothing that sends email or keeps a visitor's picture.
    for path in ["/auth/signup", "/auth/resend", "/auth/forgot"] {
        assert_eq!(
            site.post(path, form("eve")).await.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{path}"
        );
    }
    assert_eq!(
        site.upload(
            &one,
            "image/png",
            picture(300, 300, image::ImageFormat::Png)
        )
        .await
        .status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // A day later the copies are gone, and the original isn't.
    sqlx::query("update users set created_at = now() - interval '25 hours' where id::text = $1")
        .bind(me["id"].as_str().unwrap())
        .execute(&site.db)
        .await
        .unwrap();
    site.app.clean_up().await.unwrap();
    assert_eq!(site.get("/me", &one).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(site.get("/me", &two).await.status, StatusCode::OK);
    enter().await;
}

#[sqlx::test]
async fn searching_by_messages(db: PgPool) {
    let site = Site::new(db);
    let sam = add(&site, "Sam", "Austin, TX", json!({})).await;
    let sam_id = id_of(&site, &sam).await;
    let mut ids = std::collections::HashMap::new();
    let mut cookies = std::collections::HashMap::new();
    for name in [
        "Stranger", "Waiting", "Talking", "Asking", "Declined", "Refused", "Blocked",
    ] {
        let cookie = add(&site, name, "Austin, TX", json!({})).await;
        ids.insert(name, id_of(&site, &cookie).await);
        cookies.insert(name, cookie);
    }
    for name in ["Waiting", "Refused", "Blocked"] {
        say(&site, &sam, &ids[name], "Hi").await;
    }
    for name in ["Talking", "Asking", "Declined"] {
        say(&site, &cookies[name], &sam_id, "Hi").await;
    }
    say(&site, &sam, &ids["Talking"], "Hi yourself").await;
    act(
        &site,
        &sam,
        &format!("/messages/{}/decline", ids["Declined"]),
    )
    .await;
    act(
        &site,
        &cookies["Refused"],
        &format!("/messages/{sam_id}/decline"),
    )
    .await;
    act(&site, &sam, &format!("/people/{}/block", ids["Blocked"])).await;

    let found = async |query: &str| {
        let body = site.get(&format!("/people?{query}"), &sam).await.body;
        let mut names: Vec<String> = body["people"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().into())
            .collect();
        assert_eq!(body["total"], names.len());
        names.sort();
        names
    };
    assert_eq!(found("messages=none").await, ["Stranger"]);
    assert_eq!(found("messages=requests").await, ["Asking"]);
    assert_eq!(
        found("messages=inbox").await,
        ["Refused", "Talking", "Waiting"]
    );
    assert_eq!(found("messages=inbox&q=talking").await, ["Talking"]);
    assert_eq!(found("").await.len(), 6);

    // The same people as on the Messages page.
    let list = site.get("/messages", &sam).await.body;
    for (request, query) in [(true, "messages=requests"), (false, "messages=inbox")] {
        let mut names: Vec<&str> = list
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["request"] == request)
            .map(|c| c["name"].as_str().unwrap())
            .collect();
        names.sort();
        assert_eq!(found(query).await, names);
    }
}
