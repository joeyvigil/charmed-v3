use std::{collections::BTreeMap, time::Duration};

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use axum_extra::extract::Query;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, Postgres, QueryBuilder, types::Json as Jsonb};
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
    hobbies: Vec<String>,
    sports: Vec<String>,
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

/// What a profile query selects, with p as the profile and d.miles the distance from whoever is asking.
macro_rules! columns {
    () => {
        "p.user_id as id, p.name, date_part('year', age(p.birthdate))::int as age, p.gender, p.city,
         round(d.miles)::int as miles, p.bio, p.looking_for, p.platforms, p.pets, p.kids, p.drinking,
         p.theme, p.interested_in,
         array(select id from photos where user_id = p.user_id order by position, id) as photos,
         p.shelf"
    };
}

/// Every profile query starts here, so people who haven't confirmed their email never show up. $1 is who is asking.
macro_rules! profiles {
    ($rest:literal) => {
        concat!(
            "select ",
            columns!(),
            " from profiles p
             join profiles me on me.user_id = $1
             -- Blocks hide people from each other both ways.
             cross join lateral (
                 select created_at from users where id = p.user_id and email_verified_at is not null and suspended_at is null
                   and not exists (select from blocks where (blocker, blocked) in (($1, p.user_id), (p.user_id, $1)))
                 offset 0) u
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
    pets: Option<String>,
    kids: Option<String>,
    drinking: Option<String>,
    theme: String,
    shelf: Shelf,
}

// The website has the same lists in web/src/options.ts.
/// Of each kind, and of all kinds together.
const OF_A_KIND: usize = 5;
const ON_SHELF: usize = 20;
const KINDS: &[&str] = &["games", "movies", "shows", "books", "hobbies", "sports"];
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
    let shelf = Shelf {
        games: titles("games", "game", edit.shelf.games)?,
        movies: titles("movies", "movie", edit.shelf.movies)?,
        shows: titles("TV shows", "TV show", edit.shelf.shows)?,
        books: titles("books", "book", edit.shelf.books)?,
        hobbies: titles("hobbies", "hobby", edit.shelf.hobbies)?,
        sports: titles("sports", "sport", edit.shelf.sports)?,
    };
    let on_shelf = shelf.games.len()
        + shelf.movies.len()
        + shelf.shows.len()
        + shelf.books.len()
        + shelf.hobbies.len()
        + shelf.sports.len();
    if on_shelf > ON_SHELF {
        return Err(Error::invalid(format!(
            "Your shelf has room for {ON_SHELF} things. Take some off first."
        )));
    }

    let mut tx = app.db.begin().await?;
    sqlx::query(
        "update profiles set name = $2, gender = $3, interested_in = $4, looking_for = $5, city = $6, bio = $7,
             platforms = $8, pets = $9, kids = $10, drinking = $11, theme = $12, lat = $13, lon = $14,
             shelf = $15, updated_at = now()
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
    .bind(choice(edit.pets, PETS)?)
    .bind(choice(edit.kids, KIDS)?)
    .bind(choice(edit.drinking, DRINKING)?)
    // The website shows its default for a name it doesn't know, so a theme can be dropped later.
    .bind(text::line("theme", &edit.theme, 40)?)
    .bind(city.lat)
    .bind(city.lon)
    .bind(Jsonb(shelf))
    .execute(&mut *tx)
    .await?;
    // What search looks for words in.
    sqlx::query("update profiles set words = profile_words($1) where user_id = $1")
        .bind(me)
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
fn titles(label: &str, one: &str, list: Vec<String>) -> Result<Vec<String>> {
    let mut kept: Vec<String> = vec![];
    for title in list.iter().take(50) {
        let title = text::line(one, title, 26)?;
        if !title.is_empty()
            && !kept
                .iter()
                .any(|k| k.to_lowercase() == title.to_lowercase())
        {
            kept.push(title);
        }
    }
    if kept.len() > OF_A_KIND {
        return Err(Error::invalid(format!(
            "You can pick up to {OF_A_KIND} {label}."
        )));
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

/// Where someone is on your Messages page.
#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Messages {
    Inbox,
    Requests,
    /// Nobody has written yet. Not someone whose request you declined: that can't be picked up again.
    None,
}

/// Everything is optional, and people have to match all of it.
#[derive(Deserialize)]
pub struct Search {
    /// Every word has to be somewhere in their name, city or shelf.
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
    /// All of these on their shelf, each with its kind: "movies:Dune".
    #[serde(default)]
    shelf: Vec<String>,
    messages: Option<Messages>,
    /// How many people to skip.
    #[serde(default)]
    from: u32,
}

#[derive(Serialize)]
pub struct Found {
    /// How many people match, counted up to `COUNT_UP_TO`. Always more than have been sent so far if there are more.
    total: i64,
    people: Vec<Profile>,
}

/// Counting everyone who matches takes as long as finding them all. Past this the website shows "100+": counting to
/// 1,000 was 40% of the database's work at 100,000 members.
const COUNT_UP_TO: i64 = 101;

const PAGE: u32 = 24;

/// Nobody looks through more people than this, and skipping many is slow: at 100,000 members, 1,000 took 20 ms and
/// 50,000 a second. The website has the same number.
const UP_TO: u32 = 1000;

/// Up to about how many profiles holding a search's words are fetched and sorted by distance, rather than walking
/// outward until enough turn up. Walking wins when they're common; fetching when they're rare or far away.
const FEW_HOLD_WORDS: i64 = 5000;

/// What a search asks for, ready to go into SQL.
struct Asked<'a> {
    me: Uuid,
    demo: bool,
    /// Where the one searching lives, if their profile says.
    here: Option<(f64, f64)>,
    search: &'a Search,
    /// What has to be on their shelf, as JSON like `profiles.shelf`.
    shelf: Option<String>,
    /// The words, and the titles above, as `like` patterns.
    patterns: Vec<String>,
    /// So many profiles hold the words that finding them all through the word index is slower than reading people
    /// until there are enough.
    common_words: bool,
}

/// Who a search finds, with p as their profile, u their account and d.miles the distance. Only the filters in use go
/// in: Postgres plans each search for exactly what it asks, where "skip this filter if empty" kept misleading its
/// estimates into reading everyone.
fn push_matches(sql: &mut QueryBuilder<Postgres>, asked: &Asked) {
    let me = asked.me;
    sql.push(
        " from profiles p
          join users u on u.id = p.user_id and u.email_verified_at is not null and u.suspended_at is null ",
    );
    match asked.here {
        Some((lat, lon)) => {
            sql.push("cross join lateral (select miles_between(")
                .push_bind(lat)
                .push(", ")
                .push_bind(lon)
                .push(", p.lat, p.lon) as miles) d ");
        }
        None => {
            sql.push("cross join lateral (select null::float8 as miles) d ");
        }
    }
    // A profile without a city or a goal isn't finished, so it isn't shown yet. Blocks hide people from each other
    // both ways: looked up once, not for each person.
    sql.push("where p.city <> '' and p.looking_for <> '{}' and p.user_id <> ")
        .push_bind(me)
        .push(" and p.user_id not in (select blocked from blocks where blocker = ")
        .push_bind(me)
        .push(" union all select blocker from blocks where blocked = ")
        .push_bind(me)
        .push(") ");
    // Visitors to the demo don't see each other.
    if asked.demo {
        sql.push("and u.email like '%@sample.invalid' ");
    }
    let search = asked.search;
    if let Some(miles) = search.miles {
        match asked.here {
            Some((lat, lon)) => {
                // From miles to the straight line through a sphere of radius 1, plus a little for the hair each
                // member is moved by in `member_point`, so 0 miles still finds your own city. The index finds who
                // is in a box that wide around you without looking at anyone else.
                let reach = 2.0 * (f64::from(miles.max(0)) / (2.0 * 3959.0)).sin() + 1e-6;
                sql.push("and d.miles <= ")
                    .push_bind(miles)
                    .push(" and p.place <@ cube_enlarge(place_point(")
                    .push_bind(lat)
                    .push(", ")
                    .push_bind(lon)
                    .push("), ")
                    .push_bind(reach)
                    .push(", 4) ");
            }
            // Without a city of your own nobody has a distance.
            None => {
                sql.push("and false ");
            }
        }
    }
    if !search.gender.is_empty() {
        sql.push("and p.gender = any(")
            .push_bind(search.gender.clone())
            .push(") ");
    }
    if let Some(youngest) = search.youngest {
        sql.push("and date_part('year', age(p.birthdate)) >= ")
            .push_bind(youngest)
            .push(" ");
    }
    if let Some(oldest) = search.oldest {
        sql.push("and date_part('year', age(p.birthdate)) <= ")
            .push_bind(oldest)
            .push(" ");
    }
    if let Some(platform) = &search.platform {
        sql.push("and ")
            .push_bind(platform.clone())
            .push(" = any(p.platforms) ");
    }
    if let Some(goal) = &search.goal {
        sql.push("and ")
            .push_bind(goal.clone())
            .push(" = any(p.looking_for) ");
    }
    if let Some(messages) = search.messages {
        sql.push(match messages {
            Messages::None => "and p.user_id not in ",
            _ => "and p.user_id in ",
        })
        .push("(select case when a = ")
        .push_bind(me)
        .push(" then b else a end from conversations where ")
        .push_bind(me)
        .push(" in (a, b) ");
        match messages {
            Messages::Inbox => sql
                .push("and (started_by = ")
                .push_bind(me)
                .push(" or replied_at is not null)) "),
            Messages::Requests => sql
                .push("and started_by <> ")
                .push_bind(me)
                .push(" and replied_at is null and declined_at is null) "),
            Messages::None => sql.push(") "),
        };
    }
    // One plain `like` a word: Postgres's trigram index can find the profiles holding it. When many hold them, a `case`
    // hides that index. It also makes Postgres expect half of everyone: left to its own guesses it expected nobody to
    // hold two popular words, and then read every profile instead of walking outward until a page was full.
    if !asked.patterns.is_empty() {
        sql.push(if asked.common_words {
            "and case when true "
        } else {
            ""
        });
        for pattern in &asked.patterns {
            sql.push("and p.words like ")
                .push_bind(pattern.clone())
                .push(" ");
        }
        if let Some(shelf) = &asked.shelf {
            sql.push("and lower(p.shelf::text)::jsonb @> lower(")
                .push_bind(shelf.clone())
                .push(")::jsonb ");
        }
        sql.push(if asked.common_words {
            "then true else false end "
        } else {
            ""
        });
    }
}

/// Postgres's own estimate of how many profiles hold these words, from its statistics: a fraction of a millisecond,
/// where counting them took 20 on the server. Often off by half, which only costs time: both ways of searching find the
/// same people.
async fn about_how_many(app: &App, patterns: &[String]) -> Result<i64> {
    let mut sql =
        QueryBuilder::<Postgres>::new("explain (format json) select from profiles p where true ");
    for pattern in patterns {
        sql.push("and p.words like ").push_bind(pattern).push(" ");
    }
    let Jsonb(plan): Jsonb<serde_json::Value> = sql.build_query_scalar().fetch_one(&app.db).await?;
    Ok(plan[0]["Plan"]["Plan Rows"].as_i64().unwrap_or(0))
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
    if search.from >= UP_TO {
        return Err(Error::invalid("Add a filter to see other people."));
    }
    let q = search.q.replace('’', "'");
    let mut words: Vec<String> = q.split_whitespace().take(10).map(String::from).collect();
    // Titles are in `profiles.words` too, so they're looked for like words, which is fast. That also finds "Dune" the
    // book when asked for the movie, and "Catan" in "Catan Junior", so the shelf itself is checked after.
    let mut kinds = BTreeMap::<&str, Vec<&str>>::new();
    for item in search.shelf.iter().take(ON_SHELF) {
        let (kind, title) = item
            .split_once(':')
            .filter(|(kind, _)| KINDS.contains(kind))
            .ok_or_else(not_listed)?;
        kinds.entry(kind).or_default().push(title);
        words.push(title.into());
    }
    let shelf = (!kinds.is_empty()).then(|| serde_json::json!(kinds).to_string());
    let here: Option<(Option<f64>, Option<f64>)> =
        sqlx::query_as("select lat, lon from profiles where user_id = $1")
            .bind(me)
            .fetch_optional(&app.db)
            .await?;
    // Each word as a pattern for `like`, lowercase and without accents like `profiles.words`.
    let patterns: Vec<String> = if words.is_empty() {
        vec![]
    } else {
        sqlx::query_scalar(
            r"select '%' || replace(replace(replace(unaccent(lower(w)), '\', '\\'), '%', '\%'), '_', '\_') || '%'
              from unnest($1::text[]) w",
        )
        .bind(&words)
        .fetch_all(&app.db)
        .await?
    };
    // Postgres can find people by distance or by a word, and with words it sometimes guessed wrong. Walking outward
    // from Boston for "chicago" read most of the country before reaching anyone. So: if few profiles hold the words,
    // fetch those and sort them; if many do, walking outward soon finds a page of them.
    let common_words =
        !patterns.is_empty() && about_how_many(&app, &patterns).await? > FEW_HOLD_WORDS;
    let fetch_by_words = !patterns.is_empty() && !common_words;
    // The same goes for the few people you have messages with.
    let fetch_first = fetch_by_words
        || search
            .messages
            .is_some_and(|messages| messages != Messages::None);
    let asked = Asked {
        me,
        demo: app.config.demo,
        here: match here {
            Some((Some(lat), Some(lon))) => Some((lat, lon)),
            _ => None,
        },
        search: &search,
        shelf,
        patterns,
        common_words,
    };

    let mut find = QueryBuilder::<Postgres>::new(concat!("select ", columns!()));
    push_matches(&mut find, &asked);
    match asked.here {
        // Walks the index outward from here, and stops once it has a page. "+ 0" hides the index, so Postgres
        // fetches the few profiles that can match instead.
        Some((lat, lon)) => {
            find.push("order by (p.place <-> place_point(")
                .push_bind(lat)
                .push(", ")
                .push_bind(lon)
                .push(if fetch_first { ")) + 0" } else { "))" })
                .push(", p.joined desc, p.user_id ");
        }
        // Without a city of your own there are no distances: the newest members first.
        None => {
            find.push("order by p.joined desc, p.user_id ");
        }
    }
    // One more than a page, to know whether there are more.
    find.push(format!("limit {} offset ", PAGE + 1))
        .push_bind(i64::from(search.from));
    let mut people: Vec<Profile> = find.build_query_as().fetch_all(&app.db).await?;

    let seen = i64::from(search.from) + people.len() as i64;
    people.truncate(PAGE as usize);
    let total = if search.from + PAGE >= UP_TO {
        i64::from(search.from) + people.len() as i64
    } else if people.len() < PAGE as usize || seen >= COUNT_UP_TO {
        seen
    } else {
        let mut count = QueryBuilder::<Postgres>::new("select count(*) from (select 1 ");
        push_matches(&mut count, &asked);
        count.push(format!("limit {COUNT_UP_TO}) x"));
        count.build_query_scalar().fetch_one(&app.db).await?
    };
    Ok(Json(Found { total, people }))
}
