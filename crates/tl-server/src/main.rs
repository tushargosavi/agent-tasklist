use anyhow::Context;
use clap::Parser;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;
use tl_server::storage::{AttachmentStorage, DEFAULT_MAX_ATTACHMENT_BYTES};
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

    /// Directory for storing uploaded issue attachment files (defaults to <db-dir>/attachments)
    #[arg(long, env = "TL_ATTACHMENTS_DIR")]
    attachments_dir: Option<PathBuf>,

    /// Maximum allowed size in bytes for a single uploaded attachment (default: 25 MiB)
    #[arg(long, env = "TL_MAX_ATTACHMENT_BYTES", default_value_t = DEFAULT_MAX_ATTACHMENT_BYTES)]
    max_attachment_bytes: u64,

    /// Static Bearer API token (generated randomly if omitted)
    #[arg(long, env = "TL_API_TOKEN")]
    token: Option<String>,

    /// Optional GitHub webhook HMAC secret for POST /webhooks/github
    #[arg(long, env = "TL_GITHUB_WEBHOOK_SECRET")]
    github_secret: Option<String>,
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

    let attachments_dir = args
        .attachments_dir
        .unwrap_or_else(|| AttachmentStorage::default_for_db(&args.db));

    let state = AppState::new(pool, api_token)
        .with_github_secret(args.github_secret)
        .with_attachments_dir(attachments_dir.clone())
        .with_max_attachment_bytes(args.max_attachment_bytes);

    tl_server::routes::webhooks::spawn_webhook_dispatcher(state.clone());

    // Background task to reap expired claim leases every 15s
    let reaper_state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(15));
        loop {
            interval.tick().await;
            match db::reap_expired_claims(&reaper_state.pool).await {
                Ok(reaped) => {
                    for (project_id, issue_id) in reaped {
                        tracing::info!(%issue_id, "reaped expired claim lease");
                        reaper_state.emit(
                            "issue.claim_expired",
                            Some(project_id),
                            Some(issue_id),
                            "claim lease expired and returned to open",
                        );
                    }
                }
                Err(err) => tracing::warn!(error = %err, "failed to reap expired claims"),
            }
        }
    });

    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(args.bind)
        .await
        .with_context(|| format!("failed to bind to {}", args.bind))?;

    tracing::info!(
        bind = %args.bind,
        db = %args.db,
        attachments_dir = %attachments_dir.display(),
        max_attachment_bytes = args.max_attachment_bytes,
        "tl-server listening"
    );
    axum::serve(listener, app).await?;
    Ok(())
}
