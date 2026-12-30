use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

pub const MIN_PRIORITY: u8 = 0;
pub const MAX_PRIORITY: u8 = 5;
pub const DEFAULT_PRIORITY: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IssueType {
    Task,
    Bug,
    Feature,
    Epic,
    Chore,
    Docs,
    Question,
    Custom(String),
}

impl Default for IssueType {
    fn default() -> Self {
        Self::Task
    }
}

impl IssueType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Task => "task",
            Self::Bug => "bug",
            Self::Feature => "feature",
            Self::Epic => "epic",
            Self::Chore => "chore",
            Self::Docs => "docs",
            Self::Question => "question",
            Self::Custom(s) => s.as_str(),
        }
    }
}

impl fmt::Display for IssueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for IssueType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err("issue type cannot be empty".to_string());
        }
        let lower = trimmed.to_ascii_lowercase();
        match lower.as_str() {
            "task" => Ok(Self::Task),
            "bug" => Ok(Self::Bug),
            "feature" | "feat" => Ok(Self::Feature),
            "epic" => Ok(Self::Epic),
            "chore" => Ok(Self::Chore),
            "docs" | "doc" => Ok(Self::Docs),
            "question" => Ok(Self::Question),
            other => {
                let custom = other.strip_prefix("custom:").unwrap_or(other).trim();
                if custom.is_empty() {
                    return Err("custom issue type cannot be empty".to_string());
                }
                Ok(Self::Custom(custom.to_string()))
            }
        }
    }
}

impl Serialize for IssueType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for IssueType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        IssueType::from_str(&s).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum IssueState {
    #[default]
    Open,
    Processing,
    Review,
    Blocked,
    Deferred,
    Done,
    Closed,
    Cancelled,
}

impl IssueState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Processing => "processing",
            Self::Review => "review",
            Self::Blocked => "blocked",
            Self::Deferred => "deferred",
            Self::Done => "done",
            Self::Closed => "closed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Done | Self::Closed | Self::Cancelled)
    }
}

impl fmt::Display for IssueState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for IssueState {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "open" => Ok(Self::Open),
            "processing" | "in_progress" | "in-progress" | "wip" => Ok(Self::Processing),
            "review" | "in_review" | "in-review" => Ok(Self::Review),
            "blocked" => Ok(Self::Blocked),
            "deferred" | "defer" | "postponed" | "snoozed" => Ok(Self::Deferred),
            "done" => Ok(Self::Done),
            "closed" => Ok(Self::Closed),
            "cancelled" | "canceled" | "wontfix" | "won't-fix" | "tombstone" => {
                Ok(Self::Cancelled)
            }
            other => Err(format!(
                "invalid state '{}'; expected one of: open, processing, review, blocked, deferred, done, closed, cancelled",
                other
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationType {
    Parent,
    BlockedBy,
    RelatesTo,
    Duplicates,
    DiscoveredFrom,
}

impl RelationType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Parent => "parent",
            Self::BlockedBy => "blocked_by",
            Self::RelatesTo => "relates_to",
            Self::Duplicates => "duplicates",
            Self::DiscoveredFrom => "discovered_from",
        }
    }
}

impl fmt::Display for RelationType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for RelationType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "parent" | "parent-child" | "parent_child" => Ok(Self::Parent),
            "blocked_by" | "blocked-by" => Ok(Self::BlockedBy),
            "relates_to" | "relates-to" | "relates" | "related" => Ok(Self::RelatesTo),
            "duplicates" | "duplicate" => Ok(Self::Duplicates),
            "discovered_from" | "discovered-from" => Ok(Self::DiscoveredFrom),
            other => Err(format!(
                "invalid relation type '{}'; expected one of: parent, blocked_by, relates_to, duplicates, discovered_from",
                other
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Issue {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub description: Option<String>,
    pub issue_type: IssueType,
    pub state: IssueState,
    pub priority: u8,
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
    pub claim_expires_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub pr_id: Option<String>,
    #[serde(default)]
    pub pr_url: Option<String>,
    pub tags: Vec<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueRelation {
    pub from_issue_id: String,
    pub to_issue_id: String,
    pub relation_type: RelationType,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionLog {
    pub id: i64,
    pub issue_id: String,
    pub author: String,
    pub message: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitRef {
    pub id: i64,
    pub issue_id: String,
    pub branch: Option<String>,
    pub sha: String,
    pub message: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueSession {
    pub id: i64,
    pub issue_id: String,
    pub session_id: String,
    pub machine_name: String,
    pub author: String,
    pub summary: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueAttachment {
    pub id: String,
    pub issue_id: String,
    pub filename: String,
    pub content_type: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub uploaded_by: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueDetail {
    #[serde(flatten)]
    pub issue: Issue,
    pub relations: Vec<IssueRelation>,
    pub logs: Vec<SessionLog>,
    pub commits: Vec<CommitRef>,
    #[serde(default)]
    pub sessions: Vec<IssueSession>,
    #[serde(default)]
    pub attachments: Vec<IssueAttachment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskEvent {
    pub event_type: String,
    pub project_id: Option<String>,
    pub issue_id: Option<String>,
    pub summary: String,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectGraph {
    pub project_id: String,
    pub issues: Vec<Issue>,
    pub relations: Vec<IssueRelation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TokenScope {
    Read,
    #[default]
    Write,
    Admin,
}

impl TokenScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Admin => "admin",
        }
    }

    pub fn can_write(&self) -> bool {
        matches!(self, Self::Write | Self::Admin)
    }

    pub fn is_admin(&self) -> bool {
        matches!(self, Self::Admin)
    }
}

impl fmt::Display for TokenScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for TokenScope {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "read" | "ro" | "read-only" => Ok(Self::Read),
            "write" | "rw" | "read-write" => Ok(Self::Write),
            "admin" => Ok(Self::Admin),
            other => Err(format!(
                "invalid token scope '{}'; expected one of: read, write, admin",
                other
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiTokenInfo {
    pub id: String,
    pub name: String,
    pub token_prefix: String,
    pub scope: TokenScope,
    pub agent_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookInfo {
    pub id: String,
    pub url: String,
    pub events: Vec<String>,
    pub has_secret: bool,
    pub active: bool,
    pub created_at: DateTime<Utc>,
}

pub fn validate_slug(slug: &str) -> Result<(), String> {
    if slug.is_empty() || slug.len() > 64 {
        return Err("identifier must be 1..=64 characters".to_string());
    }
    if !slug
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err("identifier must contain only lowercase letters, digits, '-' or '_'".to_string());
    }
    if !slug
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return Err("identifier must start with a lowercase letter or digit".to_string());
    }
    Ok(())
}

pub fn validate_issue_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 128 {
        return Err("issue id must be 1..=128 characters".to_string());
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(
            "issue id must contain only ASCII alphanumeric characters, '-', '_' or '.'".to_string(),
        );
    }
    if !id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) {
        return Err("issue id must start with an ASCII letter or digit".to_string());
    }
    Ok(())
}

pub fn validate_priority(priority: u8) -> Result<(), String> {
    if priority > MAX_PRIORITY {
        return Err(format!(
            "priority must be between {} and {} (got {})",
            MIN_PRIORITY, MAX_PRIORITY, priority
        ));
    }
    Ok(())
}

pub fn validate_meta_key(key: &str) -> Result<(), String> {
    if key.is_empty() || key.len() > 64 {
        return Err("metadata key must be 1..=64 characters".to_string());
    }
    if !key.chars().all(|c| {
        c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':')
    }) {
        return Err(format!(
            "metadata key '{}' contains invalid characters (allowed: ASCII alphanumeric, '-', '_', '.', '/', ':')",
            key
        ));
    }
    Ok(())
}

pub fn sanitize_filename(raw: &str) -> String {
    // Take only the final path segment (handles both Unix '/' and Windows '\').
    let base = raw
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or("")
        .trim();

    // Strip control characters and characters that are problematic in headers/filesystems.
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | '<' | '>' | '|' | '?' | '*'))
        .collect();

    let cleaned = cleaned.trim().trim_matches('.');
    if cleaned.is_empty() {
        return "attachment.bin".to_string();
    }

    // Enforce a 255-byte cap while preserving UTF-8 character boundaries.
    if cleaned.len() <= 255 {
        return cleaned.to_string();
    }
    let mut end = 255;
    while !cleaned.is_char_boundary(end) {
        end -= 1;
    }
    cleaned[..end].to_string()
}

pub fn default_prefix_for_slug(slug: &str) -> String {
    let alpha: String = slug
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(4)
        .collect();
    if alpha.is_empty() {
        "tl".to_string()
    } else {
        alpha.to_ascii_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_type_roundtrip() {
        assert_eq!(IssueType::from_str("bug").unwrap(), IssueType::Bug);
        assert_eq!(
            IssueType::from_str("custom:spike").unwrap(),
            IssueType::Custom("spike".to_string())
        );
        assert_eq!(
            IssueType::from_str("research").unwrap(),
            IssueType::Custom("research".to_string())
        );
        let json = serde_json::to_string(&IssueType::Custom("spike".into())).unwrap();
        assert_eq!(json, "\"spike\"");
    }

    #[test]
    fn validate_slug_cases() {
        assert!(validate_slug("tasklist").is_ok());
        assert!(validate_slug("my-proj_1").is_ok());
        assert!(validate_slug("").is_err());
        assert!(validate_slug("BadSlug").is_err());
        assert!(validate_slug("-leading").is_err());
    }

    #[test]
    fn sanitize_filename_cases() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename("C:\\Users\\test\\report.pdf"), "report.pdf");
        assert_eq!(sanitize_filename("  ...  "), "attachment.bin");
        assert_eq!(sanitize_filename("hello\nworld\".png"), "helloworld.png");
    }
}
