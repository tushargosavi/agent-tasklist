use crate::error::AppError;
use chrono::{DateTime, Utc};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{QueryBuilder, Row, Sqlite, SqlitePool};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::str::FromStr;
use tl_core::*;

pub async fn init_pool(db_path: &str) -> Result<SqlitePool, sqlx::Error> {
    let is_memory = db_path == ":memory:" || db_path == "sqlite::memory:";
    let options = if is_memory {
        SqliteConnectOptions::new()
            .in_memory(true)
            .foreign_keys(true)
    } else {
        SqliteConnectOptions::new()
            .filename(db_path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true)
    };

    let pool = SqlitePoolOptions::new()
        .max_connections(if is_memory { 1 } else { 5 })
        .connect_with(options)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

fn parse_dt(s: &str) -> Result<DateTime<Utc>, AppError> {
    DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| AppError::Internal(format!("invalid timestamp in db: {}", e)))
}

fn row_to_project(row: &sqlx::sqlite::SqliteRow) -> Result<Project, AppError> {
    Ok(Project {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        prefix: row.try_get("prefix")?,
        description: row.try_get("description")?,
        created_at: parse_dt(row.try_get("created_at")?)?,
        updated_at: parse_dt(row.try_get("updated_at")?)?,
    })
}

fn row_to_issue(
    row: &sqlx::sqlite::SqliteRow,
    tags: Vec<String>,
    metadata: BTreeMap<String, String>,
) -> Result<Issue, AppError> {
    let type_str: String = row.try_get("issue_type")?;
    let state_str: String = row.try_get("state")?;
    let priority_i64: i64 = row.try_get("priority")?;
    let closed_str: Option<String> = row.try_get("closed_at")?;
    let claim_expires_str: Option<String> = row.try_get("claim_expires_at").ok().flatten();

    Ok(Issue {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        title: row.try_get("title")?,
        description: row.try_get("description")?,
        issue_type: IssueType::from_str(&type_str)
            .map_err(|e| AppError::Internal(format!("corrupt issue_type: {}", e)))?,
        state: IssueState::from_str(&state_str)
            .map_err(|e| AppError::Internal(format!("corrupt state: {}", e)))?,
        priority: priority_i64 as u8,
        assignee: row.try_get("assignee")?,
        created_by: row.try_get("created_by").ok().flatten(),
        external_ref: row.try_get("external_ref").ok().flatten(),
        source_repo: row.try_get("source_repo").ok().flatten(),
        discovered_from_session: row.try_get("discovered_from_session").ok().flatten(),
        claim_expires_at: claim_expires_str.as_deref().map(parse_dt).transpose()?,
        pr_id: row.try_get("pr_id")?,
        pr_url: row.try_get("pr_url")?,
        tags,
        metadata,
        created_at: parse_dt(row.try_get("created_at")?)?,
        updated_at: parse_dt(row.try_get("updated_at")?)?,
        closed_at: closed_str.as_deref().map(parse_dt).transpose()?,
    })
}

fn normalize_tags(tags: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for t in tags {
        let cleaned = t.trim().to_ascii_lowercase();
        if !cleaned.is_empty() && seen.insert(cleaned.clone()) {
            out.push(cleaned);
        }
    }
    out.sort();
    out
}

async fn load_tags_map(
    pool: &SqlitePool,
    issue_ids: &[String],
) -> Result<HashMap<String, Vec<String>>, AppError> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    if issue_ids.is_empty() {
        return Ok(map);
    }

    let mut qb: QueryBuilder<Sqlite> =
        QueryBuilder::new("SELECT issue_id, tag FROM issue_tags WHERE issue_id IN (");
    let mut sep = qb.separated(", ");
    for id in issue_ids {
        sep.push_bind(id);
    }
    sep.push_unseparated(") ORDER BY tag ASC");

    let rows = qb.build().fetch_all(pool).await?;
    for row in rows {
        let issue_id: String = row.try_get("issue_id")?;
        let tag: String = row.try_get("tag")?;
        map.entry(issue_id).or_default().push(tag);
    }
    Ok(map)
}

async fn load_metadata_map(
    pool: &SqlitePool,
    issue_ids: &[String],
) -> Result<HashMap<String, BTreeMap<String, String>>, AppError> {
    let mut map: HashMap<String, BTreeMap<String, String>> = HashMap::new();
    if issue_ids.is_empty() {
        return Ok(map);
    }

    let mut qb: QueryBuilder<Sqlite> =
        QueryBuilder::new("SELECT issue_id, key, value FROM issue_metadata WHERE issue_id IN (");
    let mut sep = qb.separated(", ");
    for id in issue_ids {
        sep.push_bind(id);
    }
    sep.push_unseparated(") ORDER BY key ASC");

    let rows = qb.build().fetch_all(pool).await?;
    for row in rows {
        let issue_id: String = row.try_get("issue_id")?;
        let key: String = row.try_get("key")?;
        let value: String = row.try_get("value")?;
        map.entry(issue_id).or_default().insert(key, value);
    }
    Ok(map)
}

fn clean_opt_str(val: Option<String>) -> Option<String> {
    val.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn validate_metadata_entries(entries: &BTreeMap<String, String>) -> Result<(), AppError> {
    for key in entries.keys() {
        validate_meta_key(key).map_err(AppError::BadRequest)?;
    }
    Ok(())
}

fn apply_meta_filters(qb: &mut QueryBuilder<'_, Sqlite>, raw: &str) -> Result<(), AppError> {
    for part in raw.split(',') {
        let item = part.trim();
        if item.is_empty() {
            continue;
        }
        if let Some((k, v)) = item.split_once('=') {
            let key = k.trim();
            validate_meta_key(key).map_err(AppError::BadRequest)?;
            qb.push(" AND EXISTS (SELECT 1 FROM issue_metadata m WHERE m.issue_id = i.id AND m.key = ");
            qb.push_bind(key.to_string());
            qb.push(" AND m.value = ");
            qb.push_bind(v.to_string());
            qb.push(")");
        } else {
            validate_meta_key(item).map_err(AppError::BadRequest)?;
            qb.push(" AND EXISTS (SELECT 1 FROM issue_metadata m WHERE m.issue_id = i.id AND m.key = ");
            qb.push_bind(item.to_string());
            qb.push(")");
        }
    }
    Ok(())
}

async fn ensure_project_exists(pool: &SqlitePool, project_id: &str) -> Result<(), AppError> {
    let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM projects WHERE id = ?1")
        .bind(project_id)
        .fetch_optional(pool)
        .await?;
    if exists.is_none() {
        return Err(AppError::NotFound(format!(
            "project '{}' not found",
            project_id
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Projects
// ---------------------------------------------------------------------------

pub async fn create_project(
    pool: &SqlitePool,
    req: CreateProjectRequest,
) -> Result<Project, AppError> {
    validate_slug(&req.id).map_err(AppError::BadRequest)?;
    let prefix = req
        .prefix
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_prefix_for_slug(&req.id));
    validate_slug(&prefix).map_err(|e| AppError::BadRequest(format!("invalid prefix: {}", e)))?;

    let name = req
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&req.id)
        .to_string();

    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "INSERT INTO projects (id, name, prefix, description, next_issue_seq, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 1, ?5, ?5)",
    )
    .bind(&req.id)
    .bind(&name)
    .bind(&prefix)
    .bind(&req.description)
    .bind(&now)
    .execute(pool)
    .await;

    match res {
        Ok(_) => get_project(pool, &req.id).await,
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => Err(
            AppError::Conflict(format!("project '{}' already exists", req.id)),
        ),
        Err(e) => Err(AppError::Database(e)),
    }
}

pub async fn list_projects(pool: &SqlitePool) -> Result<Vec<Project>, AppError> {
    let rows = sqlx::query("SELECT * FROM projects ORDER BY created_at ASC")
        .fetch_all(pool)
        .await?;
    rows.iter().map(row_to_project).collect()
}

pub async fn get_project(pool: &SqlitePool, id: &str) -> Result<Project, AppError> {
    let row = sqlx::query("SELECT * FROM projects WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("project '{}' not found", id)))?;
    row_to_project(&row)
}

pub async fn delete_project(pool: &SqlitePool, id: &str) -> Result<(), AppError> {
    let res = sqlx::query("DELETE FROM projects WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("project '{}' not found", id)));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Issues
// ---------------------------------------------------------------------------

pub async fn create_issue(
    pool: &SqlitePool,
    project_id: &str,
    req: CreateIssueRequest,
) -> Result<IssueDetail, AppError> {
    let title = req.title.trim();
    if title.is_empty() {
        return Err(AppError::BadRequest("title cannot be empty".to_string()));
    }
    let priority = req.priority.unwrap_or(DEFAULT_PRIORITY);
    validate_priority(priority).map_err(AppError::BadRequest)?;
    validate_metadata_entries(&req.metadata)?;

    let issue_type = req.issue_type.unwrap_or_default();
    let state = req.state.unwrap_or_default();
    let custom_id = clean_opt_str(req.id);
    if let Some(ref cid) = custom_id {
        validate_issue_id(cid).map_err(AppError::BadRequest)?;
    }
    let created_by = clean_opt_str(req.created_by);
    let external_ref = clean_opt_str(req.external_ref);
    let source_repo = clean_opt_str(req.source_repo);
    let discovered_from_session = clean_opt_str(req.discovered_from_session);
    let pr_id = clean_opt_str(req.pr_id);
    let pr_url = clean_opt_str(req.pr_url);
    let now = Utc::now().to_rfc3339();
    let closed_at = if state.is_terminal() {
        Some(now.clone())
    } else {
        None
    };

    let mut tx = pool.begin().await?;

    let issue_id = if let Some(cid) = custom_id {
        let proj_exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM projects WHERE id = ?1")
            .bind(project_id)
            .fetch_optional(&mut *tx)
            .await?;
        if proj_exists.is_none() {
            return Err(AppError::NotFound(format!(
                "project '{}' not found",
                project_id
            )));
        }
        cid
    } else {
        let proj_row = sqlx::query(
            "UPDATE projects
             SET next_issue_seq = next_issue_seq + 1, updated_at = ?1
             WHERE id = ?2
             RETURNING prefix, next_issue_seq - 1 AS seq",
        )
        .bind(&now)
        .bind(project_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("project '{}' not found", project_id)))?;

        let prefix: String = proj_row.try_get("prefix")?;
        let seq: i64 = proj_row.try_get("seq")?;
        format!("{}-{}", prefix, seq)
    };

    let insert_res = sqlx::query(
        "INSERT INTO issues (id, project_id, title, description, issue_type, state, priority, assignee, created_by, external_ref, source_repo, discovered_from_session, pr_id, pr_url, created_at, updated_at, closed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15, ?16)",
    )
    .bind(&issue_id)
    .bind(project_id)
    .bind(title)
    .bind(&req.description)
    .bind(issue_type.as_str())
    .bind(state.as_str())
    .bind(priority as i64)
    .bind(&req.assignee)
    .bind(&created_by)
    .bind(&external_ref)
    .bind(&source_repo)
    .bind(&discovered_from_session)
    .bind(&pr_id)
    .bind(&pr_url)
    .bind(&now)
    .bind(&closed_at)
    .execute(&mut *tx)
    .await;

    if let Err(e) = insert_res {
        return match e {
            sqlx::Error::Database(db_err) if db_err.is_unique_violation() => Err(
                AppError::Conflict(format!("issue '{}' already exists", issue_id)),
            ),
            other => Err(AppError::Database(other)),
        };
    }

    for tag in normalize_tags(&req.tags) {
        sqlx::query("INSERT OR IGNORE INTO issue_tags (issue_id, tag) VALUES (?1, ?2)")
            .bind(&issue_id)
            .bind(&tag)
            .execute(&mut *tx)
            .await?;
    }

    for (k, v) in &req.metadata {
        sqlx::query(
            "INSERT INTO issue_metadata (issue_id, key, value) VALUES (?1, ?2, ?3)
             ON CONFLICT(issue_id, key) DO UPDATE SET value = excluded.value",
        )
        .bind(&issue_id)
        .bind(k)
        .bind(v)
        .execute(&mut *tx)
        .await?;
    }

    if let Some(parent_id) = req.parent_id {
        ensure_issue_exists_tx(&mut tx, &parent_id).await?;
        sqlx::query(
            "INSERT OR IGNORE INTO issue_relations (from_issue_id, to_issue_id, relation_type, created_at)
             VALUES (?1, ?2, 'parent', ?3)",
        )
        .bind(&issue_id)
        .bind(&parent_id)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    for blocker_id in req.blocked_by {
        ensure_issue_exists_tx(&mut tx, &blocker_id).await?;
        sqlx::query(
            "INSERT OR IGNORE INTO issue_relations (from_issue_id, to_issue_id, relation_type, created_at)
             VALUES (?1, ?2, 'blocked_by', ?3)",
        )
        .bind(&issue_id)
        .bind(&blocker_id)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    for source_id in req.discovered_from {
        ensure_issue_exists_tx(&mut tx, &source_id).await?;
        sqlx::query(
            "INSERT OR IGNORE INTO issue_relations (from_issue_id, to_issue_id, relation_type, created_at)
             VALUES (?1, ?2, 'discovered_from', ?3)",
        )
        .bind(&issue_id)
        .bind(&source_id)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    get_issue_detail(pool, &issue_id).await
}

async fn ensure_issue_exists_tx(
    tx: &mut sqlx::Transaction<'_, Sqlite>,
    issue_id: &str,
) -> Result<(), AppError> {
    let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM issues WHERE id = ?1")
        .bind(issue_id)
        .fetch_optional(&mut **tx)
        .await?;
    if exists.is_none() {
        return Err(AppError::NotFound(format!("issue '{}' not found", issue_id)));
    }
    Ok(())
}

pub async fn get_issue_detail(pool: &SqlitePool, id: &str) -> Result<IssueDetail, AppError> {
    let row = sqlx::query("SELECT * FROM issues WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("issue '{}' not found", id)))?;

    let ids = [id.to_string()];
    let mut tags_map = load_tags_map(pool, &ids).await?;
    let tags = tags_map.remove(id).unwrap_or_default();
    let mut meta_map = load_metadata_map(pool, &ids).await?;
    let metadata = meta_map.remove(id).unwrap_or_default();
    let issue = row_to_issue(&row, tags, metadata)?;

    let rel_rows = sqlx::query(
        "SELECT from_issue_id, to_issue_id, relation_type, created_at
         FROM issue_relations
         WHERE from_issue_id = ?1 OR to_issue_id = ?1
         ORDER BY created_at ASC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let mut relations = Vec::with_capacity(rel_rows.len());
    for r in rel_rows {
        let rtype: String = r.try_get("relation_type")?;
        relations.push(IssueRelation {
            from_issue_id: r.try_get("from_issue_id")?,
            to_issue_id: r.try_get("to_issue_id")?,
            relation_type: RelationType::from_str(&rtype)
                .map_err(|e| AppError::Internal(format!("corrupt relation_type: {}", e)))?,
            created_at: parse_dt(r.try_get("created_at")?)?,
        });
    }

    let log_rows = sqlx::query(
        "SELECT id, issue_id, author, message, created_at
         FROM issue_logs
         WHERE issue_id = ?1
         ORDER BY created_at ASC, id ASC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let mut logs = Vec::with_capacity(log_rows.len());
    for r in log_rows {
        logs.push(SessionLog {
            id: r.try_get("id")?,
            issue_id: r.try_get("issue_id")?,
            author: r.try_get("author")?,
            message: r.try_get("message")?,
            created_at: parse_dt(r.try_get("created_at")?)?,
        });
    }

    let commit_rows = sqlx::query(
        "SELECT id, issue_id, branch, sha, message, created_at
         FROM issue_commits
         WHERE issue_id = ?1
         ORDER BY created_at ASC, id ASC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let mut commits = Vec::with_capacity(commit_rows.len());
    for r in commit_rows {
        commits.push(CommitRef {
            id: r.try_get("id")?,
            issue_id: r.try_get("issue_id")?,
            branch: r.try_get("branch")?,
            sha: r.try_get("sha")?,
            message: r.try_get("message")?,
            created_at: parse_dt(r.try_get("created_at")?)?,
        });
    }

    let session_rows = sqlx::query(
        "SELECT id, issue_id, session_id, machine_name, author, summary, created_at
         FROM issue_sessions
         WHERE issue_id = ?1
         ORDER BY created_at ASC, id ASC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let mut sessions = Vec::with_capacity(session_rows.len());
    for r in session_rows {
        sessions.push(IssueSession {
            id: r.try_get("id")?,
            issue_id: r.try_get("issue_id")?,
            session_id: r.try_get("session_id")?,
            machine_name: r.try_get("machine_name")?,
            author: r.try_get("author")?,
            summary: r.try_get("summary")?,
            created_at: parse_dt(r.try_get("created_at")?)?,
        });
    }

    let attachments = list_attachments(pool, id).await?;

    Ok(IssueDetail {
        issue,
        relations,
        logs,
        commits,
        sessions,
        attachments,
    })
}

fn build_fts_query(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split_whitespace()
        .filter_map(|tok| {
            let cleaned = tok.replace('"', "").trim().to_string();
            if cleaned.is_empty() {
                None
            } else {
                Some(format!("\"{}\"*", cleaned))
            }
        })
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" AND "))
    }
}

pub async fn list_issues(
    pool: &SqlitePool,
    project_id: &str,
    query: ListIssuesQuery,
) -> Result<Vec<Issue>, AppError> {
    ensure_project_exists(pool, project_id).await?;

    let mut qb: QueryBuilder<Sqlite> =
        QueryBuilder::new("SELECT i.* FROM issues i WHERE i.project_id = ");
    qb.push_bind(project_id);

    if let Some(state) = query.state {
        qb.push(" AND i.state = ");
        qb.push_bind(state.as_str().to_string());
    } else if !query.include_closed.unwrap_or(false) {
        qb.push(" AND i.state NOT IN ('done', 'closed', 'cancelled')");
    }

    if let Some(issue_type) = query.issue_type {
        qb.push(" AND i.issue_type = ");
        qb.push_bind(issue_type.as_str().to_string());
    }

    if let Some(priority) = query.priority {
        validate_priority(priority).map_err(AppError::BadRequest)?;
        qb.push(" AND i.priority = ");
        qb.push_bind(priority as i64);
    }
    if let Some(min_p) = query.min_priority {
        validate_priority(min_p).map_err(AppError::BadRequest)?;
        qb.push(" AND i.priority >= ");
        qb.push_bind(min_p as i64);
    }
    if let Some(max_p) = query.max_priority {
        validate_priority(max_p).map_err(AppError::BadRequest)?;
        qb.push(" AND i.priority <= ");
        qb.push_bind(max_p as i64);
    }

    if let Some(assignee) = query.assignee {
        qb.push(" AND i.assignee = ");
        qb.push_bind(assignee);
    } else if query.unassigned.unwrap_or(false) {
        qb.push(" AND i.assignee IS NULL");
    }

    if let Some(created_by) = query.created_by {
        qb.push(" AND i.created_by = ");
        qb.push_bind(created_by.trim().to_string());
    }

    if let Some(source_repo) = query.source_repo {
        qb.push(" AND i.source_repo = ");
        qb.push_bind(source_repo.trim().to_string());
    }

    if let Some(discovered_from_session) = query.discovered_from_session {
        qb.push(" AND i.discovered_from_session = ");
        qb.push_bind(discovered_from_session.trim().to_string());
    }

    if let Some(tag) = query.tag {
        qb.push(" AND EXISTS (SELECT 1 FROM issue_tags t WHERE t.issue_id = i.id AND t.tag = ");
        qb.push_bind(tag.trim().to_ascii_lowercase());
        qb.push(")");
    }

    if let Some(pr_id) = query.pr_id {
        qb.push(" AND i.pr_id = ");
        qb.push_bind(pr_id.trim().to_string());
    }

    if let Some(session_id) = query.session_id {
        qb.push(" AND EXISTS (SELECT 1 FROM issue_sessions s WHERE s.issue_id = i.id AND s.session_id = ");
        qb.push_bind(session_id.trim().to_string());
        qb.push(")");
    }

    if let Some(machine_name) = query.machine_name {
        qb.push(" AND EXISTS (SELECT 1 FROM issue_sessions s WHERE s.issue_id = i.id AND s.machine_name = ");
        qb.push_bind(machine_name.trim().to_string());
        qb.push(")");
    }

    if let Some(meta) = query.meta {
        apply_meta_filters(&mut qb, &meta)?;
    }

    let mut fts_rank_query: Option<String> = None;
    if let Some(q) = query.q {
        let trimmed = q.trim();
        if !trimmed.is_empty() {
            let pattern = format!("%{}%", trimmed);
            if let Some(fts_q) = build_fts_query(trimmed) {
                fts_rank_query = Some(fts_q.clone());
                qb.push(
                    " AND (EXISTS (SELECT 1 FROM issue_search_fts WHERE issue_id = i.id AND issue_search_fts MATCH ",
                );
                qb.push_bind(fts_q);
                qb.push(") OR i.title LIKE ");
                qb.push_bind(pattern.clone());
                qb.push(" OR COALESCE(i.description, '') LIKE ");
                qb.push_bind(pattern);
                qb.push(")");
            } else {
                qb.push(" AND (i.title LIKE ");
                qb.push_bind(pattern.clone());
                qb.push(" OR COALESCE(i.description, '') LIKE ");
                qb.push_bind(pattern);
                qb.push(")");
            }
        }
    }

    let limit = query.limit.unwrap_or(100).min(500) as i64;
    let offset = query.offset.unwrap_or(0) as i64;
    if let Some(fts_q) = fts_rank_query {
        qb.push(
            " ORDER BY COALESCE((SELECT MIN(rank) FROM issue_search_fts WHERE issue_id = i.id AND issue_search_fts MATCH ",
        );
        qb.push_bind(fts_q);
        qb.push("), 0.0) ASC, i.priority ASC, i.created_at ASC LIMIT ");
    } else {
        qb.push(" ORDER BY i.priority ASC, i.created_at ASC LIMIT ");
    }
    qb.push_bind(limit);
    qb.push(" OFFSET ");
    qb.push_bind(offset);

    let rows = qb.build().fetch_all(pool).await?;
    hydrate_issues(pool, rows).await
}

pub async fn ready_issues(
    pool: &SqlitePool,
    project_id: &str,
    query: ReadyIssuesQuery,
) -> Result<Vec<Issue>, AppError> {
    ensure_project_exists(pool, project_id).await?;
    let _ = reap_expired_claims(pool).await?;

    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        "SELECT i.* FROM issues i
         WHERE i.project_id = ",
    );
    qb.push_bind(project_id);
    qb.push(
        " AND i.state = 'open'
          AND i.assignee IS NULL
          AND NOT EXISTS (
              SELECT 1 FROM issue_relations r
              JOIN issues blocker ON blocker.id = r.to_issue_id
              WHERE r.from_issue_id = i.id
                AND r.relation_type = 'blocked_by'
                AND blocker.state NOT IN ('done', 'closed', 'cancelled')
          )",
    );

    if let Some(issue_type) = query.issue_type {
        qb.push(" AND i.issue_type = ");
        qb.push_bind(issue_type.as_str().to_string());
    }

    if let Some(tag) = query.tag {
        qb.push(" AND EXISTS (SELECT 1 FROM issue_tags t WHERE t.issue_id = i.id AND t.tag = ");
        qb.push_bind(tag.trim().to_ascii_lowercase());
        qb.push(")");
    }

    if let Some(meta) = query.meta {
        apply_meta_filters(&mut qb, &meta)?;
    }

    let limit = query.limit.unwrap_or(10).min(100) as i64;
    qb.push(" ORDER BY i.priority ASC, i.created_at ASC LIMIT ");
    qb.push_bind(limit);

    let rows = qb.build().fetch_all(pool).await?;
    hydrate_issues(pool, rows).await
}

pub async fn get_project_graph(
    pool: &SqlitePool,
    project_id: &str,
) -> Result<ProjectGraph, AppError> {
    ensure_project_exists(pool, project_id).await?;

    let rows = sqlx::query(
        "SELECT * FROM issues WHERE project_id = ?1 ORDER BY priority ASC, created_at ASC",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    let issues = hydrate_issues(pool, rows).await?;

    let rel_rows = sqlx::query(
        "SELECT DISTINCT r.from_issue_id, r.to_issue_id, r.relation_type, r.created_at
         FROM issue_relations r
         LEFT JOIN issues f ON f.id = r.from_issue_id
         LEFT JOIN issues t ON t.id = r.to_issue_id
         WHERE f.project_id = ?1 OR t.project_id = ?1
         ORDER BY r.created_at ASC",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await?;

    let mut relations = Vec::with_capacity(rel_rows.len());
    for r in rel_rows {
        let rtype: String = r.try_get("relation_type")?;
        relations.push(IssueRelation {
            from_issue_id: r.try_get("from_issue_id")?,
            to_issue_id: r.try_get("to_issue_id")?,
            relation_type: RelationType::from_str(&rtype)
                .map_err(|e| AppError::Internal(format!("corrupt relation_type: {}", e)))?,
            created_at: parse_dt(r.try_get("created_at")?)?,
        });
    }

    Ok(ProjectGraph {
        project_id: project_id.to_string(),
        issues,
        relations,
    })
}

async fn hydrate_issues(
    pool: &SqlitePool,
    rows: Vec<sqlx::sqlite::SqliteRow>,
) -> Result<Vec<Issue>, AppError> {
    let ids: Vec<String> = rows
        .iter()
        .map(|r| r.try_get("id"))
        .collect::<Result<_, _>>()?;
    let mut tags_map = load_tags_map(pool, &ids).await?;
    let mut meta_map = load_metadata_map(pool, &ids).await?;

    let mut issues = Vec::with_capacity(rows.len());
    for row in rows {
        let id: String = row.try_get("id")?;
        let tags = tags_map.remove(&id).unwrap_or_default();
        let metadata = meta_map.remove(&id).unwrap_or_default();
        issues.push(row_to_issue(&row, tags, metadata)?);
    }
    Ok(issues)
}

pub async fn update_issue(
    pool: &SqlitePool,
    id: &str,
    req: UpdateIssueRequest,
) -> Result<IssueDetail, AppError> {
    let mut tx = pool.begin().await?;

    let row = sqlx::query("SELECT * FROM issues WHERE id = ?1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("issue '{}' not found", id)))?;

    let current = row_to_issue(&row, Vec::new(), BTreeMap::new())?;

    let title = match req.title {
        Some(t) => {
            let trimmed = t.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest("title cannot be empty".to_string()));
            }
            trimmed
        }
        None => current.title,
    };

    let description = match req.description {
        Some(d) => d,
        None => current.description,
    };

    let issue_type = req.issue_type.unwrap_or(current.issue_type);
    let priority = match req.priority {
        Some(p) => {
            validate_priority(p).map_err(AppError::BadRequest)?;
            p
        }
        None => current.priority,
    };

    let assignee = match req.assignee {
        Some(a) => a,
        None => current.assignee,
    };

    let created_by = match req.created_by {
        Some(c) => clean_opt_str(c),
        None => current.created_by,
    };

    let external_ref = match req.external_ref {
        Some(e) => clean_opt_str(e),
        None => current.external_ref,
    };

    let source_repo = match req.source_repo {
        Some(r) => clean_opt_str(r),
        None => current.source_repo,
    };

    let discovered_from_session = match req.discovered_from_session {
        Some(s) => clean_opt_str(s),
        None => current.discovered_from_session,
    };

    let pr_id = match req.pr_id {
        Some(p) => clean_opt_str(p),
        None => current.pr_id,
    };

    let pr_url = match req.pr_url {
        Some(u) => clean_opt_str(u),
        None => current.pr_url,
    };

    if let Some(ref replace_meta) = req.metadata {
        validate_metadata_entries(replace_meta)?;
    }
    validate_metadata_entries(&req.set_metadata)?;

    let now = Utc::now();
    let now_str = now.to_rfc3339();

    let (state, closed_at_str) = match req.state {
        Some(new_state) => {
            let closed = if new_state.is_terminal() {
                Some(
                    current
                        .closed_at
                        .map(|dt| dt.to_rfc3339())
                        .unwrap_or_else(|| now_str.clone()),
                )
            } else {
                None
            };
            (new_state, closed)
        }
        None => (
            current.state,
            current.closed_at.map(|dt| dt.to_rfc3339()),
        ),
    };

    let clear_lease = assignee.is_none() || state.is_terminal();
    let claim_expires_str = if clear_lease {
        None
    } else {
        current.claim_expires_at.map(|dt| dt.to_rfc3339())
    };

    sqlx::query(
        "UPDATE issues
         SET title = ?1, description = ?2, issue_type = ?3, state = ?4,
             priority = ?5, assignee = ?6, created_by = ?7, external_ref = ?8,
             source_repo = ?9, discovered_from_session = ?10, pr_id = ?11, pr_url = ?12,
             updated_at = ?13, closed_at = ?14, claim_expires_at = ?15
         WHERE id = ?16",
    )
    .bind(&title)
    .bind(&description)
    .bind(issue_type.as_str())
    .bind(state.as_str())
    .bind(priority as i64)
    .bind(&assignee)
    .bind(&created_by)
    .bind(&external_ref)
    .bind(&source_repo)
    .bind(&discovered_from_session)
    .bind(&pr_id)
    .bind(&pr_url)
    .bind(&now_str)
    .bind(&closed_at_str)
    .bind(&claim_expires_str)
    .bind(id)
    .execute(&mut *tx)
    .await?;

    if let Some(replace_tags) = req.tags {
        sqlx::query("DELETE FROM issue_tags WHERE issue_id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for tag in normalize_tags(&replace_tags) {
            sqlx::query("INSERT OR IGNORE INTO issue_tags (issue_id, tag) VALUES (?1, ?2)")
                .bind(id)
                .bind(&tag)
                .execute(&mut *tx)
                .await?;
        }
    }

    for tag in normalize_tags(&req.add_tags) {
        sqlx::query("INSERT OR IGNORE INTO issue_tags (issue_id, tag) VALUES (?1, ?2)")
            .bind(id)
            .bind(&tag)
            .execute(&mut *tx)
            .await?;
    }

    for tag in normalize_tags(&req.remove_tags) {
        sqlx::query("DELETE FROM issue_tags WHERE issue_id = ?1 AND tag = ?2")
            .bind(id)
            .bind(&tag)
            .execute(&mut *tx)
            .await?;
    }

    if let Some(replace_meta) = req.metadata {
        sqlx::query("DELETE FROM issue_metadata WHERE issue_id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for (k, v) in replace_meta {
            sqlx::query(
                "INSERT INTO issue_metadata (issue_id, key, value) VALUES (?1, ?2, ?3)
                 ON CONFLICT(issue_id, key) DO UPDATE SET value = excluded.value",
            )
            .bind(id)
            .bind(&k)
            .bind(&v)
            .execute(&mut *tx)
            .await?;
        }
    }

    for (k, v) in req.set_metadata {
        sqlx::query(
            "INSERT INTO issue_metadata (issue_id, key, value) VALUES (?1, ?2, ?3)
             ON CONFLICT(issue_id, key) DO UPDATE SET value = excluded.value",
        )
        .bind(id)
        .bind(&k)
        .bind(&v)
        .execute(&mut *tx)
        .await?;
    }

    for k in req.remove_metadata {
        sqlx::query("DELETE FROM issue_metadata WHERE issue_id = ?1 AND key = ?2")
            .bind(id)
            .bind(k.trim())
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    get_issue_detail(pool, id).await
}

pub async fn delete_issue(pool: &SqlitePool, id: &str) -> Result<(), AppError> {
    let res = sqlx::query("DELETE FROM issues WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("issue '{}' not found", id)));
    }
    Ok(())
}

fn validate_ttl(ttl: u64) -> Result<chrono::Duration, AppError> {
    const MAX_TTL_SECS: u64 = 30 * 24 * 3600;
    if ttl == 0 || ttl > MAX_TTL_SECS {
        return Err(AppError::BadRequest(format!(
            "ttl_seconds must be between 1 and {}",
            MAX_TTL_SECS
        )));
    }
    Ok(chrono::Duration::seconds(ttl as i64))
}

pub async fn reap_expired_claims(pool: &SqlitePool) -> Result<Vec<(String, String)>, AppError> {
    let now_str = Utc::now().to_rfc3339();
    let rows = sqlx::query(
        "UPDATE issues
         SET assignee = NULL,
             claim_expires_at = NULL,
             state = CASE WHEN state = 'processing' THEN 'open' ELSE state END,
             updated_at = ?1
         WHERE assignee IS NOT NULL
           AND claim_expires_at IS NOT NULL
           AND claim_expires_at <= ?1
           AND state NOT IN ('done', 'closed', 'cancelled')
         RETURNING project_id, id",
    )
    .bind(&now_str)
    .fetch_all(pool)
    .await?;

    let mut reaped = Vec::with_capacity(rows.len());
    for row in rows {
        let project_id: String = row.try_get("project_id")?;
        let id: String = row.try_get("id")?;
        reaped.push((project_id, id));
    }
    Ok(reaped)
}

pub async fn claim_issue(
    pool: &SqlitePool,
    id: &str,
    assignee: &str,
    ttl_seconds: Option<u64>,
) -> Result<IssueDetail, AppError> {
    let assignee = assignee.trim();
    if assignee.is_empty() {
        return Err(AppError::BadRequest("assignee cannot be empty".to_string()));
    }

    let now = Utc::now();
    let now_str = now.to_rfc3339();
    let expires_str = match ttl_seconds {
        Some(ttl) => Some((now + validate_ttl(ttl)?).to_rfc3339()),
        None => None,
    };

    let updated = sqlx::query(
        "UPDATE issues
         SET assignee = ?1,
             claim_expires_at = ?2,
             state = CASE WHEN state = 'open' THEN 'processing' ELSE state END,
             updated_at = ?3
         WHERE id = ?4
           AND (assignee IS NULL OR (claim_expires_at IS NOT NULL AND claim_expires_at <= ?3))",
    )
    .bind(assignee)
    .bind(&expires_str)
    .bind(&now_str)
    .bind(id)
    .execute(pool)
    .await?;

    if updated.rows_affected() == 0 {
        let existing: Option<Option<String>> =
            sqlx::query_scalar("SELECT assignee FROM issues WHERE id = ?1")
                .bind(id)
                .fetch_optional(pool)
                .await?;
        match existing {
            None => return Err(AppError::NotFound(format!("issue '{}' not found", id))),
            Some(Some(owner)) => {
                return Err(AppError::Conflict(format!(
                    "issue '{}' is already claimed by '{}'",
                    id, owner
                )));
            }
            Some(None) => {
                return Err(AppError::Conflict(format!(
                    "issue '{}' could not be claimed due to concurrent update",
                    id
                )));
            }
        }
    }

    get_issue_detail(pool, id).await
}

pub async fn heartbeat_claim(
    pool: &SqlitePool,
    id: &str,
    assignee: &str,
    ttl_seconds: Option<u64>,
) -> Result<IssueDetail, AppError> {
    let assignee = assignee.trim();
    if assignee.is_empty() {
        return Err(AppError::BadRequest("assignee cannot be empty".to_string()));
    }
    let ttl = validate_ttl(ttl_seconds.unwrap_or(600))?;
    let now = Utc::now();
    let now_str = now.to_rfc3339();
    let expires_str = (now + ttl).to_rfc3339();

    let updated = sqlx::query(
        "UPDATE issues
         SET claim_expires_at = ?1, updated_at = ?2
         WHERE id = ?3 AND assignee = ?4",
    )
    .bind(&expires_str)
    .bind(&now_str)
    .bind(id)
    .bind(assignee)
    .execute(pool)
    .await?;

    if updated.rows_affected() == 0 {
        let existing: Option<Option<String>> =
            sqlx::query_scalar("SELECT assignee FROM issues WHERE id = ?1")
                .bind(id)
                .fetch_optional(pool)
                .await?;
        match existing {
            None => return Err(AppError::NotFound(format!("issue '{}' not found", id))),
            Some(None) => {
                return Err(AppError::Conflict(format!(
                    "issue '{}' is not currently claimed",
                    id
                )));
            }
            Some(Some(owner)) => {
                return Err(AppError::Conflict(format!(
                    "issue '{}' is claimed by '{}', not '{}'",
                    id, owner, assignee
                )));
            }
        }
    }

    get_issue_detail(pool, id).await
}

pub async fn unclaim_issue(
    pool: &SqlitePool,
    id: &str,
    reopen: bool,
) -> Result<IssueDetail, AppError> {
    let now = Utc::now().to_rfc3339();
    let res = if reopen {
        sqlx::query(
            "UPDATE issues
             SET assignee = NULL,
                 claim_expires_at = NULL,
                 state = CASE WHEN state = 'processing' THEN 'open' ELSE state END,
                 updated_at = ?1
             WHERE id = ?2",
        )
        .bind(&now)
        .bind(id)
        .execute(pool)
        .await?
    } else {
        sqlx::query(
            "UPDATE issues SET assignee = NULL, claim_expires_at = NULL, updated_at = ?1 WHERE id = ?2",
        )
        .bind(&now)
        .bind(id)
        .execute(pool)
        .await?
    };

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("issue '{}' not found", id)));
    }

    get_issue_detail(pool, id).await
}

// ---------------------------------------------------------------------------
// Relations, Logs, Commits
// ---------------------------------------------------------------------------

pub async fn add_relation(
    pool: &SqlitePool,
    from_id: &str,
    req: RelationRequest,
) -> Result<IssueDetail, AppError> {
    if from_id == req.target_id {
        return Err(AppError::BadRequest(
            "an issue cannot relate to itself".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    ensure_issue_exists_tx(&mut tx, from_id).await?;
    ensure_issue_exists_tx(&mut tx, &req.target_id).await?;

    if matches!(
        req.relation_type,
        RelationType::Parent | RelationType::BlockedBy
    ) {
        let creates_cycle: Option<i64> = sqlx::query_scalar(
            "WITH RECURSIVE reach(id) AS (
                 SELECT to_issue_id FROM issue_relations
                 WHERE from_issue_id = ?1 AND relation_type = ?2
                 UNION
                 SELECT r.to_issue_id FROM issue_relations r
                 JOIN reach ON r.from_issue_id = reach.id
                 WHERE r.relation_type = ?2
             )
             SELECT 1 FROM reach WHERE id = ?3 LIMIT 1",
        )
        .bind(&req.target_id)
        .bind(req.relation_type.as_str())
        .bind(from_id)
        .fetch_optional(&mut *tx)
        .await?;

        if creates_cycle.is_some() {
            return Err(AppError::Conflict(format!(
                "adding '{}' relation from '{}' to '{}' would create a cycle",
                req.relation_type, from_id, req.target_id
            )));
        }
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT OR IGNORE INTO issue_relations (from_issue_id, to_issue_id, relation_type, created_at)
         VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(from_id)
    .bind(&req.target_id)
    .bind(req.relation_type.as_str())
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE issues SET updated_at = ?1 WHERE id = ?2")
        .bind(&now)
        .bind(from_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    get_issue_detail(pool, from_id).await
}

pub async fn remove_relation(
    pool: &SqlitePool,
    from_id: &str,
    req: RelationRequest,
) -> Result<IssueDetail, AppError> {
    let mut tx = pool.begin().await?;
    ensure_issue_exists_tx(&mut tx, from_id).await?;

    sqlx::query(
        "DELETE FROM issue_relations
         WHERE from_issue_id = ?1 AND to_issue_id = ?2 AND relation_type = ?3",
    )
    .bind(from_id)
    .bind(&req.target_id)
    .bind(req.relation_type.as_str())
    .execute(&mut *tx)
    .await?;

    let now = Utc::now().to_rfc3339();
    sqlx::query("UPDATE issues SET updated_at = ?1 WHERE id = ?2")
        .bind(&now)
        .bind(from_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    get_issue_detail(pool, from_id).await
}

pub async fn add_log(
    pool: &SqlitePool,
    issue_id: &str,
    req: AddLogRequest,
) -> Result<SessionLog, AppError> {
    let message = req.message.trim();
    if message.is_empty() {
        return Err(AppError::BadRequest(
            "log message cannot be empty".to_string(),
        ));
    }
    let author = req.author.trim();
    let author = if author.is_empty() { "unknown" } else { author };

    let mut tx = pool.begin().await?;
    ensure_issue_exists_tx(&mut tx, issue_id).await?;

    let now = Utc::now();
    let now_str = now.to_rfc3339();
    let res = sqlx::query(
        "INSERT INTO issue_logs (issue_id, author, message, created_at)
         VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(issue_id)
    .bind(author)
    .bind(message)
    .bind(&now_str)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE issues SET updated_at = ?1 WHERE id = ?2")
        .bind(&now_str)
        .bind(issue_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(SessionLog {
        id: res.last_insert_rowid(),
        issue_id: issue_id.to_string(),
        author: author.to_string(),
        message: message.to_string(),
        created_at: now,
    })
}

pub async fn add_commit(
    pool: &SqlitePool,
    issue_id: &str,
    req: AddCommitRequest,
) -> Result<CommitRef, AppError> {
    let sha = req.sha.trim();
    if sha.is_empty() {
        return Err(AppError::BadRequest("commit sha cannot be empty".to_string()));
    }

    let mut tx = pool.begin().await?;
    ensure_issue_exists_tx(&mut tx, issue_id).await?;

    let now = Utc::now();
    let now_str = now.to_rfc3339();
    let res = sqlx::query(
        "INSERT INTO issue_commits (issue_id, branch, sha, message, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )
    .bind(issue_id)
    .bind(&req.branch)
    .bind(sha)
    .bind(&req.message)
    .bind(&now_str)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE issues SET updated_at = ?1 WHERE id = ?2")
        .bind(&now_str)
        .bind(issue_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(CommitRef {
        id: res.last_insert_rowid(),
        issue_id: issue_id.to_string(),
        branch: req.branch,
        sha: sha.to_string(),
        message: req.message,
        created_at: now,
    })
}

pub async fn add_session(
    pool: &SqlitePool,
    issue_id: &str,
    req: AddSessionRequest,
) -> Result<IssueSession, AppError> {
    let session_id = req.session_id.trim();
    if session_id.is_empty() {
        return Err(AppError::BadRequest(
            "session_id cannot be empty".to_string(),
        ));
    }
    let machine_name = req.machine_name.trim();
    if machine_name.is_empty() {
        return Err(AppError::BadRequest(
            "machine_name cannot be empty".to_string(),
        ));
    }
    let author = req.author.trim();
    let author = if author.is_empty() { "unknown" } else { author };
    let summary = clean_opt_str(req.summary);

    let mut tx = pool.begin().await?;
    ensure_issue_exists_tx(&mut tx, issue_id).await?;

    let now = Utc::now();
    let now_str = now.to_rfc3339();
    let res = sqlx::query(
        "INSERT INTO issue_sessions (issue_id, session_id, machine_name, author, summary, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )
    .bind(issue_id)
    .bind(session_id)
    .bind(machine_name)
    .bind(author)
    .bind(&summary)
    .bind(&now_str)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE issues SET updated_at = ?1 WHERE id = ?2")
        .bind(&now_str)
        .bind(issue_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(IssueSession {
        id: res.last_insert_rowid(),
        issue_id: issue_id.to_string(),
        session_id: session_id.to_string(),
        machine_name: machine_name.to_string(),
        author: author.to_string(),
        summary,
        created_at: now,
    })
}

pub async fn set_metadata(
    pool: &SqlitePool,
    issue_id: &str,
    entries: BTreeMap<String, String>,
) -> Result<IssueDetail, AppError> {
    if entries.is_empty() {
        return Err(AppError::BadRequest(
            "metadata entries cannot be empty".to_string(),
        ));
    }
    validate_metadata_entries(&entries)?;

    let mut tx = pool.begin().await?;
    ensure_issue_exists_tx(&mut tx, issue_id).await?;

    for (k, v) in &entries {
        sqlx::query(
            "INSERT INTO issue_metadata (issue_id, key, value) VALUES (?1, ?2, ?3)
             ON CONFLICT(issue_id, key) DO UPDATE SET value = excluded.value",
        )
        .bind(issue_id)
        .bind(k)
        .bind(v)
        .execute(&mut *tx)
        .await?;
    }

    let now_str = Utc::now().to_rfc3339();
    sqlx::query("UPDATE issues SET updated_at = ?1 WHERE id = ?2")
        .bind(&now_str)
        .bind(issue_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    get_issue_detail(pool, issue_id).await
}

pub async fn delete_metadata(
    pool: &SqlitePool,
    issue_id: &str,
    key: &str,
) -> Result<IssueDetail, AppError> {
    let key = key.trim();
    validate_meta_key(key).map_err(AppError::BadRequest)?;

    let mut tx = pool.begin().await?;
    ensure_issue_exists_tx(&mut tx, issue_id).await?;

    sqlx::query("DELETE FROM issue_metadata WHERE issue_id = ?1 AND key = ?2")
        .bind(issue_id)
        .bind(key)
        .execute(&mut *tx)
        .await?;

    let now_str = Utc::now().to_rfc3339();
    sqlx::query("UPDATE issues SET updated_at = ?1 WHERE id = ?2")
        .bind(&now_str)
        .bind(issue_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    get_issue_detail(pool, issue_id).await
}

// ---------------------------------------------------------------------------
// API Tokens
// ---------------------------------------------------------------------------

pub fn hash_api_token(raw: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

fn row_to_token_info(row: &sqlx::sqlite::SqliteRow) -> Result<ApiTokenInfo, AppError> {
    let scope_str: String = row.try_get("scope")?;
    let last_used: Option<String> = row.try_get("last_used_at")?;
    let revoked: Option<String> = row.try_get("revoked_at")?;
    Ok(ApiTokenInfo {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        token_prefix: row.try_get("token_prefix")?,
        scope: TokenScope::from_str(&scope_str)
            .map_err(|e| AppError::Internal(format!("corrupt token scope: {}", e)))?,
        agent_name: row.try_get("agent_name")?,
        created_at: parse_dt(row.try_get("created_at")?)?,
        last_used_at: last_used.as_deref().map(parse_dt).transpose()?,
        revoked_at: revoked.as_deref().map(parse_dt).transpose()?,
    })
}

pub async fn create_api_token(
    pool: &SqlitePool,
    req: CreateTokenRequest,
) -> Result<CreateTokenResponse, AppError> {
    let name = req.name.trim();
    if name.is_empty() || name.len() > 64 {
        return Err(AppError::BadRequest(
            "token name must be 1..=64 characters".to_string(),
        ));
    }
    let agent_name = clean_opt_str(req.agent_name);
    let id = format!("tok_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    let raw_token = format!("tl_{}", uuid::Uuid::new_v4().simple());
    let token_hash = hash_api_token(&raw_token);
    let token_prefix: String = raw_token.chars().take(10).collect();
    let now = Utc::now();
    let now_str = now.to_rfc3339();

    let res = sqlx::query(
        "INSERT INTO api_tokens (id, name, token_hash, token_prefix, scope, agent_name, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(&id)
    .bind(name)
    .bind(&token_hash)
    .bind(&token_prefix)
    .bind(req.scope.as_str())
    .bind(&agent_name)
    .bind(&now_str)
    .execute(pool)
    .await;

    match res {
        Ok(_) => Ok(CreateTokenResponse {
            info: ApiTokenInfo {
                id,
                name: name.to_string(),
                token_prefix,
                scope: req.scope,
                agent_name,
                created_at: now,
                last_used_at: None,
                revoked_at: None,
            },
            token: raw_token,
        }),
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => Err(
            AppError::Conflict(format!("token named '{}' already exists", name)),
        ),
        Err(e) => Err(AppError::Database(e)),
    }
}

pub async fn list_api_tokens(pool: &SqlitePool) -> Result<Vec<ApiTokenInfo>, AppError> {
    let rows = sqlx::query("SELECT * FROM api_tokens ORDER BY created_at ASC")
        .fetch_all(pool)
        .await?;
    rows.iter().map(row_to_token_info).collect()
}

pub async fn revoke_api_token(pool: &SqlitePool, id_or_name: &str) -> Result<(), AppError> {
    let now_str = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "UPDATE api_tokens SET revoked_at = ?1
         WHERE (id = ?2 OR name = ?2) AND revoked_at IS NULL",
    )
    .bind(&now_str)
    .bind(id_or_name)
    .execute(pool)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!(
            "active token '{}' not found",
            id_or_name
        )));
    }
    Ok(())
}

pub async fn authenticate_db_token(
    pool: &SqlitePool,
    raw_token: &str,
) -> Result<Option<(TokenScope, Option<String>)>, AppError> {
    let token_hash = hash_api_token(raw_token);
    let row = sqlx::query(
        "SELECT id, scope, agent_name FROM api_tokens
         WHERE token_hash = ?1 AND revoked_at IS NULL",
    )
    .bind(&token_hash)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    let id: String = row.try_get("id")?;
    let scope_str: String = row.try_get("scope")?;
    let agent_name: Option<String> = row.try_get("agent_name")?;
    let scope = TokenScope::from_str(&scope_str)
        .map_err(|e| AppError::Internal(format!("corrupt token scope: {}", e)))?;

    let now_str = Utc::now().to_rfc3339();
    let _ = sqlx::query("UPDATE api_tokens SET last_used_at = ?1 WHERE id = ?2")
        .bind(&now_str)
        .bind(&id)
        .execute(pool)
        .await;

    Ok(Some((scope, agent_name)))
}

// ---------------------------------------------------------------------------
// Webhooks & GitHub PR Sync
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct WebhookRecord {
    pub info: WebhookInfo,
    pub secret: Option<String>,
}

fn row_to_webhook(row: &sqlx::sqlite::SqliteRow) -> Result<WebhookRecord, AppError> {
    let events_str: String = row.try_get("events")?;
    let events: Vec<String> = events_str
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    let secret: Option<String> = row.try_get("secret")?;
    let active: i64 = row.try_get("active")?;
    Ok(WebhookRecord {
        info: WebhookInfo {
            id: row.try_get("id")?,
            url: row.try_get("url")?,
            events,
            has_secret: secret.as_deref().is_some_and(|s| !s.is_empty()),
            active: active != 0,
            created_at: parse_dt(row.try_get("created_at")?)?,
        },
        secret,
    })
}

pub async fn create_webhook(
    pool: &SqlitePool,
    req: CreateWebhookRequest,
) -> Result<WebhookInfo, AppError> {
    let url = req.url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(AppError::BadRequest(
            "webhook url must start with http:// or https://".to_string(),
        ));
    }
    let events: Vec<String> = if req.events.is_empty() {
        vec!["*".to_string()]
    } else {
        req.events
            .into_iter()
            .map(|e| e.trim().to_string())
            .filter(|e| !e.is_empty())
            .collect()
    };
    let events_csv = if events.is_empty() {
        "*".to_string()
    } else {
        events.join(",")
    };
    let secret = clean_opt_str(req.secret);
    let id = format!("wh_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    let now = Utc::now();
    let now_str = now.to_rfc3339();

    sqlx::query(
        "INSERT INTO webhooks (id, url, events, secret, active, created_at)
         VALUES (?1, ?2, ?3, ?4, 1, ?5)",
    )
    .bind(&id)
    .bind(url)
    .bind(&events_csv)
    .bind(&secret)
    .bind(&now_str)
    .execute(pool)
    .await?;

    Ok(WebhookInfo {
        id,
        url: url.to_string(),
        events: events_csv.split(',').map(String::from).collect(),
        has_secret: secret.is_some(),
        active: true,
        created_at: now,
    })
}

pub async fn list_webhooks(pool: &SqlitePool) -> Result<Vec<WebhookInfo>, AppError> {
    let rows = sqlx::query("SELECT * FROM webhooks ORDER BY created_at ASC")
        .fetch_all(pool)
        .await?;
    rows.iter()
        .map(|r| row_to_webhook(r).map(|rec| rec.info))
        .collect()
}

pub async fn list_active_webhook_records(pool: &SqlitePool) -> Result<Vec<WebhookRecord>, AppError> {
    let rows = sqlx::query("SELECT * FROM webhooks WHERE active = 1")
        .fetch_all(pool)
        .await?;
    rows.iter().map(row_to_webhook).collect()
}

pub async fn delete_webhook(pool: &SqlitePool, id: &str) -> Result<(), AppError> {
    let res = sqlx::query("DELETE FROM webhooks WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("webhook '{}' not found", id)));
    }
    Ok(())
}

pub async fn find_issues_by_pr(
    pool: &SqlitePool,
    pr_number: u64,
    pr_url: Option<&str>,
) -> Result<Vec<Issue>, AppError> {
    let num_plain = pr_number.to_string();
    let num_hash = format!("#{}", pr_number);
    let rows = sqlx::query(
        "SELECT * FROM issues
         WHERE pr_id = ?1 OR pr_id = ?2 OR (?3 IS NOT NULL AND pr_url = ?3)",
    )
    .bind(&num_plain)
    .bind(&num_hash)
    .bind(pr_url)
    .fetch_all(pool)
    .await?;
    hydrate_issues(pool, rows).await
}

pub async fn list_project_tags(
    pool: &SqlitePool,
    project_id: &str,
) -> Result<Vec<ProjectTagSummary>, AppError> {
    ensure_project_exists(pool, project_id).await?;
    let rows = sqlx::query(
        "SELECT t.tag AS tag,
                COUNT(*) AS total,
                SUM(CASE WHEN i.state IN ('done', 'closed', 'cancelled') THEN 1 ELSE 0 END) AS done
         FROM issue_tags t
         INNER JOIN issues i ON i.id = t.issue_id
         WHERE i.project_id = ?1
         GROUP BY t.tag
         ORDER BY total DESC, t.tag ASC",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let tag: String = row.try_get("tag")?;
        let total: i64 = row.try_get("total")?;
        let done: i64 = row.try_get("done")?;
        let total_u = total.max(0) as u64;
        let done_u = done.max(0) as u64;
        out.push(ProjectTagSummary {
            tag,
            total: total_u,
            active: total_u.saturating_sub(done_u),
            done: done_u,
        });
    }
    Ok(out)
}

pub async fn rename_project_tag(
    pool: &SqlitePool,
    project_id: &str,
    old_tag: &str,
    new_tag: &str,
) -> Result<TagMutationResponse, AppError> {
    ensure_project_exists(pool, project_id).await?;
    let old_norm = old_tag.trim().to_ascii_lowercase();
    let new_norm = new_tag.trim().to_ascii_lowercase();
    if old_norm.is_empty() || new_norm.is_empty() {
        return Err(AppError::BadRequest("tag name cannot be empty".to_string()));
    }
    if old_norm == new_norm {
        return Err(AppError::BadRequest(
            "new tag name must differ from existing tag".to_string(),
        ));
    }

    let now_str = Utc::now().to_rfc3339();
    let mut tx = pool.begin().await?;

    let issue_ids: Vec<String> = sqlx::query_scalar(
        "SELECT t.issue_id
         FROM issue_tags t
         INNER JOIN issues i ON i.id = t.issue_id
         WHERE i.project_id = ?1 AND t.tag = ?2",
    )
    .bind(project_id)
    .bind(&old_norm)
    .fetch_all(&mut *tx)
    .await?;

    if issue_ids.is_empty() {
        return Err(AppError::NotFound(format!(
            "tag '{}' not found in project '{}'",
            old_norm, project_id
        )));
    }

    for issue_id in &issue_ids {
        sqlx::query("INSERT OR IGNORE INTO issue_tags (issue_id, tag) VALUES (?1, ?2)")
            .bind(issue_id)
            .bind(&new_norm)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM issue_tags WHERE issue_id = ?1 AND tag = ?2")
            .bind(issue_id)
            .bind(&old_norm)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE issues SET updated_at = ?1 WHERE id = ?2")
            .bind(&now_str)
            .bind(issue_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(TagMutationResponse {
        tag: new_norm,
        affected_issues: issue_ids.len() as u64,
    })
}

pub async fn delete_project_tag(
    pool: &SqlitePool,
    project_id: &str,
    tag: &str,
) -> Result<TagMutationResponse, AppError> {
    ensure_project_exists(pool, project_id).await?;
    let norm = tag.trim().to_ascii_lowercase();
    if norm.is_empty() {
        return Err(AppError::BadRequest("tag name cannot be empty".to_string()));
    }

    let now_str = Utc::now().to_rfc3339();
    let mut tx = pool.begin().await?;

    let issue_ids: Vec<String> = sqlx::query_scalar(
        "SELECT t.issue_id
         FROM issue_tags t
         INNER JOIN issues i ON i.id = t.issue_id
         WHERE i.project_id = ?1 AND t.tag = ?2",
    )
    .bind(project_id)
    .bind(&norm)
    .fetch_all(&mut *tx)
    .await?;

    if issue_ids.is_empty() {
        return Err(AppError::NotFound(format!(
            "tag '{}' not found in project '{}'",
            norm, project_id
        )));
    }

    for issue_id in &issue_ids {
        sqlx::query("DELETE FROM issue_tags WHERE issue_id = ?1 AND tag = ?2")
            .bind(issue_id)
            .bind(&norm)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE issues SET updated_at = ?1 WHERE id = ?2")
            .bind(&now_str)
            .bind(issue_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(TagMutationResponse {
        tag: norm,
        affected_issues: issue_ids.len() as u64,
    })
}

// ---------------------------------------------------------------------------
// Attachments
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct AttachmentRecord {
    pub attachment: IssueAttachment,
    pub storage_key: String,
}

fn row_to_attachment_record(row: &sqlx::sqlite::SqliteRow) -> Result<AttachmentRecord, AppError> {
    let size_i64: i64 = row.try_get("size_bytes")?;
    Ok(AttachmentRecord {
        attachment: IssueAttachment {
            id: row.try_get("id")?,
            issue_id: row.try_get("issue_id")?,
            filename: row.try_get("filename")?,
            content_type: row.try_get("content_type")?,
            size_bytes: size_i64.max(0) as u64,
            sha256: row.try_get("sha256")?,
            uploaded_by: row.try_get("uploaded_by")?,
            created_at: parse_dt(row.try_get("created_at")?)?,
        },
        storage_key: row.try_get("storage_key")?,
    })
}

pub async fn get_issue_project_id(pool: &SqlitePool, issue_id: &str) -> Result<String, AppError> {
    sqlx::query_scalar("SELECT project_id FROM issues WHERE id = ?1")
        .bind(issue_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("issue '{}' not found", issue_id)))
}

#[allow(clippy::too_many_arguments)]
pub async fn create_attachment(
    pool: &SqlitePool,
    id: &str,
    issue_id: &str,
    filename: &str,
    content_type: &str,
    size_bytes: u64,
    sha256: &str,
    storage_key: &str,
    uploaded_by: &str,
) -> Result<IssueAttachment, AppError> {
    let now = Utc::now();
    let now_str = now.to_rfc3339();
    let mut tx = pool.begin().await?;

    sqlx::query(
        "INSERT INTO issue_attachments
         (id, issue_id, filename, content_type, size_bytes, sha256, storage_key, uploaded_by, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )
    .bind(id)
    .bind(issue_id)
    .bind(filename)
    .bind(content_type)
    .bind(size_bytes as i64)
    .bind(sha256)
    .bind(storage_key)
    .bind(uploaded_by)
    .bind(&now_str)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE issues SET updated_at = ?1 WHERE id = ?2")
        .bind(&now_str)
        .bind(issue_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(IssueAttachment {
        id: id.to_string(),
        issue_id: issue_id.to_string(),
        filename: filename.to_string(),
        content_type: content_type.to_string(),
        size_bytes,
        sha256: sha256.to_string(),
        uploaded_by: uploaded_by.to_string(),
        created_at: now,
    })
}

pub async fn list_attachments(
    pool: &SqlitePool,
    issue_id: &str,
) -> Result<Vec<IssueAttachment>, AppError> {
    let rows = sqlx::query(
        "SELECT id, issue_id, filename, content_type, size_bytes, sha256, storage_key, uploaded_by, created_at
         FROM issue_attachments
         WHERE issue_id = ?1
         ORDER BY created_at ASC, id ASC",
    )
    .bind(issue_id)
    .fetch_all(pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(row_to_attachment_record(&row)?.attachment);
    }
    Ok(out)
}

pub async fn get_attachment_record(
    pool: &SqlitePool,
    issue_id: &str,
    attachment_id: &str,
) -> Result<AttachmentRecord, AppError> {
    let row = sqlx::query(
        "SELECT id, issue_id, filename, content_type, size_bytes, sha256, storage_key, uploaded_by, created_at
         FROM issue_attachments
         WHERE issue_id = ?1 AND id = ?2",
    )
    .bind(issue_id)
    .bind(attachment_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| {
        AppError::NotFound(format!(
            "attachment '{}' not found on issue '{}'",
            attachment_id, issue_id
        ))
    })?;

    row_to_attachment_record(&row)
}

pub async fn delete_attachment(
    pool: &SqlitePool,
    issue_id: &str,
    attachment_id: &str,
) -> Result<AttachmentRecord, AppError> {
    let record = get_attachment_record(pool, issue_id, attachment_id).await?;
    let now_str = Utc::now().to_rfc3339();
    let mut tx = pool.begin().await?;

    sqlx::query("DELETE FROM issue_attachments WHERE issue_id = ?1 AND id = ?2")
        .bind(issue_id)
        .bind(attachment_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("UPDATE issues SET updated_at = ?1 WHERE id = ?2")
        .bind(&now_str)
        .bind(issue_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(record)
}

pub async fn list_attachment_storage_keys_for_issue(
    pool: &SqlitePool,
    issue_id: &str,
) -> Result<Vec<String>, AppError> {
    let keys: Vec<String> =
        sqlx::query_scalar("SELECT storage_key FROM issue_attachments WHERE issue_id = ?1")
            .bind(issue_id)
            .fetch_all(pool)
            .await?;
    Ok(keys)
}

pub async fn list_attachment_storage_keys_for_project(
    pool: &SqlitePool,
    project_id: &str,
) -> Result<Vec<String>, AppError> {
    let keys: Vec<String> = sqlx::query_scalar(
        "SELECT a.storage_key
         FROM issue_attachments a
         INNER JOIN issues i ON i.id = a.issue_id
         WHERE i.project_id = ?1",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    Ok(keys)
}
