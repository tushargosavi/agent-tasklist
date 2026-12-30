mod cli;
mod client;
mod config;
mod export;
mod git;
mod output;
mod prompt;
mod tui;

use anyhow::{bail, Context, Result};
use clap::Parser;
use cli::*;
use client::{print_json, ApiClient};
use config::{load_global_config, resolve_config, save_global_config, write_local_config, LocalConfig};
use std::collections::BTreeMap;
use tl_core::*;

#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        eprintln!("error: {:#}", err);
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let args = Cli::parse();
    let cfg = resolve_config(args.server, args.token, args.project, args.author)?;

    // Commands that do not require an API token or server connection
    if matches!(args.command, Commands::Prompt) {
        if args.json {
            print_json(&serde_json::json!({ "prompt": prompt::AGENTS_MD_PROMPT }))?;
        } else {
            print!("{}", prompt::AGENTS_MD_PROMPT);
        }
        return Ok(());
    }

    if let Commands::Config { action } = args.command {
        match action {
            ConfigAction::Show => {
                if args.json {
                    print_json(&cfg)?;
                } else {
                    println!("server: {}", cfg.server);
                    println!(
                        "token: {}",
                        if cfg.token.is_some() { "(set)" } else { "(not set)" }
                    );
                    println!("project: {}", cfg.project.as_deref().unwrap_or("(not set)"));
                    println!("author: {}", cfg.author);
                    if let Some(p) = &cfg.local_config_path {
                        println!("local_config: {}", p.display());
                    }
                    if let Some(p) = &cfg.global_config_path {
                        println!("global_config: {}", p.display());
                    }
                }
            }
            ConfigAction::Set {
                server,
                token,
                author,
            } => {
                let (mut global, _) = load_global_config()?;
                if let Some(s) = server {
                    global.server = Some(s);
                }
                if let Some(t) = token {
                    global.token = Some(t);
                }
                if let Some(a) = author {
                    global.author = Some(a);
                }
                let path = save_global_config(&global)?;
                if args.json {
                    print_json(&serde_json::json!({ "saved": path }))?;
                } else {
                    println!("Saved configuration to {}", path.display());
                }
            }
        }
        return Ok(());
    }

    if let Commands::Project {
        action: ProjectAction::Use { slug },
    } = args.command
    {
        let cwd = std::env::current_dir()?;
        let path = write_local_config(
            &cwd,
            &LocalConfig {
                project: Some(slug.clone()),
                server: Some(cfg.server.clone()),
            },
        )?;
        if args.json {
            print_json(&serde_json::json!({ "project": slug, "config": path }))?;
        } else {
            println!("Active project set to '{}' in {}", slug, path.display());
        }
        return Ok(());
    }

    let token = cfg.require_token()?;
    let client = ApiClient::new(&cfg.server, token)?;

    match args.command {
        Commands::Init {
            slug,
            name,
            prefix,
            desc,
        } => {
            let proj = client
                .create_project(&CreateProjectRequest {
                    id: slug.clone(),
                    name,
                    prefix,
                    description: desc,
                })
                .await?;
            let cwd = std::env::current_dir()?;
            let local_path = write_local_config(
                &cwd,
                &LocalConfig {
                    project: Some(proj.id.clone()),
                    server: Some(cfg.server.clone()),
                },
            )?;
            if args.json {
                print_json(&proj)?;
            } else {
                println!(
                    "Initialized project '{}' (prefix: {}) and wrote {}",
                    proj.id,
                    proj.prefix,
                    local_path.display()
                );
            }
        }

        Commands::Project { action } => match action {
            ProjectAction::List => {
                let projects = client.list_projects().await?;
                if args.json {
                    print_json(&projects)?;
                } else {
                    output::print_projects(&projects);
                }
            }
            ProjectAction::Create {
                slug,
                name,
                prefix,
                desc,
            } => {
                let proj = client
                    .create_project(&CreateProjectRequest {
                        id: slug,
                        name,
                        prefix,
                        description: desc,
                    })
                    .await?;
                if args.json {
                    print_json(&proj)?;
                } else {
                    println!("Created project '{}' (prefix: {})", proj.id, proj.prefix);
                }
            }
            ProjectAction::Delete { slug } => {
                client.delete_project(&slug).await?;
                if args.json {
                    print_json(&serde_json::json!({ "deleted": slug }))?;
                } else {
                    println!("Deleted project '{}'", slug);
                }
            }
            ProjectAction::Use { .. } => unreachable!(),
        },

        Commands::Create(c) => {
            let project = cfg.require_project()?;
            let metadata = parse_kv_pairs(&c.meta)?;
            let created_by = c.created_by.or_else(|| Some(cfg.author.clone()));
            let detail = client
                .create_issue(
                    project,
                    &CreateIssueRequest {
                        id: c.id,
                        title: c.title,
                        description: c.desc,
                        issue_type: c.issue_type,
                        state: c.state,
                        priority: c.priority,
                        assignee: c.assignee,
                        created_by,
                        external_ref: c.external_ref,
                        source_repo: c.source_repo,
                        discovered_from_session: c.discovered_from_session,
                        pr_id: c.pr_id,
                        pr_url: c.pr_url,
                        tags: c.tags,
                        metadata,
                        parent_id: c.parent,
                        blocked_by: c.blocked_by,
                        discovered_from: c.discovered_from,
                    },
                )
                .await?;
            if args.json {
                print_json(&detail)?;
            } else {
                println!("Created {} — {}", detail.issue.id, detail.issue.title);
            }
        }

        Commands::Show { id } => {
            let detail = client.get_issue(&id).await?;
            if args.json {
                print_json(&detail)?;
            } else {
                output::print_issue_detail(&detail);
            }
        }

        Commands::List(l) => {
            let project = cfg.require_project()?;
            let (priority, min_priority, max_priority) = parse_priority_filter(l.priority.as_deref())?;
            let assignee = if l.mine {
                Some(cfg.author.clone())
            } else {
                l.assignee
            };

            let issues = client
                .list_issues(
                    project,
                    &ListIssuesQuery {
                        state: l.state,
                        include_closed: if l.all { Some(true) } else { None },
                        issue_type: l.issue_type,
                        priority,
                        min_priority,
                        max_priority,
                        assignee,
                        unassigned: if l.unassigned { Some(true) } else { None },
                        created_by: l.created_by,
                        source_repo: l.source_repo,
                        discovered_from_session: l.discovered_from_session,
                        tag: l.tag,
                        pr_id: l.pr_id,
                        session_id: l.session_id,
                        machine_name: l.machine_name,
                        meta: join_meta_filters(&l.meta),
                        q: l.query,
                        limit: l.limit,
                        offset: None,
                    },
                )
                .await?;
            if args.json {
                print_json(&issues)?;
            } else {
                output::print_issues(&issues);
            }
        }

        Commands::Ready(r) => {
            let project = cfg.require_project()?;
            let issues = client
                .ready_issues(
                    project,
                    &ReadyIssuesQuery {
                        issue_type: r.issue_type,
                        tag: r.tag,
                        meta: join_meta_filters(&r.meta),
                        limit: Some(r.limit),
                    },
                )
                .await?;
            if args.json {
                print_json(&issues)?;
            } else {
                output::print_issues(&issues);
            }
        }

        Commands::Claim { id, assignee, ttl } => {
            let owner = assignee.unwrap_or_else(|| cfg.author.clone());
            let detail = client.claim_issue(&id, &owner, ttl).await?;
            if args.json {
                print_json(&detail)?;
            } else {
                let lease = detail
                    .issue
                    .claim_expires_at
                    .map(|dt| format!(", lease until {}", dt.format("%Y-%m-%d %H:%M:%S UTC")))
                    .unwrap_or_default();
                println!(
                    "Claimed {} as {} (state: {}{})",
                    detail.issue.id, owner, detail.issue.state, lease
                );
            }
        }

        Commands::Heartbeat { id, assignee, ttl } => {
            let owner = assignee.unwrap_or_else(|| cfg.author.clone());
            let detail = client.heartbeat_claim(&id, &owner, ttl).await?;
            if args.json {
                print_json(&detail)?;
            } else {
                let exp = detail
                    .issue
                    .claim_expires_at
                    .map(|dt| dt.format("%Y-%m-%d %H:%M:%S UTC").to_string())
                    .unwrap_or_else(|| "-".to_string());
                println!("Renewed claim lease on {} until {}", detail.issue.id, exp);
            }
        }

        Commands::Unclaim { id, keep_state } => {
            let detail = client.unclaim_issue(&id, !keep_state).await?;
            if args.json {
                print_json(&detail)?;
            } else {
                println!(
                    "Released claim on {} (state: {})",
                    detail.issue.id, detail.issue.state
                );
            }
        }

        Commands::State { id, state } => {
            let detail = client
                .update_issue(
                    &id,
                    &UpdateIssueRequest {
                        state: Some(state),
                        ..Default::default()
                    },
                )
                .await?;
            if args.json {
                print_json(&detail)?;
            } else {
                println!("Updated {} -> state '{}'", detail.issue.id, detail.issue.state);
            }
        }

        Commands::Defer { id } => {
            let detail = client
                .update_issue(
                    &id,
                    &UpdateIssueRequest {
                        state: Some(IssueState::Deferred),
                        ..Default::default()
                    },
                )
                .await?;
            if args.json {
                print_json(&detail)?;
            } else {
                println!("Deferred {}", detail.issue.id);
            }
        }

        Commands::Cancel { id } => {
            let detail = client
                .update_issue(
                    &id,
                    &UpdateIssueRequest {
                        state: Some(IssueState::Cancelled),
                        ..Default::default()
                    },
                )
                .await?;
            if args.json {
                print_json(&detail)?;
            } else {
                println!("Cancelled {}", detail.issue.id);
            }
        }

        Commands::Done { id } => {
            let detail = client
                .update_issue(
                    &id,
                    &UpdateIssueRequest {
                        state: Some(IssueState::Done),
                        ..Default::default()
                    },
                )
                .await?;
            if args.json {
                print_json(&detail)?;
            } else {
                println!("Marked {} as done", detail.issue.id);
            }
        }

        Commands::Close { id } => {
            let detail = client
                .update_issue(
                    &id,
                    &UpdateIssueRequest {
                        state: Some(IssueState::Closed),
                        ..Default::default()
                    },
                )
                .await?;
            if args.json {
                print_json(&detail)?;
            } else {
                println!("Closed {}", detail.issue.id);
            }
        }

        Commands::Reopen { id } => {
            let detail = client
                .update_issue(
                    &id,
                    &UpdateIssueRequest {
                        state: Some(IssueState::Open),
                        ..Default::default()
                    },
                )
                .await?;
            if args.json {
                print_json(&detail)?;
            } else {
                println!("Reopened {}", detail.issue.id);
            }
        }

        Commands::Update(u) => {
            let assignee = if u.clear_assignee {
                Some(None)
            } else {
                u.assignee.map(Some)
            };
            let pr_id = if u.clear_pr {
                Some(None)
            } else {
                u.pr_id.map(Some)
            };
            let pr_url = if u.clear_pr {
                Some(None)
            } else {
                u.pr_url.map(Some)
            };
            let set_metadata = parse_kv_pairs(&u.set_meta)?;
            let detail = client
                .update_issue(
                    &u.id,
                    &UpdateIssueRequest {
                        title: u.title,
                        description: u.desc.map(Some),
                        issue_type: u.issue_type,
                        state: u.state,
                        priority: u.priority,
                        assignee,
                        created_by: u.created_by.map(Some),
                        external_ref: u.external_ref.map(Some),
                        source_repo: u.source_repo.map(Some),
                        discovered_from_session: u.discovered_from_session.map(Some),
                        pr_id,
                        pr_url,
                        tags: None,
                        add_tags: u.add_tags,
                        remove_tags: u.remove_tags,
                        metadata: None,
                        set_metadata,
                        remove_metadata: u.remove_meta,
                    },
                )
                .await?;
            if args.json {
                print_json(&detail)?;
            } else {
                output::print_issue_detail(&detail);
            }
        }

        Commands::Delete { id } => {
            client.delete_issue(&id).await?;
            if args.json {
                print_json(&serde_json::json!({ "deleted": id }))?;
            } else {
                println!("Deleted {}", id);
            }
        }

        Commands::Link(l) => {
            let rels = collect_relations(&l)?;
            let mut last_detail = None;
            for req in rels {
                last_detail = Some(client.add_relation(&l.id, &req).await?);
            }
            if let Some(detail) = last_detail {
                if args.json {
                    print_json(&detail)?;
                } else {
                    output::print_issue_detail(&detail);
                }
            }
        }

        Commands::Unlink(l) => {
            let rels = collect_relations(&l)?;
            let mut last_detail = None;
            for req in rels {
                last_detail = Some(client.remove_relation(&l.id, &req).await?);
            }
            if let Some(detail) = last_detail {
                if args.json {
                    print_json(&detail)?;
                } else {
                    output::print_issue_detail(&detail);
                }
            }
        }

        Commands::Log { id, message } => {
            let entry = client
                .add_log(
                    &id,
                    &AddLogRequest {
                        author: cfg.author.clone(),
                        message,
                    },
                )
                .await?;
            if args.json {
                print_json(&entry)?;
            } else {
                println!("Logged note #{} on {}", entry.id, entry.issue_id);
            }
        }

        Commands::Commit {
            id,
            sha,
            branch,
            message,
        } => {
            let (sha, branch, message) = match sha {
                Some(s) => (s, branch, message),
                None => {
                    let head = git::detect_head()?;
                    (
                        head.sha,
                        branch.or(head.branch),
                        message.or(head.message),
                    )
                }
            };
            let entry = client
                .add_commit(&id, &AddCommitRequest { sha, branch, message })
                .await?;
            if args.json {
                print_json(&entry)?;
            } else {
                let short_sha: String = entry.sha.chars().take(10).collect();
                println!("Linked commit {} to {}", short_sha, entry.issue_id);
            }
        }

        Commands::Session(s) => {
            let summary = match (s.summary, s.summary_file) {
                (Some(_), Some(_)) => {
                    bail!("specify either --summary or --summary-file, not both");
                }
                (Some(text), None) => Some(text),
                (None, Some(path)) => {
                    let content = std::fs::read_to_string(&path)
                        .with_context(|| format!("failed to read summary file {}", path.display()))?;
                    Some(content)
                }
                (None, None) => None,
            };
            let machine_name = s.machine.unwrap_or_else(detect_machine_name);
            let entry = client
                .add_session(
                    &s.id,
                    &AddSessionRequest {
                        session_id: s.session_id,
                        machine_name,
                        author: cfg.author.clone(),
                        summary,
                    },
                )
                .await?;
            if args.json {
                print_json(&entry)?;
            } else {
                println!(
                    "Recorded session {} (machine: {}) on {}",
                    entry.session_id, entry.machine_name, entry.issue_id
                );
            }
        }

        Commands::Pr(p) => {
            let (pr_id, pr_url) = if p.clear {
                (Some(None), Some(None))
            } else {
                if p.pr_id.is_none() && p.url.is_none() {
                    bail!("provide a PR ID, --url, or --clear");
                }
                (p.pr_id.map(Some), p.url.map(Some))
            };
            let detail = client
                .update_issue(
                    &p.id,
                    &UpdateIssueRequest {
                        pr_id,
                        pr_url,
                        ..Default::default()
                    },
                )
                .await?;
            if args.json {
                print_json(&detail)?;
            } else if p.clear {
                println!("Cleared PR on {}", detail.issue.id);
            } else {
                println!(
                    "Updated PR on {} -> {}",
                    detail.issue.id,
                    detail
                        .issue
                        .pr_id
                        .as_deref()
                        .or(detail.issue.pr_url.as_deref())
                        .unwrap_or("-")
                );
            }
        }

        Commands::Meta { action } => match action {
            MetaAction::Set { id, pairs } => {
                let entries = parse_kv_pairs(&pairs)?;
                let detail = client.set_metadata(&id, entries).await?;
                if args.json {
                    print_json(&detail)?;
                } else {
                    output::print_metadata(&detail.issue.id, &detail.issue.metadata);
                }
            }
            MetaAction::Rm { id, keys } => {
                let mut last_detail = None;
                for key in keys {
                    last_detail = Some(client.delete_metadata(&id, &key).await?);
                }
                if let Some(detail) = last_detail {
                    if args.json {
                        print_json(&detail)?;
                    } else {
                        output::print_metadata(&detail.issue.id, &detail.issue.metadata);
                    }
                }
            }
            MetaAction::List { id } => {
                let detail = client.get_issue(&id).await?;
                if args.json {
                    print_json(&detail.issue.metadata)?;
                } else {
                    output::print_metadata(&detail.issue.id, &detail.issue.metadata);
                }
            }
        },

        Commands::Attach { action } => match action {
            AttachAction::Add { id, files, name } => {
                if name.is_some() && files.len() > 1 {
                    bail!("--name can only be used when uploading a single file");
                }
                let mut uploaded = Vec::with_capacity(files.len());
                for file in &files {
                    let att = client
                        .upload_attachment(&id, file, name.as_deref(), &cfg.author)
                        .await?;
                    uploaded.push(att);
                }
                if args.json {
                    if uploaded.len() == 1 {
                        print_json(&uploaded[0])?;
                    } else {
                        print_json(&uploaded)?;
                    }
                } else {
                    for att in &uploaded {
                        println!(
                            "Attached {} ({}, id: {}) to {}",
                            att.filename,
                            output::format_bytes(att.size_bytes),
                            att.id,
                            att.issue_id
                        );
                    }
                }
            }
            AttachAction::List { id } => {
                let attachments = client.list_attachments(&id).await?;
                if args.json {
                    print_json(&attachments)?;
                } else {
                    output::print_attachments(&id, &attachments);
                }
            }
            AttachAction::Download {
                id,
                attachment_id,
                output,
            } => {
                let (bytes, suggested_name) =
                    client.download_attachment(&id, &attachment_id).await?;
                let out_path = match output {
                    Some(p) => p,
                    None => {
                        let safe = tl_core::sanitize_filename(
                            suggested_name.as_deref().unwrap_or(&attachment_id),
                        );
                        std::path::PathBuf::from(safe)
                    }
                };
                tokio::fs::write(&out_path, &bytes)
                    .await
                    .with_context(|| format!("failed to write {}", out_path.display()))?;
                if args.json {
                    print_json(&serde_json::json!({
                        "issue_id": id,
                        "attachment_id": attachment_id,
                        "path": out_path.display().to_string(),
                        "size_bytes": bytes.len(),
                    }))?;
                } else {
                    println!(
                        "Downloaded {} ({}) to {}",
                        attachment_id,
                        output::format_bytes(bytes.len() as u64),
                        out_path.display()
                    );
                }
            }
            AttachAction::Delete { id, attachment_id } => {
                client.delete_attachment(&id, &attachment_id).await?;
                if args.json {
                    print_json(&serde_json::json!({
                        "deleted": attachment_id,
                        "issue_id": id,
                    }))?;
                } else {
                    println!("Deleted attachment {} from {}", attachment_id, id);
                }
            }
        },

        Commands::Tree { id } => {
            let project = cfg.require_project()?;
            let graph = client.project_graph(project).await?;
            if args.json {
                print_json(&graph)?;
            } else {
                output::print_tree(&graph, id.as_deref());
            }
        }

        Commands::Watch { all_projects } => {
            let project = if all_projects {
                None
            } else {
                cfg.project.as_deref()
            };
            client.watch_events(project, args.json).await?;
        }

        Commands::Token { action } => match action {
            TokenAction::Create { name, scope, agent } => {
                let created = client
                    .create_token(&CreateTokenRequest {
                        name,
                        scope,
                        agent_name: agent,
                    })
                    .await?;
                if args.json {
                    print_json(&created)?;
                } else {
                    println!(
                        "Created token '{}' (id: {}, scope: {})",
                        created.info.name, created.info.id, created.info.scope
                    );
                    println!("Token (save now — shown only once): {}", created.token);
                }
            }
            TokenAction::List => {
                let tokens = client.list_tokens().await?;
                if args.json {
                    print_json(&tokens)?;
                } else {
                    output::print_tokens(&tokens);
                }
            }
            TokenAction::Revoke { id } => {
                client.revoke_token(&id).await?;
                if args.json {
                    print_json(&serde_json::json!({ "revoked": id }))?;
                } else {
                    println!("Revoked token '{}'", id);
                }
            }
        },

        Commands::Webhook { action } => match action {
            WebhookAction::Add {
                url,
                events,
                secret,
            } => {
                let info = client
                    .create_webhook(&CreateWebhookRequest {
                        url,
                        events,
                        secret,
                    })
                    .await?;
                if args.json {
                    print_json(&info)?;
                } else {
                    println!(
                        "Registered webhook {} -> {} (events: {})",
                        info.id,
                        info.url,
                        info.events.join(",")
                    );
                }
            }
            WebhookAction::List => {
                let hooks = client.list_webhooks().await?;
                if args.json {
                    print_json(&hooks)?;
                } else {
                    output::print_webhooks(&hooks);
                }
            }
            WebhookAction::Rm { id } => {
                client.delete_webhook(&id).await?;
                if args.json {
                    print_json(&serde_json::json!({ "deleted": id }))?;
                } else {
                    println!("Removed webhook '{}'", id);
                }
            }
        },

        Commands::Export { format, output } => {
            let project = cfg.require_project()?;
            let fmt: export::ExportFormat = format
                .parse()
                .map_err(anyhow::Error::msg)?;
            let graph = client.project_graph(project).await?;
            let mut details = Vec::with_capacity(graph.issues.len());
            for issue in &graph.issues {
                details.push(client.get_issue(&issue.id).await?);
            }
            let payload = export::ProjectExport {
                project_id: project.to_string(),
                exported_at: chrono::Utc::now(),
                issues: details,
                relations: graph.relations,
            };
            let rendered = match fmt {
                export::ExportFormat::Json => serde_json::to_string_pretty(&payload)?,
                export::ExportFormat::Markdown => export::render_markdown(&payload),
            };
            if let Some(path) = output {
                std::fs::write(&path, &rendered)
                    .with_context(|| format!("failed to write export file {}", path.display()))?;
                if args.json {
                    print_json(&serde_json::json!({
                        "exported": payload.issues.len(),
                        "path": path
                    }))?;
                } else {
                    println!(
                        "Exported {} issue(s) to {}",
                        payload.issues.len(),
                        path.display()
                    );
                }
            } else {
                println!("{}", rendered);
            }
        }

        Commands::Import { file, format } => {
            let project = cfg.require_project()?;
            let explicit_fmt = format
                .as_deref()
                .map(|s| s.parse::<export::ImportFormat>().map_err(anyhow::Error::msg))
                .transpose()?;
            let fmt = export::detect_import_format(&file, explicit_fmt);
            let raw = export::read_import_file(&file)?;
            let parsed = match fmt {
                export::ImportFormat::Json => export::parse_json_import(&raw)?,
                export::ImportFormat::Markdown => export::parse_markdown_import(&raw)?,
                export::ImportFormat::BrBeads => export::parse_br_beads_import(&raw)?,
            };

            let mut id_map = std::collections::HashMap::new();
            let mut imported_issues = 0usize;
            for spec in parsed.issues {
                let created = client.create_issue(project, &spec.req).await?;
                let new_id = created.issue.id.clone();
                if let Some(old_id) = spec.old_id {
                    id_map.insert(old_id, new_id.clone());
                }
                for log in spec.logs {
                    let _ = client.add_log(&new_id, &log).await;
                }
                for commit in spec.commits {
                    let _ = client.add_commit(&new_id, &commit).await;
                }
                for sess in spec.sessions {
                    let _ = client.add_session(&new_id, &sess).await;
                }
                imported_issues += 1;
            }

            let mut imported_relations = 0usize;
            for (from_old, to_old, rtype) in parsed.relations {
                if let (Some(from_new), Some(to_new)) = (id_map.get(&from_old), id_map.get(&to_old))
                {
                    if client
                        .add_relation(
                            from_new,
                            &RelationRequest {
                                relation_type: rtype,
                                target_id: to_new.clone(),
                            },
                        )
                        .await
                        .is_ok()
                    {
                        imported_relations += 1;
                    }
                }
            }

            if args.json {
                print_json(&serde_json::json!({
                    "imported_issues": imported_issues,
                    "imported_relations": imported_relations,
                    "id_map": export::build_id_map_summary(&id_map)
                }))?;
            } else {
                println!(
                    "Imported {} issue(s) and {} relation(s) into '{}'",
                    imported_issues, imported_relations, project
                );
            }
        }

        Commands::Tui => {
            let project = cfg.require_project()?;
            tui::run_tui(&client, project, &cfg.author).await?;
        }

        Commands::Prompt | Commands::Config { .. } => unreachable!(),
    }

    Ok(())
}

fn collect_relations(l: &LinkArgs) -> Result<Vec<RelationRequest>> {
    let mut out = Vec::new();
    if let Some(t) = &l.parent {
        out.push(RelationRequest {
            relation_type: RelationType::Parent,
            target_id: t.clone(),
        });
    }
    if let Some(t) = &l.blocked_by {
        out.push(RelationRequest {
            relation_type: RelationType::BlockedBy,
            target_id: t.clone(),
        });
    }
    if let Some(t) = &l.relates_to {
        out.push(RelationRequest {
            relation_type: RelationType::RelatesTo,
            target_id: t.clone(),
        });
    }
    if let Some(t) = &l.duplicates {
        out.push(RelationRequest {
            relation_type: RelationType::Duplicates,
            target_id: t.clone(),
        });
    }
    if let Some(t) = &l.discovered_from {
        out.push(RelationRequest {
            relation_type: RelationType::DiscoveredFrom,
            target_id: t.clone(),
        });
    }
    if out.is_empty() {
        bail!("specify at least one relation flag: --parent, --blocked-by, --relates, --duplicates, or --discovered-from");
    }
    Ok(out)
}

fn parse_priority_filter(input: Option<&str>) -> Result<(Option<u8>, Option<u8>, Option<u8>)> {
    let Some(raw) = input else {
        return Ok((None, None, None));
    };
    if let Some((a, b)) = raw.split_once("..") {
        let min_p: u8 = a.trim().parse().context("invalid min priority in range")?;
        let max_p: u8 = b.trim().parse().context("invalid max priority in range")?;
        validate_priority(min_p).map_err(anyhow::Error::msg)?;
        validate_priority(max_p).map_err(anyhow::Error::msg)?;
        Ok((None, Some(min_p), Some(max_p)))
    } else {
        let p: u8 = raw.trim().parse().context("invalid priority value")?;
        validate_priority(p).map_err(anyhow::Error::msg)?;
        Ok((Some(p), None, None))
    }
}

fn parse_kv_pairs(pairs: &[String]) -> Result<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    for raw in pairs {
        let Some((k, v)) = raw.split_once('=') else {
            bail!("invalid metadata '{}': expected key=value format", raw);
        };
        let key = k.trim();
        validate_meta_key(key).map_err(anyhow::Error::msg)?;
        map.insert(key.to_string(), v.to_string());
    }
    Ok(map)
}

fn join_meta_filters(filters: &[String]) -> Option<String> {
    if filters.is_empty() {
        None
    } else {
        Some(filters.join(","))
    }
}

fn detect_machine_name() -> String {
    if let Ok(h) = std::env::var("HOSTNAME") {
        let trimmed = h.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Ok(h) = std::fs::read_to_string("/etc/hostname") {
        let trimmed = h.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Ok(out) = std::process::Command::new("hostname").output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    "unknown".to_string()
}
