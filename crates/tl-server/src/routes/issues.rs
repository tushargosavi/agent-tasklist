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
    state.emit(
        "issue.created",
        Some(detail.issue.project_id.clone()),
        Some(detail.issue.id.clone()),
        format!("created {}", detail.issue.title),
    );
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

pub async fn project_graph(
    State(state): State<AppState>,
    Path(project): Path<String>,
) -> Result<Json<ProjectGraph>, AppError> {
    let graph = db::get_project_graph(&state.pool, &project).await?;
    Ok(Json(graph))
}

pub async fn list_project_tags(
    State(state): State<AppState>,
    Path(project): Path<String>,
) -> Result<Json<Vec<ProjectTagSummary>>, AppError> {
    let tags = db::list_project_tags(&state.pool, &project).await?;
    Ok(Json(tags))
}

pub async fn rename_project_tag(
    State(state): State<AppState>,
    Path((project, tag)): Path<(String, String)>,
    Json(req): Json<RenameTagRequest>,
) -> Result<Json<TagMutationResponse>, AppError> {
    let res = db::rename_project_tag(&state.pool, &project, &tag, &req.new_tag).await?;
    state.emit(
        "tag.renamed",
        Some(project),
        None,
        format!("tag '{}' renamed to '{}' ({} issues)", tag, res.tag, res.affected_issues),
    );
    Ok(Json(res))
}

pub async fn delete_project_tag(
    State(state): State<AppState>,
    Path((project, tag)): Path<(String, String)>,
) -> Result<Json<TagMutationResponse>, AppError> {
    let res = db::delete_project_tag(&state.pool, &project, &tag).await?;
    state.emit(
        "tag.deleted",
        Some(project),
        None,
        format!("tag '{}' removed from {} issues", res.tag, res.affected_issues),
    );
    Ok(Json(res))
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
    state.emit(
        "issue.updated",
        Some(detail.issue.project_id.clone()),
        Some(detail.issue.id.clone()),
        format!("updated (state: {})", detail.issue.state),
    );
    Ok(Json(detail))
}

pub async fn delete_issue(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    let proj = db::get_issue_detail(&state.pool, &id)
        .await
        .ok()
        .map(|d| d.issue.project_id);
    let attachment_keys = db::list_attachment_storage_keys_for_issue(&state.pool, &id)
        .await
        .unwrap_or_default();
    db::delete_issue(&state.pool, &id).await?;
    state.attachments.delete_keys(&attachment_keys).await;
    state.emit("issue.deleted", proj, Some(id), "deleted issue");
    Ok(StatusCode::NO_CONTENT)
}

pub async fn claim_issue(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ClaimIssueRequest>,
) -> Result<Json<IssueDetail>, AppError> {
    let detail = db::claim_issue(&state.pool, &id, &req.assignee, req.ttl_seconds).await?;
    state.emit(
        "issue.claimed",
        Some(detail.issue.project_id.clone()),
        Some(detail.issue.id.clone()),
        format!("claimed by {}", req.assignee),
    );
    Ok(Json(detail))
}

pub async fn heartbeat_claim(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<HeartbeatRequest>,
) -> Result<Json<IssueDetail>, AppError> {
    let detail = db::heartbeat_claim(&state.pool, &id, &req.assignee, req.ttl_seconds).await?;
    state.emit(
        "issue.heartbeat",
        Some(detail.issue.project_id.clone()),
        Some(detail.issue.id.clone()),
        format!("claim lease extended by {}", req.assignee),
    );
    Ok(Json(detail))
}

pub async fn unclaim_issue(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Option<Json<UnclaimIssueRequest>>,
) -> Result<Json<IssueDetail>, AppError> {
    let reopen = body.and_then(|b| b.0.reopen).unwrap_or(true);
    let detail = db::unclaim_issue(&state.pool, &id, reopen).await?;
    state.emit(
        "issue.unclaimed",
        Some(detail.issue.project_id.clone()),
        Some(detail.issue.id.clone()),
        format!("unclaimed (state: {})", detail.issue.state),
    );
    Ok(Json(detail))
}

pub async fn add_relation(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<RelationRequest>,
) -> Result<Json<IssueDetail>, AppError> {
    let rel_desc = format!("{} -> {}", req.relation_type, req.target_id);
    let detail = db::add_relation(&state.pool, &id, req).await?;
    state.emit(
        "issue.relation_added",
        Some(detail.issue.project_id.clone()),
        Some(detail.issue.id.clone()),
        format!("relation added: {}", rel_desc),
    );
    Ok(Json(detail))
}

pub async fn remove_relation(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<RelationRequest>,
) -> Result<Json<IssueDetail>, AppError> {
    let rel_desc = format!("{} -> {}", req.relation_type, req.target_id);
    let detail = db::remove_relation(&state.pool, &id, req).await?;
    state.emit(
        "issue.relation_removed",
        Some(detail.issue.project_id.clone()),
        Some(detail.issue.id.clone()),
        format!("relation removed: {}", rel_desc),
    );
    Ok(Json(detail))
}

pub async fn add_log(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<AddLogRequest>,
) -> Result<(StatusCode, Json<SessionLog>), AppError> {
    let log = db::add_log(&state.pool, &id, req).await?;
    let proj = db::get_issue_detail(&state.pool, &id)
        .await
        .ok()
        .map(|d| d.issue.project_id);
    state.emit(
        "issue.log_added",
        proj,
        Some(id),
        format!("log by {}: {}", log.author, log.message),
    );
    Ok((StatusCode::CREATED, Json(log)))
}

pub async fn add_commit(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<AddCommitRequest>,
) -> Result<(StatusCode, Json<CommitRef>), AppError> {
    let commit = db::add_commit(&state.pool, &id, req).await?;
    let proj = db::get_issue_detail(&state.pool, &id)
        .await
        .ok()
        .map(|d| d.issue.project_id);
    let short: String = commit.sha.chars().take(10).collect();
    state.emit(
        "issue.commit_added",
        proj,
        Some(id),
        format!("linked commit {}", short),
    );
    Ok((StatusCode::CREATED, Json(commit)))
}

pub async fn add_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<AddSessionRequest>,
) -> Result<(StatusCode, Json<IssueSession>), AppError> {
    let session = db::add_session(&state.pool, &id, req).await?;
    let proj = db::get_issue_detail(&state.pool, &id)
        .await
        .ok()
        .map(|d| d.issue.project_id);
    state.emit(
        "issue.session_added",
        proj,
        Some(id),
        format!("session {} on {}", session.session_id, session.machine_name),
    );
    Ok((StatusCode::CREATED, Json(session)))
}

pub async fn set_metadata(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<SetMetadataRequest>,
) -> Result<Json<IssueDetail>, AppError> {
    let detail = db::set_metadata(&state.pool, &id, req.entries).await?;
    state.emit(
        "issue.meta_updated",
        Some(detail.issue.project_id.clone()),
        Some(detail.issue.id.clone()),
        "metadata updated",
    );
    Ok(Json(detail))
}

pub async fn delete_metadata(
    State(state): State<AppState>,
    Path((id, key)): Path<(String, String)>,
) -> Result<Json<IssueDetail>, AppError> {
    let detail = db::delete_metadata(&state.pool, &id, &key).await?;
    state.emit(
        "issue.meta_deleted",
        Some(detail.issue.project_id.clone()),
        Some(detail.issue.id.clone()),
        format!("metadata removed: {}", key),
    );
    Ok(Json(detail))
}
