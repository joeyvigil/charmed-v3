use std::{sync::Mutex, time::Duration};

use serde_json::json;
use sqlx::PgPool;
use tracing::{error, info, warn};

use crate::Config;

#[derive(Clone, Debug)]
pub struct Mail {
    pub to: String,
    pub subject: String,
    pub body: String,
}

/// Which emails go first when the day's allowance runs low.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Confirming an address, resetting a password, telling admins about reports. Always sent while any allowance is left.
    Account,
    /// "Someone wrote to you". Stops early, at 70% of the day's allowance, so account emails can still go out.
    Alert,
}

/// Sends through Resend when `RESEND_API_KEY` is set. Without it, as during development, prints emails to the log.
pub struct Mailer {
    db: PgPool,
    resend: Option<Resend>,
    daily_limit: i32,
    /// The latest emails, for the tests. Kept only when printing to the log.
    sent: Mutex<Vec<Mail>>,
}

struct Resend {
    client: reqwest::Client,
    url: String,
    key: String,
    from: String,
    /// Waits before each retry.
    retries: [Duration; 3],
}

impl Mailer {
    pub fn new(db: PgPool, config: &Config) -> Self {
        let resend = config.resend_api_key.clone().map(|key| Resend {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .expect("an HTTP client"),
            url: config.resend_url.clone(),
            key,
            from: config.mail_from.clone(),
            retries: [1, 6, 24].map(|n| config.mail_retry * n),
        });
        Mailer {
            db,
            resend,
            daily_limit: config.mail_daily_limit,
            sent: Mutex::default(),
        }
    }

    fn limit(&self, kind: Kind) -> i32 {
        match kind {
            Kind::Account => self.daily_limit,
            Kind::Alert => self.daily_limit * 7 / 10,
        }
    }

    /// Whether today's allowance has room for this kind of email, so work towards one can be skipped when it hasn't.
    pub async fn has_room(&self, kind: Kind) -> anyhow::Result<bool> {
        let sent: Option<i32> = sqlx::query_scalar(
            "select sent from mail_days where day = (now() at time zone 'utc')::date",
        )
        .fetch_optional(&self.db)
        .await?;
        Ok(sent.unwrap_or(0) < self.limit(kind))
    }

    /// Hands the email over for sending, retrying in the background if Resend doesn't answer. False when today's
    /// allowance for this kind of email is used up, so it wasn't sent.
    pub async fn send(&self, mail: Mail, kind: Kind) -> anyhow::Result<bool> {
        // Made-up people, in the sample data and the walkthrough, use addresses that can never exist. Sending to them
        // would bounce, hurt delivery for everyone else and use up the day's allowance, so they're only printed.
        if self.resend.is_some() && reserved(&mail.to) {
            return Ok(self.print(mail));
        }
        let limit = self.limit(kind);
        // Counted in the database, so a restart doesn't start the day over. The free Resend plan stops at 100 a day.
        let counted = sqlx::query(
            "insert into mail_days as d (day, sent) values ((now() at time zone 'utc')::date, 1)
             on conflict (day) do update set sent = d.sent + 1 where d.sent < $1",
        )
        .bind(limit)
        .execute(&self.db)
        .await?
        .rows_affected();
        if counted == 0 {
            let message = format!(
                "today's email allowance is used up; not sending \"{}\"",
                mail.subject
            );
            if kind == Kind::Account {
                error!("{message}")
            } else {
                warn!("{message}")
            }
            return Ok(false);
        }

        // Without a key, everything is printed, after being counted as if it were sent.
        let Some(resend) = &self.resend else {
            return Ok(self.print(mail));
        };
        let request = resend
            .client
            .post(&resend.url)
            .bearer_auth(&resend.key)
            // Resend sends an email once per key, however often a retry asks.
            .header("Idempotency-Key", uuid::Uuid::new_v4().to_string())
            .json(&json!({ "from": resend.from, "to": [mail.to], "subject": mail.subject, "text": mail.body }));
        let retries = resend.retries;
        tokio::spawn(async move {
            // The log gets the subject only: the address is personal and the body can hold a login link.
            let subject = mail.subject;
            for wait in std::iter::once(Duration::ZERO).chain(retries) {
                tokio::time::sleep(wait).await;
                let Some(attempt) = request.try_clone() else {
                    break;
                };
                match attempt.send().await {
                    Ok(res) if res.status().is_success() => {
                        info!("email sent: {subject}");
                        return;
                    }
                    Ok(res) => {
                        let status = res.status();
                        let answer = res.text().await.unwrap_or_default();
                        // Over the quota, a bad address or a bad key: trying again won't help.
                        let again = status.is_server_error()
                            || (status.as_u16() == 429 && !answer.contains("quota"))
                            || (status.as_u16() == 409 && answer.contains("concurrent"));
                        warn!("Resend refused \"{subject}\": {status} {answer}");
                        if !again {
                            break;
                        }
                    }
                    Err(e) => warn!("couldn't reach Resend for \"{subject}\": {e}"),
                }
            }
            error!("gave up sending \"{subject}\"");
        });
        Ok(true)
    }

    fn print(&self, mail: Mail) -> bool {
        info!("email to {}: {}\n\n{}\n", mail.to, mail.subject, mail.body);
        let mut sent = self.sent.lock().unwrap();
        if sent.len() == 50 {
            sent.remove(0);
        }
        sent.push(mail);
        true
    }

    pub fn sent(&self) -> Vec<Mail> {
        self.sent.lock().unwrap().clone()
    }
}

/// Domains set aside for examples and tests (RFC 2606 and RFC 6761): no one can have an address there.
fn reserved(address: &str) -> bool {
    let domain = address
        .rsplit_once('@')
        .map_or("", |(_, d)| d)
        .to_ascii_lowercase();
    ["example.com", "example.net", "example.org"].contains(&domain.as_str())
        || [".invalid", ".test", ".example", ".localhost"]
            .iter()
            .any(|end| domain.ends_with(end))
        || ["invalid", "test", "example", "localhost"].contains(&domain.as_str())
}

#[cfg(test)]
mod tests {
    use super::reserved;

    #[test]
    fn knows_made_up_addresses() {
        for made_up in [
            "sam@example.com",
            "priya@sample.invalid",
            "a@site.test",
            "b@EXAMPLE.ORG",
            "c@localhost",
        ] {
            assert!(reserved(made_up), "{made_up}");
        }
        for real in [
            "sam@charmed.lol",
            "joey@charmed.lol",
            "x@example.com.au",
            "y@notexample.com",
        ] {
            assert!(!reserved(real), "{real}");
        }
    }
}
