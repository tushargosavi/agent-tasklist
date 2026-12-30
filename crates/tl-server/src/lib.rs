pub mod auth;
pub mod db;
pub mod error;
pub mod routes;
pub mod storage;
pub mod ui;

use crate::storage::{AttachmentStorage, DEFAULT_MAX_ATTACHMENT_BYTES};
use axum::routing::get;
use axum::{middleware, Json, Router};
use chrono::Utc;
use sqlx::SqlitePool;
use std::path::PathBuf;
use std::sync::Arc;
use tl_core::{HealthResponse, TaskEvent};
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub api_token: Arc<String>,
    pub events: broadcast::Sender<TaskEvent>,
    pub github_webhook_secret: Option<Arc<String>>,
    pub attachments: AttachmentStorage,
}

impl AppState {
    pub fn new(pool: SqlitePool, api_token: impl Into<String>) -> Self {
        let (events, _) = broadcast::channel(256);
        let default_dir = AttachmentStorage::default_for_db(":memory:");
        Self {
            pool,
            api_token: Arc::new(api_token.into()),
            events,
            github_webhook_secret: None,
            attachments: AttachmentStorage::new(default_dir, DEFAULT_MAX_ATTACHMENT_BYTES),
        }
    }

    pub fn with_attachments_dir(mut self, dir: PathBuf) -> Self {
        self.attachments.root = dir;
        self
    }

    pub fn with_max_attachment_bytes(mut self, max_bytes: u64) -> Self {
        self.attachments.max_bytes = max_bytes;
        self
    }

    pub fn with_github_secret(mut self, secret: Option<String>) -> Self {
        self.github_webhook_secret = secret
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(Arc::new);
        self
    }

    pub fn emit(
        &self,
        event_type: impl Into<String>,
        project_id: Option<String>,
        issue_id: Option<String>,
        summary: impl Into<String>,
    ) {
        let _ = self.events.send(TaskEvent {
            event_type: event_type.into(),
            project_id,
            issue_id,
            summary: summary.into(),
            timestamp: Utc::now(),
        });
    }
}

pub fn build_router(state: AppState) -> Router {
    let api_routes = routes::api_router()
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_bearer_token,
        ));

    Router::new()
        .merge(ui::ui_router())
        .route("/health", get(health))
        .route(
            "/webhooks/github",
            axum::routing::post(routes::webhooks::github_webhook),
        )
        .nest("/api/v1", api_routes)
        .with_state(state)
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}
