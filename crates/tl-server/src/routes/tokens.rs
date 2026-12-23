use crate::db;
use crate::error::AppError;
use crate::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use tl_core::*;

pub async fn create_token(
    State(state): State<AppState>,
    Json(req): Json<CreateTokenRequest>,
) -> Result<(StatusCode, Json<CreateTokenResponse>), AppError> {
    let created = db::create_api_token(&state.pool, req).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn list_tokens(
    State(state): State<AppState>,
) -> Result<Json<Vec<ApiTokenInfo>>, AppError> {
    let tokens = db::list_api_tokens(&state.pool).await?;
    Ok(Json(tokens))
}

pub async fn revoke_token(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    db::revoke_api_token(&state.pool, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
