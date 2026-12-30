use axum::body::{Body, Bytes};
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde::de::DeserializeOwned;
use serde_json::json;
use tl_core::*;
use tl_server::{build_router, db, AppState};
use tower::ServiceExt;

const TEST_TOKEN: &str = "test-secret-token";

async fn test_app() -> axum::Router {
    let pool = db::init_pool(":memory:").await.unwrap();
    build_router(AppState::new(pool, TEST_TOKEN))
}

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<serde_json::Value>,
) -> (StatusCode, Bytes) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        builder = builder.header("authorization", format!("Bearer {}", t));
    }
    let req = if let Some(b) = body {
        builder
            .header("content-type", "application/json")
            .body(Body::from(b.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };

    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (status, bytes)
}

fn parse<T: DeserializeOwned>(bytes: &[u8]) -> T {
    serde_json::from_slice(bytes).unwrap()
}

#[tokio::test]
async fn auth_and_health() {
    let app = test_app().await;

    let (status, _) = send_json(&app, Method::GET, "/health", None, None).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send_json(&app, Method::GET, "/api/v1/projects", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = send_json(&app, Method::GET, "/api/v1/projects", Some("wrong"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn end_to_end_workflow_ready_claim_cycles_logs_commits() {
    let app = test_app().await;

    // 1. Create project
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "tasklist", "prefix": "tl", "name": "Tasklist" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let proj: Project = parse(&body);
    assert_eq!(proj.id, "tasklist");
    assert_eq!(proj.prefix, "tl");

    // Duplicate project -> 409
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "tasklist" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // 2. Create blocker issue (tl-1) and dependent issue (tl-2)
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/tasklist/issues",
        Some(TEST_TOKEN),
        Some(json!({
            "title": "Design SQL schema",
            "issue_type": "task",
            "priority": 1,
            "tags": ["db", "mvp"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let i1: IssueDetail = parse(&body);
    assert_eq!(i1.issue.id, "tl-1");
    assert_eq!(i1.issue.tags, vec!["db", "mvp"]);

    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/tasklist/issues",
        Some(TEST_TOKEN),
        Some(json!({
            "title": "Optimize SQL parser",
            "issue_type": "perf-spike",
            "priority": 0,
            "blocked_by": ["tl-1"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let i2: IssueDetail = parse(&body);
    assert_eq!(i2.issue.id, "tl-2");
    assert_eq!(i2.issue.issue_type, IssueType::Custom("perf-spike".into()));

    // 3. Ready queue should only contain tl-1 (tl-2 is blocked by tl-1 even though P0)
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/tasklist/issues/ready",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let ready: Vec<Issue> = parse(&body);
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].id, "tl-1");

    // 4. Cycle detection: tl-1 blocked_by tl-2 should fail with 409
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/tl-1/relations",
        Some(TEST_TOKEN),
        Some(json!({ "relation_type": "blocked_by", "target_id": "tl-2" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // 5. Claim tl-1 -> succeeds; second claim -> 409
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/tl-1/claim",
        Some(TEST_TOKEN),
        Some(json!({ "assignee": "agent-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let claimed: IssueDetail = parse(&body);
    assert_eq!(claimed.issue.assignee.as_deref(), Some("agent-1"));
    assert_eq!(claimed.issue.state, IssueState::Processing);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/tl-1/claim",
        Some(TEST_TOKEN),
        Some(json!({ "assignee": "agent-2" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // 6. Add log and commit to tl-1
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/tl-1/logs",
        Some(TEST_TOKEN),
        Some(json!({ "author": "agent-1", "message": "Schema migrations implemented" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/tl-1/commits",
        Some(TEST_TOKEN),
        Some(json!({ "sha": "abc1234", "branch": "main", "message": "init schema" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // 7. Complete tl-1 -> sets closed_at and unblocks tl-2
    let (status, body) = send_json(
        &app,
        Method::PATCH,
        "/api/v1/issues/tl-1",
        Some(TEST_TOKEN),
        Some(json!({ "state": "done" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let done: IssueDetail = parse(&body);
    assert_eq!(done.issue.state, IssueState::Done);
    assert!(done.issue.closed_at.is_some());
    assert_eq!(done.logs.len(), 1);
    assert_eq!(done.commits.len(), 1);

    // Ready queue should now return tl-2!
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/tasklist/issues/ready",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let ready: Vec<Issue> = parse(&body);
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].id, "tl-2");

    // 8. Claim & unclaim tl-2
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/tl-2/claim",
        Some(TEST_TOKEN),
        Some(json!({ "assignee": "agent-2" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/tl-2/unclaim",
        Some(TEST_TOKEN),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let unclaimed: IssueDetail = parse(&body);
    assert!(unclaimed.issue.assignee.is_none());
    assert_eq!(unclaimed.issue.state, IssueState::Open);
}

#[tokio::test]
async fn sessions_prs_and_custom_metadata_querying() {
    let app = test_app().await;

    // Create project
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "mlir", "prefix": "mlir" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Create issue 1 with PR and metadata
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/mlir/issues",
        Some(TEST_TOKEN),
        Some(json!({
            "title": "Vectorize conv2d pass",
            "pr_id": "#42",
            "pr_url": "https://github.com/org/repo/pull/42",
            "metadata": {
                "dialect": "linalg",
                "target": "gpu"
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let i1: IssueDetail = parse(&body);
    assert_eq!(i1.issue.id, "mlir-1");
    assert_eq!(i1.issue.pr_id.as_deref(), Some("#42"));
    assert_eq!(
        i1.issue.pr_url.as_deref(),
        Some("https://github.com/org/repo/pull/42")
    );
    assert_eq!(i1.issue.metadata.get("dialect").map(String::as_str), Some("linalg"));
    assert_eq!(i1.issue.metadata.get("target").map(String::as_str), Some("gpu"));

    // Create issue 2 with different metadata
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/mlir/issues",
        Some(TEST_TOKEN),
        Some(json!({
            "title": "Lower affine loops",
            "metadata": {
                "dialect": "affine",
                "target": "cpu"
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let i2: IssueDetail = parse(&body);
    assert_eq!(i2.issue.id, "mlir-2");

    // Record a session on mlir-1
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/mlir-1/sessions",
        Some(TEST_TOKEN),
        Some(json!({
            "session_id": "sess-abc-123",
            "machine_name": "gpu-box-01",
            "author": "claude-1",
            "summary": "Implemented tile-and-fuse; all lit tests pass."
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let sess: IssueSession = parse(&body);
    assert_eq!(sess.session_id, "sess-abc-123");
    assert_eq!(sess.machine_name, "gpu-box-01");
    assert_eq!(
        sess.summary.as_deref(),
        Some("Implemented tile-and-fuse; all lit tests pass.")
    );

    // Fetch mlir-1 detail and verify session is attached
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/issues/mlir-1",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: IssueDetail = parse(&body);
    assert_eq!(detail.sessions.len(), 1);
    assert_eq!(detail.sessions[0].session_id, "sess-abc-123");

    // Upsert metadata via PUT /meta
    let (status, body) = send_json(
        &app,
        Method::PUT,
        "/api/v1/issues/mlir-1/meta",
        Some(TEST_TOKEN),
        Some(json!({
            "entries": {
                "env": "prod",
                "target": "cuda"
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let updated: IssueDetail = parse(&body);
    assert_eq!(updated.issue.metadata.get("target").map(String::as_str), Some("cuda"));
    assert_eq!(updated.issue.metadata.get("env").map(String::as_str), Some("prod"));
    assert_eq!(updated.issue.metadata.get("dialect").map(String::as_str), Some("linalg"));

    // Query by single metadata key=value
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/mlir/issues?meta=dialect=linalg",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let found: Vec<Issue> = parse(&body);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "mlir-1");

    // Query by multiple comma-separated metadata filters
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/mlir/issues?meta=dialect=linalg,target=cuda",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let found: Vec<Issue> = parse(&body);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "mlir-1");

    // Query by metadata key existence
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/mlir/issues?meta=env",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let found: Vec<Issue> = parse(&body);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "mlir-1");

    // Query ready queue by metadata
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/mlir/issues/ready?meta=dialect=affine",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let ready: Vec<Issue> = parse(&body);
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].id, "mlir-2");

    // Query by pr_id, session_id, machine_name
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/mlir/issues?pr_id=%2342",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let by_pr: Vec<Issue> = parse(&body);
    assert_eq!(by_pr.len(), 1);
    assert_eq!(by_pr[0].id, "mlir-1");

    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/mlir/issues?session_id=sess-abc-123&machine_name=gpu-box-01",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let by_sess: Vec<Issue> = parse(&body);
    assert_eq!(by_sess.len(), 1);
    assert_eq!(by_sess[0].id, "mlir-1");

    // Delete metadata key
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        "/api/v1/issues/mlir-1/meta/env",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let after_del: IssueDetail = parse(&body);
    assert!(!after_del.issue.metadata.contains_key("env"));
}

#[tokio::test]
async fn embedded_ui_assets_served() {
    let app = test_app().await;

    // GET / serves embedded index.html without requiring Bearer auth
    let req = Request::builder().method(Method::GET).uri("/").body(Body::empty()).unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ct = resp.headers().get("content-type").unwrap().to_str().unwrap();
    assert!(ct.contains("text/html"));
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains("<!DOCTYPE html>"));
    assert!(html.contains("/assets/styles.css"));
    assert!(html.contains("/assets/app.js"));
    assert!(html.contains("id=\"project-select\""));
    assert!(html.contains("id=\"auth-dialog\""));
    assert!(html.contains("id=\"board-view\""));
    assert!(html.contains("id=\"table-view\""));
    assert!(html.contains("id=\"filter-bar\""));
    assert!(html.contains("id=\"filter-meta\""));
    assert!(html.contains("id=\"issue-drawer\""));
    assert!(html.contains("id=\"create-dialog\""));
    assert!(html.contains("id=\"btn-new-issue\""));
    assert!(html.contains("id=\"graph-view\""));

    // GET /assets/styles.css
    let req = Request::builder()
        .method(Method::GET)
        .uri("/assets/styles.css")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ct = resp.headers().get("content-type").unwrap().to_str().unwrap();
    assert!(ct.contains("text/css"));

    // GET /assets/app.js
    let req = Request::builder()
        .method(Method::GET)
        .uri("/assets/app.js")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ct = resp.headers().get("content-type").unwrap().to_str().unwrap();
    assert!(ct.contains("application/javascript"));

    // API remains protected while UI and /health are accessible
    let (status, _) = send_json(&app, Method::GET, "/api/v1/projects", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = send_json(&app, Method::GET, "/health", None, None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn sse_events_stream_broadcasts_updates() {
    let pool = db::init_pool(":memory:").await.unwrap();
    let state = AppState::new(pool, TEST_TOKEN);
    let mut rx = state.events.subscribe();
    let app = build_router(state);

    // Unauthorized SSE request is rejected
    let (status, _) = send_json(&app, Method::GET, "/api/v1/events", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Authorized SSE request returns 200 text/event-stream
    let req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/events?project=rt")
        .header("authorization", format!("Bearer {}", TEST_TOKEN))
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ct = resp.headers().get("content-type").unwrap().to_str().unwrap();
    assert!(ct.contains("text/event-stream"));

    // Create project & issue and verify broadcast event is emitted
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "rt", "prefix": "rt" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/rt/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Live event test" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let ev = rx.recv().await.unwrap();
    assert_eq!(ev.event_type, "issue.created");
    assert_eq!(ev.project_id.as_deref(), Some("rt"));
    assert_eq!(ev.issue_id.as_deref(), Some("rt-1"));
}

#[tokio::test]
async fn claim_leases_ttl_heartbeat_and_expiry() {
    let app = test_app().await;

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "lease", "prefix": "ls" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/lease/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Lease test issue" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Claim with 2s TTL
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/ls-1/claim",
        Some(TEST_TOKEN),
        Some(json!({ "assignee": "worker-a", "ttl_seconds": 2 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let claimed: IssueDetail = parse(&body);
    let initial_exp = claimed.issue.claim_expires_at.expect("lease should be set");

    // Wrong assignee heartbeat -> 409
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/ls-1/heartbeat",
        Some(TEST_TOKEN),
        Some(json!({ "assignee": "worker-b", "ttl_seconds": 60 })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Owner heartbeat extends lease
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/ls-1/heartbeat",
        Some(TEST_TOKEN),
        Some(json!({ "assignee": "worker-a", "ttl_seconds": 60 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let renewed: IssueDetail = parse(&body);
    assert!(renewed.issue.claim_expires_at.unwrap() > initial_exp);

    // Create a second issue, claim with 1s TTL, wait for expiry, verify auto-reap via ready + reclaim
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/lease/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Expiring issue" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/ls-2/claim",
        Some(TEST_TOKEN),
        Some(json!({ "assignee": "worker-a", "ttl_seconds": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;

    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/lease/issues/ready",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let ready: Vec<Issue> = parse(&body);
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].id, "ls-2");

    // Another worker can now claim ls-2
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/ls-2/claim",
        Some(TEST_TOKEN),
        Some(json!({ "assignee": "worker-b" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let reclaimed: IssueDetail = parse(&body);
    assert_eq!(reclaimed.issue.assignee.as_deref(), Some("worker-b"));
    assert!(reclaimed.issue.claim_expires_at.is_none());
}

#[tokio::test]
async fn project_graph_endpoint_returns_issues_and_relations() {
    let app = test_app().await;

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "graphp", "prefix": "gp" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/graphp/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Root epic", "issue_type": "epic" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/graphp/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Child 1", "parent_id": "gp-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/graphp/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Child 2", "parent_id": "gp-1", "blocked_by": ["gp-2"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/graphp/graph",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let graph: ProjectGraph = parse(&body);
    assert_eq!(graph.project_id, "graphp");
    assert_eq!(graph.issues.len(), 3);
    assert_eq!(graph.relations.len(), 3);
}

#[tokio::test]
async fn fts5_search_matches_titles_descriptions_logs_and_sessions() {
    let app = test_app().await;

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "fts", "prefix": "fts" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/fts/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Fix connection pool", "description": "Investigate lock contention" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/fts/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Optimize matrix multiply" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Add log with unique keyword to fts-1
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/fts-1/logs",
        Some(TEST_TOKEN),
        Some(json!({ "author": "agent-1", "message": "Captured deadlocktrace in mutex" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Add session summary with unique keyword to fts-2
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/issues/fts-2/sessions",
        Some(TEST_TOKEN),
        Some(json!({
            "session_id": "s-fts-1",
            "machine_name": "dev-1",
            "author": "agent-2",
            "summary": "Enabled vectorized conv2d tiling"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Search matching log entry
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/fts/issues?q=deadlocktrace",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let found: Vec<Issue> = parse(&body);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "fts-1");

    // Prefix search matching session summary
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/fts/issues?q=vectoriz",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let found: Vec<Issue> = parse(&body);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "fts-2");

    // Update fts-1 title and verify trigger updates FTS index
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        "/api/v1/issues/fts-1",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Fix hyperpool timeout" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/fts/issues?q=hyperpool",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let found: Vec<Issue> = parse(&body);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "fts-1");
}

#[tokio::test]
async fn scoped_api_tokens_read_write_admin_and_revoke() {
    let app = test_app().await;

    // Admin creates a read-only token and a write token
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/tokens",
        Some(TEST_TOKEN),
        Some(json!({ "name": "dashboard-ro", "scope": "read" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let ro: CreateTokenResponse = parse(&body);
    assert_eq!(ro.info.scope, TokenScope::Read);

    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/tokens",
        Some(TEST_TOKEN),
        Some(json!({ "name": "bot-1", "scope": "write", "agent_name": "claude-bot" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let rw: CreateTokenResponse = parse(&body);
    assert_eq!(rw.info.scope, TokenScope::Write);
    assert_eq!(rw.info.agent_name.as_deref(), Some("claude-bot"));

    // Read-only token can GET /projects, cannot POST /projects (403), cannot GET /tokens (403)
    let (status, _) = send_json(&app, Method::GET, "/api/v1/projects", Some(&ro.token), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(&ro.token),
        Some(json!({ "id": "denied" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send_json(&app, Method::GET, "/api/v1/tokens", Some(&ro.token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Write token can create projects, cannot manage tokens (403)
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(&rw.token),
        Some(json!({ "id": "botproj" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = send_json(&app, Method::GET, "/api/v1/tokens", Some(&rw.token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Admin lists and revokes write token -> write token now gets 401
    let (status, body) = send_json(&app, Method::GET, "/api/v1/tokens", Some(TEST_TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    let list: Vec<ApiTokenInfo> = parse(&body);
    assert_eq!(list.len(), 2);

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        "/api/v1/tokens/bot-1",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = send_json(&app, Method::GET, "/api/v1/projects", Some(&rw.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn webhooks_crud_and_github_pr_sync() {
    let app = test_app().await;

    // 1. Outbound webhook CRUD
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/webhooks",
        Some(TEST_TOKEN),
        Some(json!({
            "url": "https://example.com/hook",
            "events": ["issue.created", "issue.updated"],
            "secret": "s3cr3t"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let hook: WebhookInfo = parse(&body);
    assert!(hook.has_secret);
    assert_eq!(hook.events, vec!["issue.created", "issue.updated"]);

    let (status, body) = send_json(&app, Method::GET, "/api/v1/webhooks", Some(TEST_TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    let hooks: Vec<WebhookInfo> = parse(&body);
    assert_eq!(hooks.len(), 1);

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/webhooks/{}", hook.id),
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // 2. GitHub PR sync: create project + issue linked to PR #99
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "gh", "prefix": "gh" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/gh/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Implement sync", "pr_id": "#99" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // GitHub PR opened -> transitions to review
    let req = Request::builder()
        .method(Method::POST)
        .uri("/webhooks/github")
        .header("content-type", "application/json")
        .header("x-github-event", "pull_request")
        .body(Body::from(
            json!({
                "action": "opened",
                "pull_request": {
                    "number": 99,
                    "html_url": "https://github.com/org/repo/pull/99",
                    "merged": false
                }
            })
            .to_string(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let (status, body) = send_json(&app, Method::GET, "/api/v1/issues/gh-1", Some(TEST_TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    let detail: IssueDetail = parse(&body);
    assert_eq!(detail.issue.state, IssueState::Review);
    assert_eq!(
        detail.issue.pr_url.as_deref(),
        Some("https://github.com/org/repo/pull/99")
    );
    assert_eq!(detail.logs.len(), 1);

    // GitHub PR merged -> transitions to done
    let req = Request::builder()
        .method(Method::POST)
        .uri("/webhooks/github")
        .header("content-type", "application/json")
        .header("x-github-event", "pull_request")
        .body(Body::from(
            json!({
                "action": "closed",
                "pull_request": {
                    "number": 99,
                    "html_url": "https://github.com/org/repo/pull/99",
                    "merged": true
                }
            })
            .to_string(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let (status, body) = send_json(&app, Method::GET, "/api/v1/issues/gh-1", Some(TEST_TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    let detail: IssueDetail = parse(&body);
    assert_eq!(detail.issue.state, IssueState::Done);
    assert!(detail.issue.closed_at.is_some());
    assert_eq!(detail.logs.len(), 2);
}

#[tokio::test]
async fn first_class_fields_custom_ids_and_extended_states() {
    let app = test_app().await;

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "druid", "prefix": "dr" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Create with custom dotted ID and first-class fields
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/druid/issues",
        Some(TEST_TOKEN),
        Some(json!({
            "id": "druid-msq.1",
            "title": "Root issue",
            "created_by": "claude-1",
            "source_repo": "druid-rs",
            "external_ref": "https://github.com/apache/druid/pull/19830",
            "discovered_from_session": "sess-abc-123"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let root: IssueDetail = parse(&body);
    assert_eq!(root.issue.id, "druid-msq.1");
    assert_eq!(root.issue.created_by.as_deref(), Some("claude-1"));
    assert_eq!(root.issue.source_repo.as_deref(), Some("druid-rs"));
    assert_eq!(
        root.issue.external_ref.as_deref(),
        Some("https://github.com/apache/druid/pull/19830")
    );
    assert_eq!(
        root.issue.discovered_from_session.as_deref(),
        Some("sess-abc-123")
    );

    // Duplicate custom ID returns 409 Conflict
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/druid/issues",
        Some(TEST_TOKEN),
        Some(json!({ "id": "druid-msq.1", "title": "Dup" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Deferred, blocked, and cancelled issues + discovered_from relation
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/druid/issues",
        Some(TEST_TOKEN),
        Some(json!({
            "id": "druid-def",
            "title": "Deferred work",
            "state": "deferred",
            "discovered_from": ["druid-msq.1"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let def: IssueDetail = parse(&body);
    assert_eq!(def.issue.state, IssueState::Deferred);
    assert!(def.issue.closed_at.is_none());
    assert_eq!(def.relations.len(), 1);
    assert_eq!(def.relations[0].relation_type, RelationType::DiscoveredFrom);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/druid/issues",
        Some(TEST_TOKEN),
        Some(json!({
            "id": "druid-blk",
            "title": "Blocked work",
            "state": "blocked"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/druid/issues",
        Some(TEST_TOKEN),
        Some(json!({
            "id": "druid-can",
            "title": "Cancelled work",
            "state": "cancelled"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let can: IssueDetail = parse(&body);
    assert_eq!(can.issue.state, IssueState::Cancelled);
    assert!(can.issue.closed_at.is_some());

    // Ready queue only returns open, unassigned, unblocked issues
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/druid/issues/ready",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let ready: Vec<Issue> = parse(&body);
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].id, "druid-msq.1");

    // Default list excludes cancelled (terminal), includes deferred & blocked
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/druid/issues",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let active: Vec<Issue> = parse(&body);
    assert_eq!(active.len(), 3);

    // Filter by created_by, source_repo, discovered_from_session
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/druid/issues?created_by=claude-1&source_repo=druid-rs&discovered_from_session=sess-abc-123",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let filtered: Vec<Issue> = parse(&body);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].id, "druid-msq.1");
}

#[tokio::test]
async fn project_tags_list_rename_merge_and_delete() {
    let app = test_app().await;

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "tags-proj", "prefix": "tp" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/tags-proj/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Issue 1", "tags": ["ui", "backend"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/tags-proj/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Issue 2", "state": "done", "tags": ["ui", "frontend"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // List project tags
    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/tags-proj/tags",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let tags: Vec<ProjectTagSummary> = parse(&body);
    assert_eq!(tags.len(), 3);
    assert_eq!(tags[0].tag, "ui");
    assert_eq!(tags[0].total, 2);
    assert_eq!(tags[0].active, 1);
    assert_eq!(tags[0].done, 1);

    // Rename/merge "ui" -> "frontend" (merges cleanly on Issue 2 without duplicate)
    let (status, body) = send_json(
        &app,
        Method::PATCH,
        "/api/v1/projects/tags-proj/tags/ui",
        Some(TEST_TOKEN),
        Some(json!({ "new_tag": "Frontend" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let renamed: TagMutationResponse = parse(&body);
    assert_eq!(renamed.tag, "frontend");
    assert_eq!(renamed.affected_issues, 2);

    let (status, body) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects/tags-proj/tags",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let tags: Vec<ProjectTagSummary> = parse(&body);
    assert_eq!(tags.len(), 2);
    assert_eq!(tags[0].tag, "frontend");
    assert_eq!(tags[0].total, 2);

    // Delete "backend" across project
    let (status, body) = send_json(
        &app,
        Method::DELETE,
        "/api/v1/projects/tags-proj/tags/backend",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let deleted: TagMutationResponse = parse(&body);
    assert_eq!(deleted.tag, "backend");
    assert_eq!(deleted.affected_issues, 1);

    // Deleting again -> 404
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        "/api/v1/projects/tags-proj/tags/backend",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

fn build_multipart_body(
    boundary: &str,
    fields: &[(&str, &str)],
    file_name: &str,
    file_content_type: &str,
    file_bytes: &[u8],
) -> Vec<u8> {
    let mut out = Vec::new();
    for (k, v) in fields {
        out.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
        out.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{}\"\r\n\r\n", k).as_bytes(),
        );
        out.extend_from_slice(v.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
    out.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
            file_name, file_content_type
        )
        .as_bytes(),
    );
    out.extend_from_slice(file_bytes);
    out.extend_from_slice(format!("\r\n--{}--\r\n", boundary).as_bytes());
    out
}

async fn send_multipart(
    app: &axum::Router,
    uri: &str,
    token: &str,
    boundary: &str,
    body: Vec<u8>,
) -> (StatusCode, Bytes) {
    let req = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header("authorization", format!("Bearer {}", token))
        .header(
            "content-type",
            format!("multipart/form-data; boundary={}", boundary),
        )
        .body(Body::from(body))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (status, bytes)
}

#[tokio::test]
async fn attachments_upload_list_download_delete_and_security() {
    let tmp_dir = std::env::temp_dir().join(format!(
        "tl-test-att-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let pool = db::init_pool(":memory:").await.unwrap();
    let app = build_router(
        AppState::new(pool, TEST_TOKEN).with_attachments_dir(tmp_dir.clone()),
    );

    // Create project + issue
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "att", "prefix": "att" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/att/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Issue with files" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let issue: IssueDetail = parse(&body);
    assert!(issue.attachments.is_empty());

    // Upload a file with a path-traversal filename
    let boundary = "tltestboundary123";
    let payload = b"hello attachment world\n";
    let mp = build_multipart_body(
        boundary,
        &[("uploaded_by", "alice")],
        "../../etc/notes.txt",
        "text/plain",
        payload,
    );
    let (status, body) = send_multipart(
        &app,
        &format!("/api/v1/issues/{}/attachments", issue.issue.id),
        TEST_TOKEN,
        boundary,
        mp,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let att: IssueAttachment = parse(&body);
    assert_eq!(att.filename, "notes.txt");
    assert_eq!(att.size_bytes, payload.len() as u64);
    assert_eq!(att.uploaded_by, "alice");
    assert_eq!(att.sha256.len(), 64);

    // Verify blob exists on disk
    let shard = &att.id[..2];
    let disk_path = tmp_dir.join(shard).join(&att.id);
    assert!(disk_path.exists());

    // Verify GET /issues/{id} includes attachment
    let (status, body) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/issues/{}", issue.issue.id),
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: IssueDetail = parse(&body);
    assert_eq!(detail.attachments.len(), 1);
    assert_eq!(detail.attachments[0].id, att.id);

    // Verify GET /issues/{id}/attachments lists attachment
    let (status, body) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/issues/{}/attachments", issue.issue.id),
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let list: Vec<IssueAttachment> = parse(&body);
    assert_eq!(list.len(), 1);

    // Download default (attachment disposition)
    let req = Request::builder()
        .method(Method::GET)
        .uri(format!("/api/v1/issues/{}/attachments/{}", issue.issue.id, att.id))
        .header("authorization", format!("Bearer {}", TEST_TOKEN))
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get("content-disposition").unwrap(),
        "attachment; filename=\"notes.txt\""
    );
    assert_eq!(resp.headers().get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(resp.headers().get("content-security-policy").unwrap(), "sandbox");
    let dl_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&dl_bytes[..], payload);

    // Download inline=true for safe text/plain -> inline disposition
    let req = Request::builder()
        .method(Method::GET)
        .uri(format!(
            "/api/v1/issues/{}/attachments/{}?inline=true",
            issue.issue.id, att.id
        ))
        .header("authorization", format!("Bearer {}", TEST_TOKEN))
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get("content-disposition").unwrap(),
        "inline; filename=\"notes.txt\""
    );

    // Upload SVG and ensure inline=true still forces attachment disposition (XSS defense)
    let svg_mp = build_multipart_body(
        boundary,
        &[],
        "xss.svg",
        "image/svg+xml",
        b"<svg><script>alert(1)</script></svg>",
    );
    let (status, body) = send_multipart(
        &app,
        &format!("/api/v1/issues/{}/attachments", issue.issue.id),
        TEST_TOKEN,
        boundary,
        svg_mp,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let svg_att: IssueAttachment = parse(&body);
    let req = Request::builder()
        .method(Method::GET)
        .uri(format!(
            "/api/v1/issues/{}/attachments/{}?inline=true",
            issue.issue.id, svg_att.id
        ))
        .header("authorization", format!("Bearer {}", TEST_TOKEN))
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(
        resp.headers().get("content-disposition").unwrap(),
        "attachment; filename=\"xss.svg\""
    );

    // Create read-only token: can list/download, cannot upload/delete
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/tokens",
        Some(TEST_TOKEN),
        Some(json!({ "name": "ro-att", "scope": "read" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let ro: CreateTokenResponse = parse(&body);

    let (status, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/issues/{}/attachments/{}", issue.issue.id, att.id),
        Some(&ro.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let denied_mp = build_multipart_body(boundary, &[], "a.txt", "text/plain", b"x");
    let (status, _) = send_multipart(
        &app,
        &format!("/api/v1/issues/{}/attachments", issue.issue.id),
        &ro.token,
        boundary,
        denied_mp,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/issues/{}/attachments/{}", issue.issue.id, att.id),
        Some(&ro.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Delete attachment -> 204 and blob removed from disk
    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/issues/{}/attachments/{}", issue.issue.id, att.id),
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!disk_path.exists());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn attachments_size_limit_and_cascade_cleanup() {
    let tmp_dir = std::env::temp_dir().join(format!(
        "tl-test-att-lim-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let pool = db::init_pool(":memory:").await.unwrap();
    let app = build_router(
        AppState::new(pool, TEST_TOKEN)
            .with_attachments_dir(tmp_dir.clone())
            .with_max_attachment_bytes(16),
    );

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(TEST_TOKEN),
        Some(json!({ "id": "lim", "prefix": "lim" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/lim/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Issue 1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let issue1: IssueDetail = parse(&body);

    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects/lim/issues",
        Some(TEST_TOKEN),
        Some(json!({ "title": "Issue 2" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let issue2: IssueDetail = parse(&body);

    let boundary = "tltestlimboundary";

    // Over limit (20 bytes > 16) -> 413 Payload Too Large
    let big_mp = build_multipart_body(boundary, &[], "big.bin", "application/octet-stream", &[b'A'; 20]);
    let (status, _) = send_multipart(
        &app,
        &format!("/api/v1/issues/{}/attachments", issue1.issue.id),
        TEST_TOKEN,
        boundary,
        big_mp,
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);

    // Within limit (10 bytes <= 16) on issue 1 -> delete issue 1 cleans disk blob
    let ok_mp1 = build_multipart_body(boundary, &[], "ok1.bin", "application/octet-stream", b"0123456789");
    let (status, body) = send_multipart(
        &app,
        &format!("/api/v1/issues/{}/attachments", issue1.issue.id),
        TEST_TOKEN,
        boundary,
        ok_mp1,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let att1: IssueAttachment = parse(&body);
    let path1 = tmp_dir.join(&att1.id[..2]).join(&att1.id);
    assert!(path1.exists());

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/issues/{}", issue1.issue.id),
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!path1.exists());

    // Upload on issue 2 -> delete project cleans disk blob
    let ok_mp2 = build_multipart_body(boundary, &[], "ok2.bin", "application/octet-stream", b"abcdefghij");
    let (status, body) = send_multipart(
        &app,
        &format!("/api/v1/issues/{}/attachments", issue2.issue.id),
        TEST_TOKEN,
        boundary,
        ok_mp2,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let att2: IssueAttachment = parse(&body);
    let path2 = tmp_dir.join(&att2.id[..2]).join(&att2.id);
    assert!(path2.exists());

    let (status, _) = send_json(
        &app,
        Method::DELETE,
        "/api/v1/projects/lim",
        Some(TEST_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!path2.exists());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
