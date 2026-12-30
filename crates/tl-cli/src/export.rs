use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;
use tl_core::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Json,
    Markdown,
}

impl FromStr for ExportFormat {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "json" => Ok(Self::Json),
            "md" | "markdown" => Ok(Self::Markdown),
            other => Err(format!(
                "invalid format '{}'; expected 'json' or 'markdown' ('md')",
                other
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    Json,
    Markdown,
    BrBeads,
}

impl FromStr for ImportFormat {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "json" => Ok(Self::Json),
            "md" | "markdown" => Ok(Self::Markdown),
            "br" | "beads" | "br-beads" | "br_beads" | "jsonl" => Ok(Self::BrBeads),
            other => Err(format!(
                "invalid import format '{}'; expected 'json', 'markdown' ('md'), or 'br-beads' ('beads', 'br', 'jsonl')",
                other
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectExport {
    pub project_id: String,
    pub exported_at: DateTime<Utc>,
    pub issues: Vec<IssueDetail>,
    pub relations: Vec<IssueRelation>,
}

pub fn render_markdown(export: &ProjectExport) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Project `{}`\n\n", export.project_id));
    out.push_str(&format!(
        "_Exported at {} ({} issues)_\n\n",
        export.exported_at.format("%Y-%m-%d %H:%M:%S UTC"),
        export.issues.len()
    ));

    for detail in &export.issues {
        let i = &detail.issue;
        let check = if i.state.is_terminal() { "x" } else { " " };
        out.push_str(&format!(
            "## [{}] {} [P{}] ({}) {}\n",
            check, i.id, i.priority, i.issue_type, i.title
        ));
        out.push_str(&format!(
            "- **State:** {} | **Assignee:** {}\n",
            i.state,
            i.assignee.as_deref().unwrap_or("-")
        ));
        if !i.tags.is_empty() {
            out.push_str(&format!("- **Tags:** {}\n", i.tags.join(", ")));
        }
        if i.pr_id.is_some() || i.pr_url.is_some() {
            out.push_str(&format!(
                "- **PR:** {} {}\n",
                i.pr_id.as_deref().unwrap_or(""),
                i.pr_url.as_deref().unwrap_or("")
            ));
        }
        if !i.metadata.is_empty() {
            let kvs: Vec<String> = i
                .metadata
                .iter()
                .map(|(k, v)| format!("`{}={}`", k, v))
                .collect();
            out.push_str(&format!("- **Metadata:** {}\n", kvs.join(", ")));
        }
        if let Some(desc) = &i.description {
            if !desc.trim().is_empty() {
                out.push_str(&format!("\n{}\n", desc.trim()));
            }
        }
        out.push('\n');
    }

    if !export.relations.is_empty() {
        out.push_str("## Relations\n\n");
        for r in &export.relations {
            out.push_str(&format!(
                "- `{}` --[{}]--> `{}`\n",
                r.from_issue_id, r.relation_type, r.to_issue_id
            ));
        }
        out.push('\n');
    }

    out
}

#[derive(Debug, Clone)]
pub struct ParsedImport {
    pub issues: Vec<ImportIssueSpec>,
    pub relations: Vec<(String, String, RelationType)>,
}

#[derive(Debug, Clone)]
pub struct ImportIssueSpec {
    pub old_id: Option<String>,
    pub req: CreateIssueRequest,
    pub logs: Vec<AddLogRequest>,
    pub commits: Vec<AddCommitRequest>,
    pub sessions: Vec<AddSessionRequest>,
}

pub fn parse_json_import(raw: &str) -> Result<ParsedImport> {
    if let Ok(exp) = serde_json::from_str::<ProjectExport>(raw) {
        let issues = exp
            .issues
            .into_iter()
            .map(|d| ImportIssueSpec {
                old_id: Some(d.issue.id.clone()),
                req: CreateIssueRequest {
                    id: None,
                    title: d.issue.title,
                    description: d.issue.description,
                    issue_type: Some(d.issue.issue_type),
                    state: Some(d.issue.state),
                    priority: Some(d.issue.priority),
                    assignee: d.issue.assignee,
                    created_by: d.issue.created_by,
                    external_ref: d.issue.external_ref,
                    source_repo: d.issue.source_repo,
                    discovered_from_session: d.issue.discovered_from_session,
                    pr_id: d.issue.pr_id,
                    pr_url: d.issue.pr_url,
                    tags: d.issue.tags,
                    metadata: d.issue.metadata,
                    parent_id: None,
                    blocked_by: Vec::new(),
                    discovered_from: Vec::new(),
                },
                logs: d
                    .logs
                    .into_iter()
                    .map(|l| AddLogRequest {
                        author: l.author,
                        message: l.message,
                    })
                    .collect(),
                commits: d
                    .commits
                    .into_iter()
                    .map(|c| AddCommitRequest {
                        sha: c.sha,
                        branch: c.branch,
                        message: c.message,
                    })
                    .collect(),
                sessions: d
                    .sessions
                    .into_iter()
                    .map(|s| AddSessionRequest {
                        session_id: s.session_id,
                        machine_name: s.machine_name,
                        author: s.author,
                        summary: s.summary,
                    })
                    .collect(),
            })
            .collect();
        let relations = exp
            .relations
            .into_iter()
            .map(|r| (r.from_issue_id, r.to_issue_id, r.relation_type))
            .collect();
        return Ok(ParsedImport { issues, relations });
    }

    if let Ok(reqs) = serde_json::from_str::<Vec<CreateIssueRequest>>(raw) {
        let issues = reqs
            .into_iter()
            .map(|req| ImportIssueSpec {
                old_id: None,
                req,
                logs: Vec::new(),
                commits: Vec::new(),
                sessions: Vec::new(),
            })
            .collect();
        return Ok(ParsedImport {
            issues,
            relations: Vec::new(),
        });
    }

    bail!("JSON input must be a ProjectExport object or an array of CreateIssueRequest objects")
}

/// Parses Markdown checklist items (`- [ ] Title` / `- [x] Title`) or `## [ ] Title` headings.
/// Supports inline priority markers `[P0]`..`[P5]` and `#tag` tokens.
pub fn parse_markdown_import(raw: &str) -> Result<ParsedImport> {
    let mut issues = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let (state, rest) = if let Some(r) = trimmed.strip_prefix("- [ ] ") {
            (IssueState::Open, r)
        } else if let Some(r) = trimmed
            .strip_prefix("- [x] ")
            .or_else(|| trimmed.strip_prefix("- [X] "))
        {
            (IssueState::Done, r)
        } else if let Some(r) = trimmed.strip_prefix("## [ ] ") {
            (IssueState::Open, r)
        } else if let Some(r) = trimmed
            .strip_prefix("## [x] ")
            .or_else(|| trimmed.strip_prefix("## [X] "))
        {
            (IssueState::Done, r)
        } else {
            continue;
        };

        let mut priority = None;
        let mut tags = Vec::new();
        let mut title_parts = Vec::new();

        for tok in rest.split_whitespace() {
            if tok.len() == 4
                && tok.starts_with("[P")
                && tok.ends_with(']')
                && tok.as_bytes()[2].is_ascii_digit()
            {
                let p = tok.as_bytes()[2] - b'0';
                if p <= MAX_PRIORITY {
                    priority = Some(p);
                    continue;
                }
            }
            if let Some(tag) = tok.strip_prefix('#') {
                if !tag.is_empty()
                    && tag
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    tags.push(tag.to_ascii_lowercase());
                    continue;
                }
            }
            title_parts.push(tok);
        }

        let title = title_parts.join(" ").trim().to_string();
        if title.is_empty() {
            continue;
        }

        issues.push(ImportIssueSpec {
            old_id: None,
            req: CreateIssueRequest {
                id: None,
                title,
                description: None,
                issue_type: None,
                state: Some(state),
                priority,
                assignee: None,
                created_by: None,
                external_ref: None,
                source_repo: None,
                discovered_from_session: None,
                pr_id: None,
                pr_url: None,
                tags,
                metadata: BTreeMap::new(),
                parent_id: None,
                blocked_by: Vec::new(),
                discovered_from: Vec::new(),
            },
            logs: Vec::new(),
            commits: Vec::new(),
            sessions: Vec::new(),
        });
    }

    if issues.is_empty() {
        bail!("no Markdown checklist items (`- [ ] ...` or `## [ ] ...`) found");
    }

    Ok(ParsedImport {
        issues,
        relations: Vec::new(),
    })
}

#[derive(Debug, Deserialize)]
struct BrBeadsIssue {
    #[serde(default)]
    id: Option<String>,
    title: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    acceptance_criteria: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    priority: Option<u8>,
    #[serde(default)]
    issue_type: Option<String>,
    #[serde(default)]
    assignee: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    created_by: Option<String>,
    #[serde(default)]
    closed_at: Option<String>,
    #[serde(default)]
    close_reason: Option<String>,
    #[serde(default)]
    external_ref: Option<String>,
    #[serde(default)]
    source_repo: Option<String>,
    #[serde(default)]
    discovered_from_session: Option<String>,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    dependencies: Vec<BrBeadsDependency>,
    #[serde(default)]
    comments: Vec<BrBeadsComment>,
}

#[derive(Debug, Deserialize)]
struct BrBeadsDependency {
    #[serde(default)]
    issue_id: Option<String>,
    #[serde(default)]
    depends_on_id: Option<String>,
    #[serde(rename = "type", default)]
    dep_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BrBeadsComment {
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    text: Option<String>,
}

fn non_empty_trimmed(opt: Option<&str>) -> Option<String> {
    opt.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn map_br_beads_status(raw: Option<&str>) -> (IssueState, Option<String>) {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return (IssueState::Open, None);
    };
    let lower = s.to_ascii_lowercase();
    match lower.as_str() {
        "open" => (IssueState::Open, None),
        "in_progress" | "in-progress" | "processing" | "wip" => (IssueState::Processing, None),
        "review" | "in_review" | "in-review" => (IssueState::Review, None),
        "blocked" => (IssueState::Blocked, None),
        "deferred" | "defer" | "postponed" | "snoozed" => (IssueState::Deferred, None),
        "done" => (IssueState::Done, None),
        "closed" => (IssueState::Closed, None),
        "cancelled" | "canceled" | "wontfix" | "tombstone" => (IssueState::Cancelled, None),
        "pinned" | "hooked" => (IssueState::Open, Some(lower)),
        _ => match IssueState::from_str(&lower) {
            Ok(state) => (state, None),
            Err(_) => (IssueState::Open, Some(lower)),
        },
    }
}

fn map_br_beads_dep_type(raw: Option<&str>) -> RelationType {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return RelationType::RelatesTo;
    };
    match s.to_ascii_lowercase().as_str() {
        "blocks" | "blocked_by" | "blocked-by" | "conditional-blocks" | "waits-for" => {
            RelationType::BlockedBy
        }
        "parent-child" | "parent_child" | "parent" => RelationType::Parent,
        "duplicates" | "duplicate" => RelationType::Duplicates,
        "discovered-from" | "discovered_from" => RelationType::DiscoveredFrom,
        "related" | "relates_to" | "relates-to" => RelationType::RelatesTo,
        _ => RelationType::RelatesTo,
    }
}

/// Parses a `br-beads` JSONL export (one JSON issue object per line).
pub fn parse_br_beads_import(raw: &str) -> Result<ParsedImport> {
    let mut issues = Vec::new();
    let mut relations = Vec::new();
    let mut seen_relations = std::collections::HashSet::new();

    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let rec: BrBeadsIssue = serde_json::from_str(trimmed)
            .with_context(|| format!("failed to parse br-beads JSONL at line {}", idx + 1))?;

        let old_id = non_empty_trimmed(rec.id.as_deref());
        let (state, extra_status) = map_br_beads_status(rec.status.as_deref());
        let priority = rec.priority.map(|p| p.min(MAX_PRIORITY));
        let issue_type = non_empty_trimmed(rec.issue_type.as_deref())
            .map(|t| IssueType::from_str(&t).map_err(anyhow::Error::msg))
            .transpose()?;
        let assignee = non_empty_trimmed(rec.assignee.as_deref());
        let created_by = non_empty_trimmed(rec.created_by.as_deref());

        let description = match (
            non_empty_trimmed(rec.description.as_deref()),
            non_empty_trimmed(rec.acceptance_criteria.as_deref()),
        ) {
            (Some(desc), Some(ac)) => Some(format!("{}\n\n## Acceptance Criteria\n\n{}", desc, ac)),
            (Some(desc), None) => Some(desc),
            (None, Some(ac)) => Some(format!("## Acceptance Criteria\n\n{}", ac)),
            (None, None) => None,
        };

        let external_ref = non_empty_trimmed(rec.external_ref.as_deref());
        let source_repo = non_empty_trimmed(rec.source_repo.as_deref());
        let discovered_from_session = non_empty_trimmed(rec.discovered_from_session.as_deref());

        let mut metadata = BTreeMap::new();
        if let Some(br_status) = extra_status {
            metadata.insert("br_status".to_string(), br_status);
        }
        if let Some(ts) = non_empty_trimmed(rec.created_at.as_deref()) {
            metadata.insert("br_created_at".to_string(), ts);
        }
        if let Some(ts) = non_empty_trimmed(rec.closed_at.as_deref()) {
            metadata.insert("br_closed_at".to_string(), ts);
        }

        let default_author = assignee
            .as_deref()
            .or(created_by.as_deref())
            .unwrap_or("br-beads");

        let mut logs = Vec::new();
        if let Some(notes) = non_empty_trimmed(rec.notes.as_deref()) {
            logs.push(AddLogRequest {
                author: default_author.to_string(),
                message: format!("Notes:\n{}", notes),
            });
        }
        for comment in rec.comments {
            if let Some(text) = non_empty_trimmed(comment.text.as_deref()) {
                let author = non_empty_trimmed(comment.author.as_deref())
                    .unwrap_or_else(|| default_author.to_string());
                logs.push(AddLogRequest {
                    author,
                    message: text,
                });
            }
        }
        if let Some(reason) = non_empty_trimmed(rec.close_reason.as_deref()) {
            logs.push(AddLogRequest {
                author: default_author.to_string(),
                message: format!("Close reason:\n{}", reason),
            });
        }

        for dep in rec.dependencies {
            let from_id = non_empty_trimmed(dep.issue_id.as_deref()).or_else(|| old_id.clone());
            let to_id = non_empty_trimmed(dep.depends_on_id.as_deref());
            if let (Some(from), Some(to)) = (from_id, to_id) {
                if from != to {
                    let rtype = map_br_beads_dep_type(dep.dep_type.as_deref());
                    let key = (from.clone(), to.clone(), rtype);
                    if seen_relations.insert(key) {
                        relations.push((from, to, rtype));
                    }
                }
            }
        }

        issues.push(ImportIssueSpec {
            old_id: old_id.clone(),
            req: CreateIssueRequest {
                id: old_id,
                title: rec.title,
                description,
                issue_type,
                state: Some(state),
                priority,
                assignee,
                created_by,
                external_ref,
                source_repo,
                discovered_from_session,
                pr_id: None,
                pr_url: None,
                tags: rec.labels,
                metadata,
                parent_id: None,
                blocked_by: Vec::new(),
                discovered_from: Vec::new(),
            },
            logs,
            commits: Vec::new(),
            sessions: Vec::new(),
        });
    }

    if issues.is_empty() {
        bail!("no br-beads issues found in JSONL input");
    }

    Ok(ParsedImport { issues, relations })
}

pub fn detect_import_format(path: &std::path::Path, explicit: Option<ImportFormat>) -> ImportFormat {
    if let Some(fmt) = explicit {
        return fmt;
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("md" | "markdown") => ImportFormat::Markdown,
        Some("jsonl" | "ndjson") => ImportFormat::BrBeads,
        _ => ImportFormat::Json,
    }
}

pub fn build_id_map_summary(id_map: &HashMap<String, String>) -> BTreeMap<String, String> {
    id_map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

pub fn read_import_file(path: &std::path::Path) -> Result<String> {
    std::fs::read_to_string(path)
        .with_context(|| format!("failed to read import file {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_import_parses_checklists_priorities_and_tags() {
        let md = "\
# Roadmap
- [ ] [P0] Fix crash on empty input #bug #parser
- [x] Ship release binaries #ops
## [ ] [P1] Add benchmarks #perf
";
        let parsed = parse_markdown_import(md).unwrap();
        assert_eq!(parsed.issues.len(), 3);
        assert_eq!(parsed.issues[0].req.title, "Fix crash on empty input");
        assert_eq!(parsed.issues[0].req.priority, Some(0));
        assert_eq!(parsed.issues[0].req.state, Some(IssueState::Open));
        assert_eq!(parsed.issues[0].req.tags, vec!["bug", "parser"]);

        assert_eq!(parsed.issues[1].req.state, Some(IssueState::Done));
        assert_eq!(parsed.issues[1].req.tags, vec!["ops"]);

        assert_eq!(parsed.issues[2].req.priority, Some(1));
        assert_eq!(parsed.issues[2].req.title, "Add benchmarks");
    }

    #[test]
    fn json_export_roundtrip_parses_back() {
        let now = Utc::now();
        let exp = ProjectExport {
            project_id: "demo".to_string(),
            exported_at: now,
            issues: vec![IssueDetail {
                issue: Issue {
                    id: "dm-1".to_string(),
                    project_id: "demo".to_string(),
                    title: "First task".to_string(),
                    description: Some("Details".to_string()),
                    issue_type: IssueType::Task,
                    state: IssueState::Open,
                    priority: 1,
                    assignee: None,
                    created_by: None,
                    external_ref: None,
                    source_repo: None,
                    discovered_from_session: None,
                    claim_expires_at: None,
                    pr_id: None,
                    pr_url: None,
                    tags: vec!["mvp".to_string()],
                    metadata: BTreeMap::new(),
                    created_at: now,
                    updated_at: now,
                    closed_at: None,
                },
                relations: vec![],
                logs: vec![],
                commits: vec![],
                sessions: vec![],
                attachments: vec![],
            }],
            relations: vec![],
        };
        let raw = serde_json::to_string_pretty(&exp).unwrap();
        let parsed = parse_json_import(&raw).unwrap();
        assert_eq!(parsed.issues.len(), 1);
        assert_eq!(parsed.issues[0].old_id.as_deref(), Some("dm-1"));
        assert_eq!(parsed.issues[0].req.title, "First task");

        let md = render_markdown(&exp);
        assert!(md.contains("dm-1"));
        assert!(md.contains("First task"));
    }

    #[test]
    fn import_format_detection_and_parsing() {
        assert_eq!(
            "br-beads".parse::<ImportFormat>().unwrap(),
            ImportFormat::BrBeads
        );
        assert_eq!(
            "beads".parse::<ImportFormat>().unwrap(),
            ImportFormat::BrBeads
        );
        assert_eq!("br".parse::<ImportFormat>().unwrap(), ImportFormat::BrBeads);
        assert_eq!(
            "jsonl".parse::<ImportFormat>().unwrap(),
            ImportFormat::BrBeads
        );
        assert_eq!("json".parse::<ImportFormat>().unwrap(), ImportFormat::Json);
        assert_eq!(
            "md".parse::<ImportFormat>().unwrap(),
            ImportFormat::Markdown
        );
        assert!("yaml".parse::<ImportFormat>().is_err());

        assert_eq!(
            detect_import_format(std::path::Path::new("issues.br_beads.jsonl"), None),
            ImportFormat::BrBeads
        );
        assert_eq!(
            detect_import_format(std::path::Path::new("roadmap.md"), None),
            ImportFormat::Markdown
        );
        assert_eq!(
            detect_import_format(std::path::Path::new("export.json"), None),
            ImportFormat::Json
        );
        assert_eq!(
            detect_import_format(
                std::path::Path::new("export.json"),
                Some(ImportFormat::BrBeads)
            ),
            ImportFormat::BrBeads
        );
    }

    #[test]
    fn br_beads_import_maps_fields_logs_metadata_and_relations() {
        let jsonl = r#"
{"id":"proj-1","title":"Parent epic","description":"Top level","acceptance_criteria":"- [ ] Done","notes":"Initial design","status":"in_progress","priority":1,"issue_type":"feature","assignee":"alice","created_at":"2026-12-20T00:00:00Z","created_by":"bob","source_repo":"my-repo","external_ref":"https://github.com/org/repo/pull/9","labels":["core","sql"],"comments":[{"id":1,"issue_id":"proj-1","author":"carol","text":"Looks good"}]}
{"id":"proj-2","title":"Child task","status":"deferred","priority":9,"issue_type":"task","created_by":"bob","dependencies":[{"issue_id":"proj-2","depends_on_id":"proj-1","type":"parent-child"},{"issue_id":"proj-2","depends_on_id":"proj-3","type":"blocks"}]}
{"id":"proj-3","title":"Blocker bug","description":"Fix crash","status":"closed","priority":0,"issue_type":"bug","assignee":"dave","closed_at":"2026-12-21T00:00:00Z","close_reason":"Fixed in abc123","dependencies":[{"issue_id":"proj-3","depends_on_id":"proj-1","type":"discovered-from"},{"issue_id":"proj-3","depends_on_id":"proj-2","type":"related"}]}
"#;
        let parsed = parse_br_beads_import(jsonl).unwrap();
        assert_eq!(parsed.issues.len(), 3);

        // Issue 1
        let i1 = &parsed.issues[0];
        assert_eq!(i1.old_id.as_deref(), Some("proj-1"));
        assert_eq!(i1.req.title, "Parent epic");
        assert_eq!(i1.req.state, Some(IssueState::Processing));
        assert_eq!(i1.req.priority, Some(1));
        assert_eq!(i1.req.issue_type, Some(IssueType::Feature));
        assert_eq!(i1.req.assignee.as_deref(), Some("alice"));
        assert_eq!(i1.req.tags, vec!["core", "sql"]);
        assert_eq!(
            i1.req.description.as_deref(),
            Some("Top level\n\n## Acceptance Criteria\n\n- [ ] Done")
        );
        assert_eq!(i1.req.id.as_deref(), Some("proj-1"));
        assert_eq!(i1.req.created_by.as_deref(), Some("bob"));
        assert_eq!(i1.req.source_repo.as_deref(), Some("my-repo"));
        assert_eq!(
            i1.req.external_ref.as_deref(),
            Some("https://github.com/org/repo/pull/9")
        );
        assert_eq!(i1.logs.len(), 2);
        assert_eq!(i1.logs[0].author, "alice");
        assert_eq!(i1.logs[0].message, "Notes:\nInitial design");
        assert_eq!(i1.logs[1].author, "carol");
        assert_eq!(i1.logs[1].message, "Looks good");

        // Issue 2 (deferred + clamped priority)
        let i2 = &parsed.issues[1];
        assert_eq!(i2.req.id.as_deref(), Some("proj-2"));
        assert_eq!(i2.req.state, Some(IssueState::Deferred));
        assert_eq!(i2.req.priority, Some(MAX_PRIORITY));

        // Issue 3 (closed + close_reason)
        let i3 = &parsed.issues[2];
        assert_eq!(i3.req.state, Some(IssueState::Closed));
        assert_eq!(i3.req.priority, Some(0));
        assert_eq!(i3.logs.len(), 1);
        assert_eq!(i3.logs[0].author, "dave");
        assert_eq!(i3.logs[0].message, "Close reason:\nFixed in abc123");

        // Relations
        assert_eq!(
            parsed.relations,
            vec![
                ("proj-2".to_string(), "proj-1".to_string(), RelationType::Parent),
                (
                    "proj-2".to_string(),
                    "proj-3".to_string(),
                    RelationType::BlockedBy
                ),
                (
                    "proj-3".to_string(),
                    "proj-1".to_string(),
                    RelationType::DiscoveredFrom
                ),
                (
                    "proj-3".to_string(),
                    "proj-2".to_string(),
                    RelationType::RelatesTo
                ),
            ]
        );
    }

    #[test]
    fn br_beads_sample_file_parses_completely() {
        let sample_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../issues.br_beads.jsonl");
        if !sample_path.exists() {
            return;
        }
        let raw = read_import_file(&sample_path).unwrap();
        let parsed = parse_br_beads_import(&raw).unwrap();
        assert_eq!(parsed.issues.len(), 89);
        assert_eq!(parsed.relations.len(), 23);

        let closed = parsed
            .issues
            .iter()
            .filter(|i| i.req.state == Some(IssueState::Closed))
            .count();
        let processing = parsed
            .issues
            .iter()
            .filter(|i| i.req.state == Some(IssueState::Processing))
            .count();
        let deferred = parsed
            .issues
            .iter()
            .filter(|i| i.req.state == Some(IssueState::Deferred))
            .count();
        let open = parsed
            .issues
            .iter()
            .filter(|i| i.req.state == Some(IssueState::Open))
            .count();
        assert_eq!(closed, 68);
        assert_eq!(processing, 1);
        assert_eq!(deferred, 1);
        assert_eq!(open, 19);
    }
}
