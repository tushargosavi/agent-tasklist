use crate::db;
use crate::error::AppError;
use crate::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use tl_core::{CreateProjectRequest, Project};

pub async fn create_project(
    State(state): State<AppState>,
    Json(req): Json<CreateProjectRequest>,
) -> Result<(StatusCode, Json<Project>), AppError> {
    let project = db::create_project(&state.pool, req).await?;
    Ok((StatusCode::CREATED, Json(project)))
}

pub async fn list_projects(State(state): State<AppState>) -> Result<Json<Vec<Project>>, AppError> {
    let projects = db::list_projects(&state.pool).await?;
    Ok(Json(projects))
}

pub async fn get_project(
    State(state): State<AppState>,
    Path(project): Path<String>,
) -> Result<Json<Project>, AppError> {
    let proj = db::get_project(&state.pool, &project).await?;
    Ok(Json(proj))
}

pub async fn delete_project(
    State(state): State<AppState>,
    Path(project): Path<String>,
) -> Result<StatusCode, AppError> {
    let attachment_keys = db::list_attachment_storage_keys_for_project(&state.pool, &project)
        .await
        .unwrap_or_default();
    db::delete_project(&state.pool, &project).await?;
    state.attachments.delete_keys(&attachment_keys).await;
    Ok(StatusCode::NO_CONTENT)
}
