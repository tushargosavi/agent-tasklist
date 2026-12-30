use crate::auth::AuthPrincipal;
use crate::db;
use crate::error::AppError;
use crate::AppState;
use axum::extract::{Extension, Multipart, Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use tl_core::{sanitize_filename, IssueAttachment};

#[derive(Debug, Default, Deserialize)]
pub struct DownloadQuery {
    #[serde(default)]
    pub inline: Option<bool>,
}

fn guess_content_type(filename: &str, provided: Option<&str>) -> String {
    if let Some(ct) = provided {
        let trimmed = ct.trim();
        if !trimmed.is_empty() && trimmed != "application/octet-stream" {
            return trimmed.to_string();
        }
    }
    let ext = filename
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "json" => "application/json",
        "csv" => "text/csv; charset=utf-8",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        _ => "application/octet-stream",
    }
    .to_string()
}

fn is_safe_inline_type(content_type: &str) -> bool {
    let base = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    matches!(
        base.as_str(),
        "image/png"
            | "image/jpeg"
            | "image/gif"
            | "image/webp"
            | "application/pdf"
            | "text/plain"
    )
}

pub async fn upload_attachment(
    State(state): State<AppState>,
    Path(issue_id): Path<String>,
    principal: Option<Extension<AuthPrincipal>>,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<IssueAttachment>), AppError> {
    let project_id = db::get_issue_project_id(&state.pool, &issue_id).await?;

    let mut stored_blob = None;
    let mut part_filename: Option<String> = None;
    let mut part_content_type: Option<String> = None;
    let mut override_filename: Option<String> = None;
    let mut uploaded_by: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("invalid multipart payload: {}", e)))?
    {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" => {
                if stored_blob.is_some() {
                    return Err(AppError::BadRequest(
                        "only one 'file' field is allowed per request".to_string(),
                    ));
                }
                part_filename = field.file_name().map(|s| s.to_string());
                part_content_type = field.content_type().map(|s| s.to_string());
                let blob = state
                    .attachments
                    .store_from_multipart_field(field)
                    .await?;
                stored_blob = Some(blob);
            }
            "filename" | "name" => {
                let text = field.text().await.map_err(|e| {
                    AppError::BadRequest(format!("invalid '{}' field: {}", name, e))
                })?;
                if !text.trim().is_empty() {
                    override_filename = Some(text);
                }
            }
            "uploaded_by" | "author" => {
                let text = field.text().await.map_err(|e| {
                    AppError::BadRequest(format!("invalid '{}' field: {}", name, e))
                })?;
                if !text.trim().is_empty() {
                    uploaded_by = Some(text.trim().to_string());
                }
            }
            _ => {
                // Ignore unknown form fields.
            }
        }
    }

    let blob = stored_blob.ok_or_else(|| {
        AppError::BadRequest("multipart request must include a 'file' field".to_string())
    })?;

    let raw_name = override_filename
        .or(part_filename)
        .unwrap_or_else(|| "attachment.bin".to_string());
    let filename = sanitize_filename(&raw_name);
    let content_type = guess_content_type(&filename, part_content_type.as_deref());
    let uploader = uploaded_by
        .or_else(|| principal.and_then(|Extension(p)| p.agent_name))
        .unwrap_or_else(|| "unknown".to_string());

    let attachment = match db::create_attachment(
        &state.pool,
        &blob.id,
        &issue_id,
        &filename,
        &content_type,
        blob.size_bytes,
        &blob.sha256,
        &blob.storage_key,
        &uploader,
    )
    .await
    {
        Ok(att) => att,
        Err(err) => {
            state.attachments.delete_key(&blob.storage_key).await;
            return Err(err);
        }
    };

    state.emit(
        "issue.attachment_added",
        Some(project_id),
        Some(issue_id),
        format!("attached {} ({} bytes)", attachment.filename, attachment.size_bytes),
    );

    Ok((StatusCode::CREATED, Json(attachment)))
}

pub async fn list_attachments(
    State(state): State<AppState>,
    Path(issue_id): Path<String>,
) -> Result<Json<Vec<IssueAttachment>>, AppError> {
    let _ = db::get_issue_project_id(&state.pool, &issue_id).await?;
    let attachments = db::list_attachments(&state.pool, &issue_id).await?;
    Ok(Json(attachments))
}

pub async fn download_attachment(
    State(state): State<AppState>,
    Path((issue_id, attachment_id)): Path<(String, String)>,
    Query(query): Query<DownloadQuery>,
) -> Result<Response, AppError> {
    let record = db::get_attachment_record(&state.pool, &issue_id, &attachment_id).await?;
    let bytes = state.attachments.read_bytes(&record.storage_key).await?;

    let content_type = HeaderValue::from_str(&record.attachment.content_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));

    let disposition_kind = if query.inline.unwrap_or(false)
        && is_safe_inline_type(&record.attachment.content_type)
    {
        "inline"
    } else {
        "attachment"
    };
    let safe_name = sanitize_filename(&record.attachment.filename);
    let disposition = HeaderValue::from_str(&format!("{}; filename=\"{}\"", disposition_kind, safe_name))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));

    let content_len = HeaderValue::from_str(&bytes.len().to_string())
        .unwrap_or_else(|_| HeaderValue::from_static("0"));

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (header::CONTENT_LENGTH, content_len),
            (header::CONTENT_DISPOSITION, disposition),
            (
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            ),
            (
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("sandbox"),
            ),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, max-age=3600"),
            ),
        ],
        bytes,
    )
        .into_response())
}

pub async fn delete_attachment(
    State(state): State<AppState>,
    Path((issue_id, attachment_id)): Path<(String, String)>,
) -> Result<StatusCode, AppError> {
    let project_id = db::get_issue_project_id(&state.pool, &issue_id).await?;
    let record = db::delete_attachment(&state.pool, &issue_id, &attachment_id).await?;
    state.attachments.delete_key(&record.storage_key).await;

    state.emit(
        "issue.attachment_deleted",
        Some(project_id),
        Some(issue_id),
        format!("deleted attachment {}", record.attachment.filename),
    );

    Ok(StatusCode::NO_CONTENT)
}
