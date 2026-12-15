use std::{net::SocketAddr, time::Duration};

use charmed::{App, Config, router};
use tracing::{error, info};

// glibc's allocator keeps freed memory; on a small server that adds up.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,sqlx=warn".into()),
        )
        .init();

    let config = Config::from_env()?;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(10))
        .connect(&config.database_url)
        .await?;
    sqlx::migrate!().run(&pool).await?;

    tokio::fs::create_dir_all(&config.photo_dir).await?;

    let listener = tokio::net::TcpListener::bind(&config.listen).await?;
    info!(
        "listening on {}, site address {}",
        config.listen, config.public_url
    );
    let demo = config.demo;
    let app = App::new(pool, config);

    let cleaner = app.clone();
    tokio::spawn(async move {
        let mut timer = tokio::time::interval(Duration::from_secs(600));
        loop {
            timer.tick().await;
            if let Err(e) = cleaner.clean_up().await {
                error!("cleanup failed: {e:#}");
            }
        }
    });

    // The demo sends no emails.
    if !demo {
        let alerter = app.clone();
        tokio::spawn(async move {
            let mut timer = tokio::time::interval(Duration::from_secs(60));
            loop {
                timer.tick().await;
                if let Err(e) = alerter.send_alerts().await {
                    error!("sending alerts failed: {e:#}");
                }
            }
        });
    }

    axum::serve(
        listener,
        router(app).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown())
    .await?;
    Ok(())
}

async fn shutdown() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .expect("can listen for SIGTERM");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}
