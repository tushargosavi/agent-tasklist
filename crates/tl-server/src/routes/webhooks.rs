use crate::db;
use crate::error::AppError;
use crate::AppState;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;
use subtle::ConstantTimeEq;
use tl_core::*;

pub async fn create_webhook(
    State(state): State<AppState>,
    Json(req): Json<CreateWebhookRequest>,
) -> Result<(StatusCode, Json<WebhookInfo>), AppError> {
    let info = db::create_webhook(&state.pool, req).await?;
    Ok((StatusCode::CREATED, Json(info)))
}

pub async fn list_webhooks(
    State(state): State<AppState>,
) -> Result<Json<Vec<WebhookInfo>>, AppError> {
    let list = db::list_webhooks(&state.pool).await?;
    Ok(Json(list))
}

pub async fn delete_webhook(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    db::delete_webhook(&state.pool, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct GitHubPrPayload {
    action: String,
    pull_request: GitHubPr,
}

#[derive(Debug, Deserialize)]
struct GitHubPr {
    number: u64,
    html_url: Option<String>,
    #[serde(default)]
    merged: bool,
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let digest = Sha256::digest(key);
        k[..32].copy_from_slice(&digest);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

pub async fn github_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<serde_json::Value>, AppError> {
    if let Some(ref secret) = state.github_webhook_secret {
        let sig_hdr = headers
            .get("x-hub-signature-256")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("sha256="))
            .ok_or_else(|| AppError::Unauthorized("missing X-Hub-Signature-256".to_string()))?;
        let expected = hex::encode(hmac_sha256(secret.as_bytes(), &body));
        let ok = expected.len() == sig_hdr.len()
            && bool::from(expected.as_bytes().ct_eq(sig_hdr.as_bytes()));
        if !ok {
            return Err(AppError::Unauthorized("invalid GitHub webhook signature".to_string()));
        }
    }

    let event = headers
        .get("x-github-event")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("pull_request");

    if event != "pull_request" {
        return Ok(Json(serde_json::json!({ "ignored": event })));
    }

    let payload: GitHubPrPayload = serde_json::from_slice(&body)
        .map_err(|e| AppError::BadRequest(format!("invalid GitHub PR payload: {}", e)))?;

    let pr_num = payload.pull_request.number;
    let pr_url = payload.pull_request.html_url.as_deref();
    let issues = db::find_issues_by_pr(&state.pool, pr_num, pr_url).await?;

    let mut matched = Vec::new();
    for issue in issues {
        let (next_state, log_msg) = match payload.action.as_str() {
            "opened" | "reopened" | "ready_for_review" => {
                let s = if matches!(issue.state, IssueState::Open | IssueState::Processing) {
                    Some(IssueState::Review)
                } else {
                    None
                };
                (s, format!("GitHub PR #{} {}", pr_num, payload.action))
            }
            "closed" if payload.pull_request.merged => (
                Some(IssueState::Done),
                format!("GitHub PR #{} merged", pr_num),
            ),
            "closed" => (
                None,
                format!("GitHub PR #{} closed without merge", pr_num),
            ),
            _ => continue,
        };

        let updated = db::update_issue(
            &state.pool,
            &issue.id,
            UpdateIssueRequest {
                state: next_state,
                pr_url: payload.pull_request.html_url.clone().map(Some),
                ..Default::default()
            },
        )
        .await?;

        let _ = db::add_log(
            &state.pool,
            &issue.id,
            AddLogRequest {
                author: "github".to_string(),
                message: log_msg.clone(),
            },
        )
        .await;

        state.emit(
            "issue.updated",
            Some(updated.issue.project_id.clone()),
            Some(updated.issue.id.clone()),
            log_msg,
        );
        matched.push(updated.issue.id);
    }

    Ok(Json(serde_json::json!({
        "action": payload.action,
        "pr_number": pr_num,
        "matched": matched,
    })))
}

pub fn spawn_webhook_dispatcher(state: AppState) {
    let mut rx = state.events.subscribe();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap_or_default();

    tokio::spawn(async move {
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            };

            let hooks = match db::list_active_webhook_records(&state.pool).await {
                Ok(h) => h,
                Err(err) => {
                    tracing::warn!(error = %err, "failed to load webhooks");
                    continue;
                }
            };

            for hook in hooks {
                let matches = hook
                    .info
                    .events
                    .iter()
                    .any(|e| e == "*" || e == &ev.event_type);
                if !matches {
                    continue;
                }

                let client = client.clone();
                let ev_clone = ev.clone();
                tokio::spawn(async move {
                    let mut req = client
                        .post(&hook.info.url)
                        .header("X-Tasklist-Event", &ev_clone.event_type)
                        .json(&ev_clone);
                    if let Some(ref secret) = hook.secret {
                        req = req.header("X-Tasklist-Secret", secret);
                    }
                    if let Err(err) = req.send().await {
                        tracing::warn!(url = %hook.info.url, error = %err, "outbound webhook delivery failed");
                    }
                });
            }
        }
    });
}
