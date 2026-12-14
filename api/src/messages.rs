//! Conversations between two members. Someone's first message goes to the other person's Requests until they reply.

use std::time::Duration;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
// The SQL built with format! below only joins constants written here.
use sqlx::{AssertSqlSafe, FromRow};
use uuid::Uuid;

use crate::{
    App,
    auth::{Input, Member},
    error::{Error, Result},
    live::Event,
    text,
};

/// New conversations someone can start in a day, as in v1.
const NEW_A_DAY: i64 = 15;
/// Messages someone can send before the other person replies.
const BEFORE_A_REPLY: i64 = 3;

#[derive(Serialize, Deserialize, FromRow, Clone)]
pub struct Message {
    id: i64,
    mine: bool,
    body: String,
    photo: Option<Uuid>,
    at: DateTime<Utc>,
}

/// How the newest message in a conversation starts, for the list of conversations.
#[derive(Serialize, Deserialize)]
pub struct Preview {
    mine: bool,
    /// Up to 200 characters.
    body: String,
    at: DateTime<Utc>,
}

#[derive(Serialize, FromRow)]
pub struct Person {
    id: Uuid,
    name: String,
    age: i32,
    theme: String,
    photo: Option<Uuid>,
}

#[derive(Serialize, FromRow)]
pub struct Conversation {
    #[sqlx(flatten)]
    #[serde(flatten)]
    person: Person,
    #[sqlx(flatten)]
    #[serde(flatten)]
    state: Standing,
    last: Option<sqlx::types::Json<Preview>>,
    /// The newest message is past what you've seen. Sending marks your own as seen, so it's theirs.
    unread: bool,
}

/// Where a conversation stands for the member asking.
#[derive(Serialize, FromRow, Default)]
pub struct Standing {
    /// They wrote first and you haven't replied: it's in your Requests.
    request: bool,
    /// You wrote first and they haven't replied.
    waiting: bool,
    /// They declined your request.
    ended: bool,
}

/// The conversations $1 can see, with the other person as `o`: not declined by $1, and nobody blocked.
macro_rules! visible {
    ($rest:literal) => {
        concat!(
            "from conversations c
             cross join lateral (select case when c.a = $1 then c.b else c.a end as id,
                                        case when c.a = $1 then c.a_read else c.b_read end as seen) o
             join profiles p on p.user_id = o.id
             join users ou on ou.id = o.id and ou.suspended_at is null
             where $1 in (c.a, c.b)
               and (c.declined_at is null or c.started_by = $1)
               and not exists (select from blocks where (blocker, blocked) in (($1, o.id), (o.id, $1))) ",
            $rest
        )
    };
}

const STATE: &str = "c.started_by <> $1 and c.replied_at is null as request,
                     c.started_by = $1 and c.replied_at is null and c.declined_at is null as waiting,
                     c.declined_at is not null as ended";

pub async fn conversations(
    State(app): State<App>,
    Member(me): Member,
) -> Result<Json<Vec<Conversation>>> {
    let sql = format!(
        "select o.id, p.name, date_part('year', age(p.birthdate))::int as age, p.theme,
                (select id from photos where user_id = o.id order by position, id limit 1) as photo,
                {STATE},
                case when c.last_id > 0 then jsonb_build_object('mine', c.last_sender = $1, 'body', c.last_preview,
                                                                'at', c.last_at) end as last,
                c.last_id > o.seen as unread
         {}",
        visible!("order by c.last_at desc limit 200")
    );
    Ok(Json(
        sqlx::query_as(AssertSqlSafe(sql))
            .bind(me)
            .fetch_all(&app.db)
            .await?,
    ))
}

/// How many conversations have something you haven't read, for the number next to Messages.
pub async fn unread(State(app): State<App>, Member(me): Member) -> Result<Json<i64>> {
    let count: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
        "select count(*) {}",
        visible!("and c.last_id > o.seen")
    )))
    .bind(me)
    .fetch_one(&app.db)
    .await?;
    Ok(Json(count))
}

#[derive(Deserialize)]
pub struct Older {
    before: Option<i64>,
}

#[derive(Serialize)]
pub struct Thread {
    #[serde(flatten)]
    state: Standing,
    /// Oldest first.
    messages: Vec<Message>,
    /// There are older messages than these.
    more: bool,
}

const PAGE: i64 = 60;

/// The conversation with someone, newest messages last. Opening it marks them as read.
pub async fn thread(
    State(app): State<App>,
    Member(me): Member,
    Path(person): Path<Uuid>,
    Query(older): Query<Older>,
) -> Result<Json<Thread>> {
    visible_person(&app, me, person).await?;
    let found: Option<(Uuid, Standing)> = find(&app, me, person).await?;
    let Some((id, state)) = found else {
        return Ok(Json(Thread {
            state: Standing::default(),
            messages: vec![],
            more: false,
        }));
    };
    let mut messages: Vec<Message> = sqlx::query_as(
        "select id, sender = $2 as mine, body, photo, created_at as at from messages
         where conversation = $1 and id < coalesce($3, 9223372036854775807) order by id desc limit $4",
    )
    .bind(id)
    .bind(me)
    .bind(older.before)
    .bind(PAGE + 1)
    .fetch_all(&app.db)
    .await?;
    let more = messages.len() as i64 > PAGE;
    messages.truncate(PAGE as usize);
    messages.reverse();
    if let (None, Some(newest)) = (older.before, messages.last()) {
        sqlx::query(
            // Only when there's something new: an update writes to the disk even when nothing changes.
            "update conversations set a_read = case when a = $2 then greatest(a_read, $3) else a_read end,
                                      b_read = case when b = $2 then greatest(b_read, $3) else b_read end
             where id = $1 and case when a = $2 then a_read else b_read end < $3",
        )
        .bind(id)
        .bind(me)
        .bind(newest.id)
        .execute(&app.db)
        .await?;
    }
    Ok(Json(Thread {
        state,
        messages,
        more,
    }))
}

async fn find(app: &App, me: Uuid, person: Uuid) -> Result<Option<(Uuid, Standing)>> {
    let sql = format!("select c.id, {STATE} {}", visible!("and o.id = $2"));
    let row: Option<(Uuid, bool, bool, bool)> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(me)
        .bind(person)
        .fetch_optional(&app.db)
        .await?;
    Ok(row.map(|(id, request, waiting, ended)| {
        (
            id,
            Standing {
                request,
                waiting,
                ended,
            },
        )
    }))
}

/// Someone you can write to: a confirmed member with a finished profile, and no block either way.
async fn visible_person(app: &App, me: Uuid, person: Uuid) -> Result<String> {
    sqlx::query_scalar(
        "select p.name from profiles p
         join users u on u.id = p.user_id and u.email_verified_at is not null and u.suspended_at is null
         where p.user_id = $2 and p.user_id <> $1 and p.city <> ''
           and not exists (select from blocks where (blocker, blocked) in (($1, $2), ($2, $1)))",
    )
    .bind(me)
    .bind(person)
    .fetch_optional(&app.db)
    .await?
    .ok_or(Error::NotFound)
}

#[derive(Deserialize)]
pub struct Draft {
    body: String,
    #[serde(default)]
    photo: Option<Uuid>,
}

pub async fn send(
    State(app): State<App>,
    Member(me): Member,
    Path(person): Path<Uuid>,
    Input(draft): Input<Draft>,
) -> Result<(StatusCode, Json<Message>)> {
    app.limits
        .check(format!("message:{me}"), 30, Duration::from_secs(60))?;
    let name = visible_person(&app, me, person).await?;
    let body = text::paragraphs("message", &draft.body, 2000)?;
    if body.is_empty() {
        return Err(Error::invalid("Write something first."));
    }

    let mut tx = app.db.begin().await?;
    // One message at a time per sender, so the daily limit can't be dodged by sending many at once.
    sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(me)
        .execute(&mut *tx)
        .await?;
    let finished: bool = sqlx::query_scalar("select city <> '' from profiles where user_id = $1")
        .bind(me)
        .fetch_one(&mut *tx)
        .await?;
    if !finished {
        return Err(Error::invalid(
            "Finish your profile first, so they can see who's writing.",
        ));
    }
    if let Some(photo) = draft.photo {
        let theirs: bool =
            sqlx::query_scalar("select exists (select from photos where id = $1 and user_id = $2)")
                .bind(photo)
                .bind(person)
                .fetch_one(&mut *tx)
                .await?;
        if !theirs {
            return Err(Error::invalid("That photo isn't on their profile anymore."));
        }
    }

    let found: Option<(Uuid, Uuid, bool, bool, i64)> = sqlx::query_as(
        "select id, started_by, replied_at is not null, declined_at is not null,
                -- Only needed before a reply, when there are at most 3.
                case when replied_at is null then (select count(*) from messages where conversation = c.id and sender = $1) else 0 end
         from conversations c where a = least($1, $2) and b = greatest($1, $2)",
    )
    .bind(me)
    .bind(person)
    .fetch_optional(&mut *tx)
    .await?;
    let id = match found {
        Some((_, _, _, true, _)) => return Err(Error::invalid("This conversation has ended.")),
        Some((id, starter, false, _, sent)) if starter == me => {
            if sent >= BEFORE_A_REPLY {
                return Err(Error::invalid(format!(
                    "Wait for {name} to reply before you send more."
                )));
            }
            id
        }
        Some((id, _, replied, _, _)) => {
            if !replied {
                sqlx::query("update conversations set replied_at = now() where id = $1")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
            id
        }
        None => {
            let started: i64 = sqlx::query_scalar(
                "select count(*) from conversations where started_by = $1 and created_at > now() - interval '1 day'",
            )
            .bind(me)
            .fetch_one(&mut *tx)
            .await?;
            if started >= NEW_A_DAY {
                return Err(Error::invalid(format!(
                    "You've started {NEW_A_DAY} new conversations today. You can start more tomorrow."
                )));
            }
            sqlx::query_scalar(
                "insert into conversations (a, b, started_by) values (least($1, $2), greatest($1, $2), $1) returning id",
            )
            .bind(me)
            .bind(person)
            .fetch_one(&mut *tx)
            .await?
        }
    };
    let message: Message = sqlx::query_as(
        "insert into messages (conversation, sender, body, photo) values ($1, $2, $3, $4)
         returning id, true as mine, body, photo, created_at as at",
    )
    .bind(id)
    .bind(me)
    .bind(body)
    .bind(draft.photo)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "update conversations set last_at = now(), last_id = $3, last_sender = $2, last_preview = left($4, 200),
             a_read = case when a = $2 then $3 else a_read end, b_read = case when b = $2 then $3 else b_read end
         where id = $1",
    )
    .bind(id)
    .bind(me)
    .bind(message.id)
    .bind(&message.body)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    app.live.tell(
        me,
        &Event::Message {
            with: person,
            message: &message,
        },
    );
    let theirs = Message {
        mine: false,
        ..message.clone()
    };
    app.live.tell(
        person,
        &Event::Message {
            with: me,
            message: &theirs,
        },
    );
    Ok((StatusCode::CREATED, Json(message)))
}

/// Removes a request from your Requests. Whoever sent it sees that the conversation has ended.
pub async fn decline(
    State(app): State<App>,
    Member(me): Member,
    Path(person): Path<Uuid>,
) -> Result<StatusCode> {
    let done = sqlx::query(
        "update conversations set declined_at = now()
         where a = least($1, $2) and b = greatest($1, $2) and started_by = $2
           and replied_at is null and declined_at is null",
    )
    .bind(me)
    .bind(person)
    .execute(&app.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    changed(&app, [me, person]);
    Ok(StatusCode::NO_CONTENT)
}

fn changed(app: &App, people: [Uuid; 2]) {
    for p in people {
        app.live.tell::<()>(p, &Event::Changed);
    }
}

/// Hides you both from each other everywhere: search, profiles and messages.
pub async fn block(
    State(app): State<App>,
    Member(me): Member,
    Path(person): Path<Uuid>,
) -> Result<StatusCode> {
    if person == me {
        return Err(Error::NotFound);
    }
    sqlx::query(
        "insert into blocks (blocker, blocked) select $1, user_id from profiles where user_id = $2
         on conflict do nothing",
    )
    .bind(me)
    .bind(person)
    .execute(&app.db)
    .await?;
    changed(&app, [me, person]);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Report {
    reason: String,
    #[serde(default)]
    note: String,
}

const REASONS: &[&str] = &[
    "Fake profile",
    "Unwanted messages",
    "Offensive photo or text",
    "Seems under 18",
    "Something else",
];

/// The person reported never finds out who reported them.
pub async fn report(
    State(app): State<App>,
    Member(me): Member,
    Path(person): Path<Uuid>,
    Input(report): Input<Report>,
) -> Result<StatusCode> {
    app.limits.check(
        format!("report:{me}"),
        20,
        Duration::from_secs(24 * 60 * 60),
    )?;
    if person == me || !REASONS.contains(&report.reason.as_str()) {
        return Err(Error::invalid("Pick what's wrong."));
    }
    // The note may quote what they wrote, so it isn't run through the word filter.
    let note: String = report.note.trim().chars().take(1000).collect();
    let done = sqlx::query(
        "insert into reports (reporter, reported, reason, note) select $1, user_id, $3, $4 from profiles where user_id = $2",
    )
    .bind(me)
    .bind(person)
    .bind(report.reason)
    .bind(note)
    .execute(&app.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    tracing::info!("new report waiting for review");
    Ok(StatusCode::NO_CONTENT)
}
