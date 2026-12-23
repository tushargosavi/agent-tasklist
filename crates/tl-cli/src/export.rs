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
                old_id: Some(d.issue.id),
                req: CreateIssueRequest {
                    title: d.issue.title,
                    description: d.issue.description,
                    issue_type: Some(d.issue.issue_type),
                    state: Some(d.issue.state),
                    priority: Some(d.issue.priority),
                    assignee: d.issue.assignee,
                    pr_id: d.issue.pr_id,
                    pr_url: d.issue.pr_url,
                    tags: d.issue.tags,
                    metadata: d.issue.metadata,
                    parent_id: None,
                    blocked_by: Vec::new(),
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
                title,
                description: None,
                issue_type: None,
                state: Some(state),
                priority,
                assignee: None,
                pr_id: None,
                pr_url: None,
                tags,
                metadata: BTreeMap::new(),
                parent_id: None,
                blocked_by: Vec::new(),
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

pub fn detect_format(path: &std::path::Path, explicit: Option<ExportFormat>) -> ExportFormat {
    if let Some(fmt) = explicit {
        return fmt;
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("md" | "markdown") => ExportFormat::Markdown,
        _ => ExportFormat::Json,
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
}
