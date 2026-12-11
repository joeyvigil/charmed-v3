use std::{env, path::PathBuf};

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
        };
        // For now emails are only written to the log, and they contain login links.
        anyhow::ensure!(
            !config.secure(),
            "real email sending isn't built yet, so this can't run on a public https address"
        );
        Ok(config)
    }

    pub fn secure(&self) -> bool {
        self.public_url.starts_with("https://")
    }
}
