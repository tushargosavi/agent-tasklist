use crate::models::{ApiTokenInfo, IssueState, IssueType, RelationType, TokenScope};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateProjectRequest {
    pub id: String,
    pub name: Option<String>,
    pub prefix: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateIssueRequest {
    /// Optional explicit issue ID (auto-generated as `<prefix>-<seq>` if omitted).
    #[serde(default)]
    pub id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub issue_type: Option<IssueType>,
    pub state: Option<IssueState>,
    pub priority: Option<u8>,
    pub assignee: Option<String>,
    #[serde(default)]
    pub created_by: Option<String>,
    #[serde(default)]
    pub external_ref: Option<String>,
    #[serde(default)]
    pub source_repo: Option<String>,
    #[serde(default)]
    pub discovered_from_session: Option<String>,
    #[serde(default)]
    pub pr_id: Option<String>,
    #[serde(default)]
    pub pr_url: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    pub parent_id: Option<String>,
    #[serde(default)]
    pub blocked_by: Vec<String>,
    #[serde(default)]
    pub discovered_from: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateIssueRequest {
    pub title: Option<String>,
    pub description: Option<Option<String>>,
    pub issue_type: Option<IssueType>,
    pub state: Option<IssueState>,
    pub priority: Option<u8>,
    pub assignee: Option<Option<String>>,
    #[serde(default)]
    pub created_by: Option<Option<String>>,
    #[serde(default)]
    pub external_ref: Option<Option<String>>,
    #[serde(default)]
    pub source_repo: Option<Option<String>>,
    #[serde(default)]
    pub discovered_from_session: Option<Option<String>>,
    #[serde(default)]
    pub pr_id: Option<Option<String>>,
    #[serde(default)]
    pub pr_url: Option<Option<String>>,
    /// Replaces all tags when provided.
    pub tags: Option<Vec<String>>,
    /// Adds tags without removing existing ones.
    #[serde(default)]
    pub add_tags: Vec<String>,
    /// Removes specific tags.
    #[serde(default)]
    pub remove_tags: Vec<String>,
    /// Replaces all metadata when provided.
    #[serde(default)]
    pub metadata: Option<BTreeMap<String, String>>,
    /// Upserts metadata key/value pairs without removing others.
    #[serde(default)]
    pub set_metadata: BTreeMap<String, String>,
    /// Removes specific metadata keys.
    #[serde(default)]
    pub remove_metadata: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListIssuesQuery {
    pub state: Option<IssueState>,
    pub include_closed: Option<bool>,
    pub issue_type: Option<IssueType>,
    pub priority: Option<u8>,
    pub min_priority: Option<u8>,
    pub max_priority: Option<u8>,
    pub assignee: Option<String>,
    pub unassigned: Option<bool>,
    #[serde(default)]
    pub created_by: Option<String>,
    #[serde(default)]
    pub source_repo: Option<String>,
    #[serde(default)]
    pub discovered_from_session: Option<String>,
    pub tag: Option<String>,
    pub pr_id: Option<String>,
    pub session_id: Option<String>,
    pub machine_name: Option<String>,
    /// Comma-separated metadata filters: `key=value` or `key` (existence check).
    pub meta: Option<String>,
    pub q: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReadyIssuesQuery {
    pub issue_type: Option<IssueType>,
    pub tag: Option<String>,
    /// Comma-separated metadata filters: `key=value` or `key` (existence check).
    pub meta: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimIssueRequest {
    pub assignee: String,
    /// Optional claim lease duration in seconds; expires automatically if not renewed.
    #[serde(default)]
    pub ttl_seconds: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeartbeatRequest {
    pub assignee: String,
    /// Lease extension duration in seconds (defaults to 600s if omitted).
    #[serde(default)]
    pub ttl_seconds: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UnclaimIssueRequest {
    /// If true (default), moves issue from `processing` back to `open`.
    pub reopen: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationRequest {
    pub relation_type: RelationType,
    pub target_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddLogRequest {
    pub author: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddCommitRequest {
    pub sha: String,
    pub branch: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddSessionRequest {
    pub session_id: String,
    pub machine_name: String,
    pub author: String,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetMetadataRequest {
    pub entries: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTokenRequest {
    pub name: String,
    #[serde(default)]
    pub scope: TokenScope,
    #[serde(default)]
    pub agent_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTokenResponse {
    #[serde(flatten)]
    pub info: ApiTokenInfo,
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateWebhookRequest {
    pub url: String,
    #[serde(default)]
    pub events: Vec<String>,
    #[serde(default)]
    pub secret: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectTagSummary {
    pub tag: String,
    pub total: u64,
    pub active: u64,
    pub done: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameTagRequest {
    pub new_tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagMutationResponse {
    pub tag: String,
    pub affected_issues: u64,
}
