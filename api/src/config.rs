use std::{env, path::PathBuf, time::Duration};

pub struct Config {
    pub database_url: String,
    pub listen: String,
    /// The address people type in. Used for links in emails.
    pub public_url: String,
    pub web_dir: PathBuf,
    /// Where photos are kept.
    pub photo_dir: PathBuf,
    /// Set only behind our own proxy: it makes us believe the X-Forwarded-For header.
    pub trust_proxy: bool,
    /// The site visitors can try without an account. See demo.rs.
    pub demo: bool,
    /// Without one, emails are only printed to the log. Never printed or logged itself.
    pub resend_api_key: Option<String>,
    pub resend_url: String,
    /// Who emails come from. The domain must be verified in Resend.
    pub mail_from: String,
    /// Emails a day before Charmed stops sending. The free Resend plan allows 100.
    pub mail_daily_limit: i32,
    /// The first wait before retrying an email Resend didn't take. Later waits are 6 and 24 times longer.
    pub mail_retry: Duration,
}

impl Config {
    /// The defaults suit development on your own computer.
    pub fn from_env() -> anyhow::Result<Self> {
        let var = |name: &str, default: &str| env::var(name).unwrap_or_else(|_| default.into());
        let config = Config {
            database_url: var(
                "DATABASE_URL",
                "postgres://charmed:charmed@127.0.0.1:5433/charmed_dev",
            ),
            listen: var("LISTEN", "127.0.0.1:8100"),
            public_url: var("PUBLIC_URL", "http://localhost:5173")
                .trim_end_matches('/')
                .into(),
            web_dir: var("WEB_DIR", "../web/dist").into(),
            photo_dir: var("PHOTO_DIR", "../data/photos").into(),
            trust_proxy: var("TRUST_PROXY", "false") == "true",
            demo: var("DEMO", "false") == "true",
            resend_api_key: env::var("RESEND_API_KEY")
                .ok()
                .filter(|key| !key.is_empty()),
            resend_url: var("RESEND_URL", "https://api.resend.com/emails"),
            mail_from: var("MAIL_FROM", "Charmed <support@charmed.lol>"),
            mail_daily_limit: var("MAIL_DAILY_LIMIT", "100").parse()?,
            mail_retry: Duration::from_secs(5),
        };
        // Without Resend, emails are only written to the log, and they contain login links. The demo sends none.
        anyhow::ensure!(
            !config.secure() || config.demo || config.resend_api_key.is_some(),
            "set RESEND_API_KEY: on a public https address emails must really be sent"
        );
        Ok(config)
    }

    pub fn secure(&self) -> bool {
        self.public_url.starts_with("https://")
    }
}
