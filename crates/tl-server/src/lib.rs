pub mod auth;
pub mod db;
pub mod error;
pub mod routes;
pub mod ui;

use axum::routing::get;
use axum::{middleware, Json, Router};
use chrono::Utc;
use sqlx::SqlitePool;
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
}

impl AppState {
    pub fn new(pool: SqlitePool, api_token: impl Into<String>) -> Self {
        let (events, _) = broadcast::channel(256);
        Self {
            pool,
            api_token: Arc::new(api_token.into()),
            events,
        }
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
