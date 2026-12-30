use comfy_table::{presets::UTF8_BORDERS_ONLY, ContentArrangement, Table};
use owo_colors::OwoColorize;
use std::collections::{BTreeMap, HashMap, HashSet};
use tl_core::*;

pub fn print_projects(projects: &[Project]) {
    if projects.is_empty() {
        println!("No projects found.");
        return;
    }

    let mut table = Table::new();
    table
        .load_preset(UTF8_BORDERS_ONLY)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec!["SLUG", "PREFIX", "NAME", "DESCRIPTION"]);

    for p in projects {
        table.add_row(vec![
            p.id.clone(),
            p.prefix.clone(),
            p.name.clone(),
            p.description.clone().unwrap_or_default(),
        ]);
    }
    println!("{table}");
}

pub fn print_issues(issues: &[Issue]) {
    if issues.is_empty() {
        println!("No matching issues.");
        return;
    }

    let mut table = Table::new();
    table
        .load_preset(UTF8_BORDERS_ONLY)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec!["ID", "P", "STATE", "TYPE", "ASSIGNEE", "TAGS", "TITLE"]);

    for i in issues {
        let p = format!("P{}", i.priority);
        let tags = if i.tags.is_empty() {
            "-".to_string()
        } else {
            i.tags.join(",")
        };
        table.add_row(vec![
            i.id.clone(),
            p,
            i.state.to_string(),
            i.issue_type.to_string(),
            i.assignee.clone().unwrap_or_else(|| "-".to_string()),
            tags,
            i.title.clone(),
        ]);
    }
    println!("{table}");
}

pub fn print_issue_detail(detail: &IssueDetail) {
    let i = &detail.issue;
    println!("{}  {}", i.id.bold().cyan(), i.title.bold());
    println!(
        "Project: {} | State: {} | Type: {} | Priority: P{} | Assignee: {}",
        i.project_id,
        format_state(i.state),
        i.issue_type,
        i.priority,
        i.assignee.as_deref().unwrap_or("-")
    );
    if i.created_by.is_some() || i.source_repo.is_some() || i.discovered_from_session.is_some() {
        let mut parts = Vec::new();
        if let Some(ref creator) = i.created_by {
            parts.push(format!("Created By: {}", creator));
        }
        if let Some(ref repo) = i.source_repo {
            parts.push(format!("Repo: {}", repo));
        }
        if let Some(ref sess) = i.discovered_from_session {
            parts.push(format!("Discovered Session: {}", sess));
        }
        println!("{}", parts.join(" | "));
    }
    if let Some(ref ext) = i.external_ref {
        println!("External Ref: {}", ext);
    }
    if let Some(exp) = i.claim_expires_at {
        println!("Lease Expires: {}", exp.format("%Y-%m-%d %H:%M:%S UTC"));
    }
    if !i.tags.is_empty() {
        println!("Tags: {}", i.tags.join(", "));
    }
    if i.pr_id.is_some() || i.pr_url.is_some() {
        match (&i.pr_id, &i.pr_url) {
            (Some(pid), Some(url)) => println!("PR: {} ({})", pid.green(), url),
            (Some(pid), None) => println!("PR: {}", pid.green()),
            (None, Some(url)) => println!("PR: {}", url),
            (None, None) => {}
        }
    }
    if !i.metadata.is_empty() {
        let pairs: Vec<String> = i
            .metadata
            .iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect();
        println!("Metadata: {}", pairs.join(", "));
    }
    println!(
        "Created: {} | Updated: {}{}",
        i.created_at.format("%Y-%m-%d %H:%M:%S UTC"),
        i.updated_at.format("%Y-%m-%d %H:%M:%S UTC"),
        i.closed_at
            .map(|c| format!(" | Closed: {}", c.format("%Y-%m-%d %H:%M:%S UTC")))
            .unwrap_or_default()
    );

    if let Some(desc) = &i.description {
        if !desc.trim().is_empty() {
            println!("\n{}\n{}", "Description:".bold(), desc);
        }
    }

    if !detail.relations.is_empty() {
        println!("\n{}", "Relations:".bold());
        for r in &detail.relations {
            println!(
                "  {} --[{}]--> {}",
                r.from_issue_id, r.relation_type, r.to_issue_id
            );
        }
    }

    if !detail.commits.is_empty() {
        println!("\n{}", "Commits:".bold());
        for c in &detail.commits {
            let short_sha: String = c.sha.chars().take(10).collect();
            let branch = c
                .branch
                .as_deref()
                .map(|b| format!(" ({})", b))
                .unwrap_or_default();
            let msg = c
                .message
                .as_deref()
                .map(|m| format!(" - {}", m))
                .unwrap_or_default();
            println!("  {}{}{}", short_sha.yellow(), branch, msg);
        }
    }

    if !detail.sessions.is_empty() {
        println!("\n{}", "Sessions:".bold());
        for s in &detail.sessions {
            println!(
                "  [{}] session={} machine={} by {}",
                s.created_at.format("%Y-%m-%d %H:%M"),
                s.session_id.yellow(),
                s.machine_name.cyan(),
                s.author
            );
            if let Some(summary) = &s.summary {
                for line in summary.lines() {
                    println!("    {}", line);
                }
            }
        }
    }

    if !detail.attachments.is_empty() {
        println!("\n{}", "Attachments:".bold());
        for a in &detail.attachments {
            println!(
                "  {}  {}  ({}, {}, by {} at {})",
                a.id.yellow(),
                a.filename.cyan(),
                format_bytes(a.size_bytes),
                a.content_type,
                a.uploaded_by,
                a.created_at.format("%Y-%m-%d %H:%M")
            );
        }
    }

    if !detail.logs.is_empty() {
        println!("\n{}", "Session Logs:".bold());
        for l in &detail.logs {
            println!(
                "  [{}] {}: {}",
                l.created_at.format("%Y-%m-%d %H:%M"),
                l.author.cyan(),
                l.message
            );
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * 1024 * 1024;
    if bytes >= GB {
        format!("{:.1} GiB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MiB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KiB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

pub fn print_attachments(issue_id: &str, attachments: &[IssueAttachment]) {
    if attachments.is_empty() {
        println!("No attachments on {}.", issue_id);
        return;
    }
    let mut table = Table::new();
    table
        .load_preset(UTF8_BORDERS_ONLY)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec!["ID", "FILENAME", "SIZE", "TYPE", "UPLOADED BY", "CREATED"]);
    for a in attachments {
        table.add_row(vec![
            a.id.clone(),
            a.filename.clone(),
            format_bytes(a.size_bytes),
            a.content_type.clone(),
            a.uploaded_by.clone(),
            a.created_at.format("%Y-%m-%d %H:%M").to_string(),
        ]);
    }
    println!("{table}");
}

pub fn print_metadata(issue_id: &str, metadata: &BTreeMap<String, String>) {
    if metadata.is_empty() {
        println!("No metadata on {}.", issue_id);
        return;
    }
    let mut table = Table::new();
    table
        .load_preset(UTF8_BORDERS_ONLY)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec!["KEY", "VALUE"]);
    for (k, v) in metadata {
        table.add_row(vec![k.clone(), v.clone()]);
    }
    println!("{table}");
}

pub fn print_tokens(tokens: &[ApiTokenInfo]) {
    if tokens.is_empty() {
        println!("No scoped API tokens found.");
        return;
    }
    let mut table = Table::new();
    table
        .load_preset(UTF8_BORDERS_ONLY)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec!["ID", "NAME", "PREFIX", "SCOPE", "AGENT", "STATUS"]);
    for t in tokens {
        let status = if t.revoked_at.is_some() {
            "revoked"
        } else {
            "active"
        };
        table.add_row(vec![
            t.id.clone(),
            t.name.clone(),
            t.token_prefix.clone(),
            t.scope.to_string(),
            t.agent_name.clone().unwrap_or_else(|| "-".to_string()),
            status.to_string(),
        ]);
    }
    println!("{table}");
}

pub fn print_webhooks(hooks: &[WebhookInfo]) {
    if hooks.is_empty() {
        println!("No webhooks registered.");
        return;
    }
    let mut table = Table::new();
    table
        .load_preset(UTF8_BORDERS_ONLY)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec!["ID", "URL", "EVENTS", "SECRET", "ACTIVE"]);
    for h in hooks {
        table.add_row(vec![
            h.id.clone(),
            h.url.clone(),
            h.events.join(","),
            if h.has_secret { "yes" } else { "no" }.to_string(),
            if h.active { "yes" } else { "no" }.to_string(),
        ]);
    }
    println!("{table}");
}

fn format_state(state: IssueState) -> String {
    match state {
        IssueState::Open => state.to_string().blue().to_string(),
        IssueState::Processing => state.to_string().yellow().to_string(),
        IssueState::Review => state.to_string().magenta().to_string(),
        IssueState::Blocked => state.to_string().red().to_string(),
        IssueState::Deferred => state.to_string().cyan().to_string(),
        IssueState::Done => state.to_string().green().to_string(),
        IssueState::Closed => state.to_string().dimmed().to_string(),
        IssueState::Cancelled => state.to_string().dimmed().to_string(),
    }
}

pub fn print_tree(graph: &ProjectGraph, root_id: Option<&str>) {
    if graph.issues.is_empty() {
        println!("No issues in project '{}'.", graph.project_id);
        return;
    }

    let issue_map: HashMap<&str, &Issue> =
        graph.issues.iter().map(|i| (i.id.as_str(), i)).collect();

    // child -> parent (from_issue_id --[parent]--> to_issue_id)
    let mut children_of: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut has_parent: HashSet<&str> = HashSet::new();
    let mut blockers_of: HashMap<&str, Vec<&str>> = HashMap::new();

    for r in &graph.relations {
        match r.relation_type {
            RelationType::Parent => {
                children_of
                    .entry(r.to_issue_id.as_str())
                    .or_default()
                    .push(r.from_issue_id.as_str());
                has_parent.insert(r.from_issue_id.as_str());
            }
            RelationType::BlockedBy => {
                blockers_of
                    .entry(r.from_issue_id.as_str())
                    .or_default()
                    .push(r.to_issue_id.as_str());
            }
            _ => {}
        }
    }

    let roots: Vec<&str> = match root_id {
        Some(id) => {
            if !issue_map.contains_key(id) {
                println!("Issue '{}' not found in project '{}'.", id, graph.project_id);
                return;
            }
            vec![id]
        }
        None => graph
            .issues
            .iter()
            .filter(|i| !has_parent.contains(i.id.as_str()))
            .map(|i| i.id.as_str())
            .collect(),
    };

    fn render_node<'a>(
        id: &'a str,
        prefix: &str,
        is_last: bool,
        is_root: bool,
        issue_map: &HashMap<&'a str, &'a Issue>,
        children_of: &HashMap<&'a str, Vec<&'a str>>,
        blockers_of: &HashMap<&'a str, Vec<&'a str>>,
        visited: &mut HashSet<&'a str>,
    ) {
        let connector = if is_root {
            ""
        } else if is_last {
            "└── "
        } else {
            "├── "
        };

        if let Some(issue) = issue_map.get(id) {
            let blockers = blockers_of
                .get(id)
                .map(|b| format!(" [blocked by: {}]", b.join(", ")))
                .unwrap_or_default();
            println!(
                "{}{}{} [P{} {} {}] {}{}",
                prefix,
                connector,
                issue.id.cyan().bold(),
                issue.priority,
                format_state(issue.state),
                issue.issue_type,
                issue.title,
                blockers.yellow()
            );
        } else {
            println!("{}{}{}", prefix, connector, id);
        }

        if !visited.insert(id) {
            return;
        }

        if let Some(children) = children_of.get(id) {
            let child_prefix = if is_root {
                prefix.to_string()
            } else if is_last {
                format!("{}    ", prefix)
            } else {
                format!("{}│   ", prefix)
            };
            for (idx, child_id) in children.iter().enumerate() {
                let last = idx + 1 == children.len();
                render_node(
                    child_id,
                    &child_prefix,
                    last,
                    false,
                    issue_map,
                    children_of,
                    blockers_of,
                    visited,
                );
            }
        }
    }

    let mut visited = HashSet::new();
    for (idx, root) in roots.iter().enumerate() {
        render_node(
            root,
            "",
            idx + 1 == roots.len(),
            true,
            &issue_map,
            &children_of,
            &blockers_of,
            &mut visited,
        );
    }
}
