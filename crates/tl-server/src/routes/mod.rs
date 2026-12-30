pub mod attachments;
pub mod events;
pub mod issues;
pub mod projects;
pub mod tokens;
pub mod webhooks;

use crate::AppState;
use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, post, put};
use axum::Router;

pub fn api_router() -> Router<AppState> {
    Router::new()
        .route(
            "/projects",
            post(projects::create_project).get(projects::list_projects),
        )
        .route(
            "/projects/{project}",
            get(projects::get_project).delete(projects::delete_project),
        )
        .route(
            "/projects/{project}/issues",
            post(issues::create_issue).get(issues::list_issues),
        )
        .route("/projects/{project}/issues/ready", get(issues::ready_issues))
        .route("/projects/{project}/graph", get(issues::project_graph))
        .route("/projects/{project}/tags", get(issues::list_project_tags))
        .route(
            "/projects/{project}/tags/{tag}",
            axum::routing::patch(issues::rename_project_tag).delete(issues::delete_project_tag),
        )
        .route(
            "/issues/{id}",
            get(issues::get_issue)
                .patch(issues::update_issue)
                .delete(issues::delete_issue),
        )
        .route("/issues/{id}/claim", post(issues::claim_issue))
        .route("/issues/{id}/heartbeat", post(issues::heartbeat_claim))
        .route("/issues/{id}/unclaim", post(issues::unclaim_issue))
        .route(
            "/issues/{id}/relations",
            post(issues::add_relation).delete(issues::remove_relation),
        )
        .route("/issues/{id}/logs", post(issues::add_log))
        .route("/issues/{id}/commits", post(issues::add_commit))
        .route("/issues/{id}/sessions", post(issues::add_session))
        .route("/issues/{id}/meta", put(issues::set_metadata))
        .route("/issues/{id}/meta/{key}", delete(issues::delete_metadata))
        .route(
            "/issues/{id}/attachments",
            post(attachments::upload_attachment)
                .layer(DefaultBodyLimit::disable())
                .get(attachments::list_attachments),
        )
        .route(
            "/issues/{id}/attachments/{attachment_id}",
            get(attachments::download_attachment).delete(attachments::delete_attachment),
        )
        .route("/events", get(events::stream_events))
        .route(
            "/tokens",
            post(tokens::create_token).get(tokens::list_tokens),
        )
        .route("/tokens/{id}", delete(tokens::revoke_token))
        .route(
            "/webhooks",
            post(webhooks::create_webhook).get(webhooks::list_webhooks),
        )
        .route("/webhooks/{id}", delete(webhooks::delete_webhook))
}
