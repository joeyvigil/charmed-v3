//! Emails about things that happened while someone was away: new messages, and new reports for admins.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::{App, Kind, Mail};

/// Conversations someone hasn't been emailed about yet. The newest unread message must be this old, so a quick
/// back-and-forth, or reading it soon, sends nothing.
const QUIET_MINUTES: i32 = 10;

#[derive(sqlx::FromRow)]
struct Waiting {
    conversation: Uuid,
    member: Uuid,
    email: String,
    name: String,
    from_name: String,
    newest: i64,
}

impl App {
    /// Runs every minute. Safe to call at any time.
    pub async fn send_alerts(&self) -> anyhow::Result<()> {
        self.message_alerts().await?;
        self.report_alerts().await
    }

    async fn message_alerts(&self) -> anyhow::Result<()> {
        // Finding who to email is the work here. Once today's alerts are used up, it would find the same people
        // every minute until midnight.
        if !self.mailer.has_room(Kind::Alert).await? {
            return Ok(());
        }
        let waiting: Vec<Waiting> = sqlx::query_as(
            "select c.id as conversation, s.member, u.email, p.name, op.name as from_name,
                    c.last_id as newest
             from conversations c
             cross join lateral (values (c.a, c.b, c.a_read, c.a_alerted), (c.b, c.a, c.b_read, c.b_alerted))
                 s(member, other, seen, alerted)
             join users u on u.id = s.member
             join profiles p on p.user_id = s.member
             join users ou on ou.id = s.other and ou.suspended_at is null
             join profiles op on op.user_id = s.other
             where c.last_at > now() - interval '3 days'
               and s.alerted <= s.seen
               and u.message_emails and u.suspended_at is null and u.email_verified_at is not null
               and (u.messages_alerted_at is null or u.messages_alerted_at < now() - interval '1 hour')
               and (c.declined_at is null or c.started_by = s.member)
               and not exists (select from blocks where (blocker, blocked) in ((s.member, s.other), (s.other, s.member)))
               -- Something unread, which is theirs since sending marks your own as seen, and the newest of it is
               -- old enough. last_at is when the newest message came.
               and c.last_id > s.seen
               and c.last_at <= now() - make_interval(mins => $1)
             order by c.last_at desc",
        )
        .bind(QUIET_MINUTES)
        .fetch_all(&self.db)
        .await?;

        let mut by_member: BTreeMap<Uuid, Vec<Waiting>> = BTreeMap::new();
        for w in waiting {
            by_member.entry(w.member).or_default().push(w);
        }
        for (member, waiting) in by_member {
            // With Charmed open, they see the pink number instead.
            if self.live.is_open(member) {
                continue;
            }
            let first = &waiting[0];
            let names: Vec<&str> = waiting.iter().map(|w| w.from_name.as_str()).collect();
            let who = match names.as_slice() {
                [one] => one.to_string(),
                [one, two] => format!("{one} and {two}"),
                [one, two, three] => format!("{one}, {two} and {three}"),
                [one, two, rest @ ..] => format!("{one}, {two} and {} others", rest.len()),
                [] => unreachable!("grouped from at least one"),
            };
            let link = match waiting.as_slice() {
                [one] => format!("{}/messages/{}", self.config.public_url, one.conversation),
                _ => format!("{}/messages", self.config.public_url),
            };
            let mail = Mail {
                to: first.email.clone(),
                // No names or words from the messages in the subject: it shows on lock screens.
                subject: if waiting.len() == 1 {
                    "New message on Charmed".into()
                } else {
                    "New messages on Charmed".into()
                },
                body: format!(
                    "Hi {},\n\n{who} wrote to you on Charmed.\n\nRead {}: {link}\n\n\
                     You get one email a conversation until you've read it, and at most one an hour.\n\
                     Turn these emails off on your Account page: {}/account",
                    first.name,
                    if waiting.len() == 1 { "it" } else { "them" },
                    self.config.public_url,
                ),
            };
            if !self.mailer.send(mail, Kind::Alert).await? {
                // Today's allowance is used up. They stay waiting for tomorrow.
                return Ok(());
            }
            let mut tx = self.db.begin().await?;
            sqlx::query("update users set messages_alerted_at = now() where id = $1")
                .bind(member)
                .execute(&mut *tx)
                .await?;
            for w in &waiting {
                sqlx::query(
                    "update conversations set a_alerted = case when a = $2 then $3 else a_alerted end,
                                              b_alerted = case when b = $2 then $3 else b_alerted end
                     where id = $1",
                )
                .bind(w.conversation)
                .bind(member)
                .bind(w.newest)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
        }
        Ok(())
    }

    async fn report_alerts(&self) -> anyhow::Result<()> {
        let admins: Vec<(Uuid, String, i64)> = sqlx::query_as(
            "select u.id, u.email, count(r.id)
             from users u
             join reports r on r.closed_at is null and r.created_at > coalesce(u.reports_alerted_at, '-infinity')
             where u.is_admin and u.suspended_at is null and u.email_verified_at is not null
               and (u.reports_alerted_at is null or u.reports_alerted_at < now() - interval '1 hour')
             group by u.id",
        )
        .fetch_all(&self.db)
        .await?;
        for (admin, email, count) in admins {
            let mail = Mail {
                to: email,
                subject: "New reports on Charmed".into(),
                body: format!(
                    "There {} to review: {}/admin\n\nYou get at most one of these emails an hour.",
                    if count == 1 {
                        "is a new report".to_string()
                    } else {
                        format!("are {count} new reports")
                    },
                    self.config.public_url,
                ),
            };
            if !self.mailer.send(mail, Kind::Account).await? {
                return Ok(());
            }
            sqlx::query("update users set reports_alerted_at = now() where id = $1")
                .bind(admin)
                .execute(&self.db)
                .await?;
        }
        Ok(())
    }
}
