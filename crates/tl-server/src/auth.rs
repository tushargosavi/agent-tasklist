use crate::db;
use crate::error::AppError;
use crate::AppState;
use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::Method;
use axum::middleware::Next;
use axum::response::Response;
use subtle::ConstantTimeEq;
use tl_core::TokenScope;

#[derive(Debug, Clone)]
pub struct AuthPrincipal {
    pub scope: TokenScope,
    pub agent_name: Option<String>,
}

pub async fn require_bearer_token(
    State(state): State<AppState>,
    mut req: Request,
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
    let is_bootstrap_admin =
        expected.len() == provided.len() && bool::from(expected.ct_eq(provided));

    let principal = if is_bootstrap_admin {
        AuthPrincipal {
            scope: TokenScope::Admin,
            agent_name: None,
        }
    } else if let Some((scope, agent_name)) = db::authenticate_db_token(&state.pool, token).await? {
        AuthPrincipal { scope, agent_name }
    } else {
        return Err(AppError::Unauthorized("invalid API token".to_string()));
    };

    let path = req.uri().path();
    let is_token_mgmt = path == "/tokens"
        || path.starts_with("/tokens/")
        || path == "/api/v1/tokens"
        || path.starts_with("/api/v1/tokens/");

    if is_token_mgmt && !principal.scope.is_admin() {
        return Err(AppError::Forbidden(
            "admin scope required for token management".to_string(),
        ));
    }

    let is_read_method = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !is_read_method && !principal.scope.can_write() {
        return Err(AppError::Forbidden(
            "read-only token cannot perform write operations".to_string(),
        ));
    }

    req.extensions_mut().insert(principal);
    Ok(next.run(req).await)
}
