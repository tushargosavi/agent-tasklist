use anyhow::Context;
use clap::Parser;
use std::net::SocketAddr;
use std::sync::Arc;
use tl_server::{build_router, db, AppState};
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

#[derive(Debug, Parser)]
#[command(name = "tl-server", version, about = "Tasklist REST API server")]
struct Args {
    /// Address and port to bind to
    #[arg(long, env = "TL_BIND", default_value = "127.0.0.1:8080")]
    bind: SocketAddr,

    /// Path to SQLite database file
    #[arg(long, env = "TL_DB", default_value = "tasklist.db")]
    db: String,

    /// Static Bearer API token (generated randomly if omitted)
    #[arg(long, env = "TL_API_TOKEN")]
    token: Option<String>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();

    let (api_token, generated) = match args.token {
        Some(t) if !t.trim().is_empty() => (t, false),
        _ => (format!("tl_{}", Uuid::new_v4().simple()), true),
    };

    if generated {
        eprintln!(
            "No --token / TL_API_TOKEN provided. Generated ephemeral API token: {}",
            api_token
        );
    }

    let pool = db::init_pool(&args.db)
        .await
        .with_context(|| format!("failed to initialize database at {}", args.db))?;

    let state = AppState {
        pool,
        api_token: Arc::new(api_token),
    };

    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(args.bind)
        .await
        .with_context(|| format!("failed to bind to {}", args.bind))?;

    tracing::info!(bind = %args.bind, db = %args.db, "tl-server listening");
    axum::serve(listener, app).await?;
    Ok(())
}
