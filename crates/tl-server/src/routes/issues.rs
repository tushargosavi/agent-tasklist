use crate::db;
use crate::error::AppError;
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use tl_core::*;

pub async fn create_issue(
    State(state): State<AppState>,
    Path(project): Path<String>,
    Json(req): Json<CreateIssueRequest>,
) -> Result<(StatusCode, Json<IssueDetail>), AppError> {
    let detail = db::create_issue(&state.pool, &project, req).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn list_issues(
    State(state): State<AppState>,
    Path(project): Path<String>,
    Query(query): Query<ListIssuesQuery>,
) -> Result<Json<Vec<Issue>>, AppError> {
    let issues = db::list_issues(&state.pool, &project, query).await?;
    Ok(Json(issues))
}

pub async fn ready_issues(
    State(state): State<AppState>,
    Path(project): Path<String>,
    Query(query): Query<ReadyIssuesQuery>,
) -> Result<Json<Vec<Issue>>, AppError> {
    let issues = db::ready_issues(&state.pool, &project, query).await?;
    Ok(Json(issues))
}

pub async fn get_issue(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<IssueDetail>, AppError> {
    let detail = db::get_issue_detail(&state.pool, &id).await?;
    Ok(Json(detail))
}

pub async fn update_issue(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateIssueRequest>,
) -> Result<Json<IssueDetail>, AppError> {
    let detail = db::update_issue(&state.pool, &id, req).await?;
    Ok(Json(detail))
}

pub async fn delete_issue(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    db::delete_issue(&state.pool, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn claim_issue(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ClaimIssueRequest>,
) -> Result<Json<IssueDetail>, AppError> {
    let detail = db::claim_issue(&state.pool, &id, &req.assignee).await?;
    Ok(Json(detail))
}

pub async fn unclaim_issue(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Option<Json<UnclaimIssueRequest>>,
) -> Result<Json<IssueDetail>, AppError> {
    let reopen = body.and_then(|b| b.0.reopen).unwrap_or(true);
    let detail = db::unclaim_issue(&state.pool, &id, reopen).await?;
    Ok(Json(detail))
}

pub async fn add_relation(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<RelationRequest>,
) -> Result<Json<IssueDetail>, AppError> {
    let detail = db::add_relation(&state.pool, &id, req).await?;
    Ok(Json(detail))
}

pub async fn remove_relation(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<RelationRequest>,
) -> Result<Json<IssueDetail>, AppError> {
    let detail = db::remove_relation(&state.pool, &id, req).await?;
    Ok(Json(detail))
}

pub async fn add_log(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<AddLogRequest>,
) -> Result<(StatusCode, Json<SessionLog>), AppError> {
    let log = db::add_log(&state.pool, &id, req).await?;
    Ok((StatusCode::CREATED, Json(log)))
}

pub async fn add_commit(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<AddCommitRequest>,
) -> Result<(StatusCode, Json<CommitRef>), AppError> {
    let commit = db::add_commit(&state.pool, &id, req).await?;
    Ok((StatusCode::CREATED, Json(commit)))
}

pub async fn add_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<AddSessionRequest>,
) -> Result<(StatusCode, Json<IssueSession>), AppError> {
    let session = db::add_session(&state.pool, &id, req).await?;
    Ok((StatusCode::CREATED, Json(session)))
}

pub async fn set_metadata(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<SetMetadataRequest>,
) -> Result<Json<IssueDetail>, AppError> {
    let detail = db::set_metadata(&state.pool, &id, req.entries).await?;
    Ok(Json(detail))
}

pub async fn delete_metadata(
    State(state): State<AppState>,
    Path((id, key)): Path<(String, String)>,
) -> Result<Json<IssueDetail>, AppError> {
    let detail = db::delete_metadata(&state.pool, &id, &key).await?;
    Ok(Json(detail))
}
