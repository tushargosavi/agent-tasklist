use comfy_table::{presets::UTF8_BORDERS_ONLY, ContentArrangement, Table};
use owo_colors::OwoColorize;
use std::collections::BTreeMap;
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

fn format_state(state: IssueState) -> String {
    match state {
        IssueState::Open => state.to_string().blue().to_string(),
        IssueState::Processing => state.to_string().yellow().to_string(),
        IssueState::Review => state.to_string().magenta().to_string(),
        IssueState::Done => state.to_string().green().to_string(),
        IssueState::Closed => state.to_string().dimmed().to_string(),
    }
}
