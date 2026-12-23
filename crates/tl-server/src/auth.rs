use crate::error::AppError;
use crate::AppState;
use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::Response;
use subtle::ConstantTimeEq;

pub async fn require_bearer_token(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let header = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::Unauthorized("missing Authorization header".to_string()))?;

    let token = header
        .strip_prefix("Bearer ")
        .ok_or_else(|| AppError::Unauthorized("expected 'Bearer <token>'".to_string()))?;

    let expected = state.api_token.as_bytes();
    let provided = token.as_bytes();
    let valid = expected.len() == provided.len() && bool::from(expected.ct_eq(provided));

    if !valid {
        return Err(AppError::Unauthorized("invalid API token".to_string()));
    }

    Ok(next.run(req).await)
}
