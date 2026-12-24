use crate::client::ApiClient;
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Terminal;
use std::io;
use std::time::Duration;
use tl_core::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StateFilter {
    All,
    Active,
    Open,
    Processing,
    Review,
    Blocked,
    Deferred,
    Done,
    Closed,
    Cancelled,
}

impl StateFilter {
    fn next(self) -> Self {
        match self {
            Self::All => Self::Active,
            Self::Active => Self::Open,
            Self::Open => Self::Processing,
            Self::Processing => Self::Review,
            Self::Review => Self::Blocked,
            Self::Blocked => Self::Deferred,
            Self::Deferred => Self::Done,
            Self::Done => Self::Closed,
            Self::Closed => Self::Cancelled,
            Self::Cancelled => Self::All,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Active => "active",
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

    fn matches(self, state: IssueState) -> bool {
        match self {
            Self::All => true,
            Self::Active => !state.is_terminal(),
            Self::Open => state == IssueState::Open,
            Self::Processing => state == IssueState::Processing,
            Self::Review => state == IssueState::Review,
            Self::Blocked => state == IssueState::Blocked,
            Self::Deferred => state == IssueState::Deferred,
            Self::Done => state == IssueState::Done,
            Self::Closed => state == IssueState::Closed,
            Self::Cancelled => state == IssueState::Cancelled,
        }
    }
}

struct App {
    project: String,
    author: String,
    all_issues: Vec<Issue>,
    filtered_indices: Vec<usize>,
    list_state: ListState,
    selected_detail: Option<IssueDetail>,
    state_filter: StateFilter,
    search: String,
    search_mode: bool,
    detail_scroll: u16,
    status_msg: String,
}

impl App {
    fn new(project: String, author: String) -> Self {
        Self {
            project,
            author,
            all_issues: Vec::new(),
            filtered_indices: Vec::new(),
            list_state: ListState::default(),
            selected_detail: None,
            state_filter: StateFilter::All,
            search: String::new(),
            search_mode: false,
            detail_scroll: 0,
            status_msg: "Ready".to_string(),
        }
    }

    fn apply_filters(&mut self) {
        let q = self.search.trim().to_ascii_lowercase();
        self.filtered_indices = self
            .all_issues
            .iter()
            .enumerate()
            .filter(|(_, i)| {
                if !self.state_filter.matches(i.state) {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                i.id.to_ascii_lowercase().contains(&q)
                    || i.title.to_ascii_lowercase().contains(&q)
                    || i.description
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .contains(&q)
                    || i.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
            })
            .map(|(idx, _)| idx)
            .collect();

        if self.filtered_indices.is_empty() {
            self.list_state.select(None);
            self.selected_detail = None;
        } else {
            let sel = self
                .list_state
                .selected()
                .unwrap_or(0)
                .min(self.filtered_indices.len() - 1);
            self.list_state.select(Some(sel));
        }
    }

    fn selected_issue(&self) -> Option<&Issue> {
        let sel = self.list_state.selected()?;
        let idx = *self.filtered_indices.get(sel)?;
        self.all_issues.get(idx)
    }

    fn move_selection(&mut self, delta: isize) {
        if self.filtered_indices.is_empty() {
            return;
        }
        let len = self.filtered_indices.len() as isize;
        let cur = self.list_state.selected().unwrap_or(0) as isize;
        let next = (cur + delta).clamp(0, len - 1) as usize;
        self.list_state.select(Some(next));
        self.detail_scroll = 0;
    }

    async fn refresh(&mut self, client: &ApiClient) {
        match client
            .list_issues(
                &self.project,
                &ListIssuesQuery {
                    include_closed: Some(true),
                    limit: Some(500),
                    ..Default::default()
                },
            )
            .await
        {
            Ok(issues) => {
                self.all_issues = issues;
                self.apply_filters();
                self.status_msg = format!("Loaded {} issues", self.all_issues.len());
                self.load_selected_detail(client).await;
            }
            Err(err) => {
                self.status_msg = format!("Error: {}", err);
            }
        }
    }

    async fn load_selected_detail(&mut self, client: &ApiClient) {
        let Some(id) = self.selected_issue().map(|i| i.id.clone()) else {
            self.selected_detail = None;
            return;
        };
        match client.get_issue(&id).await {
            Ok(detail) => {
                self.selected_detail = Some(detail);
            }
            Err(err) => {
                self.status_msg = format!("Failed to load {}: {}", id, err);
            }
        }
    }
}

pub async fn run_tui(client: &ApiClient, project: &str, author: &str) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(project.to_string(), author.to_string());
    app.refresh(client).await;

    let res = run_loop(&mut terminal, &mut app, client).await;

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    res
}

async fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    client: &ApiClient,
) -> Result<()> {
    loop {
        terminal.draw(|f| draw_ui(f, app))?;

        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }

        if app.search_mode {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => {
                    app.search_mode = false;
                    app.load_selected_detail(client).await;
                }
                KeyCode::Backspace => {
                    app.search.pop();
                    app.apply_filters();
                }
                KeyCode::Char(c) => {
                    app.search.push(c);
                    app.apply_filters();
                }
                _ => {}
            }
            continue;
        }

        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => break,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
            KeyCode::Down | KeyCode::Char('j') => {
                app.move_selection(1);
                app.load_selected_detail(client).await;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.move_selection(-1);
                app.load_selected_detail(client).await;
            }
            KeyCode::Char('g') => {
                app.list_state.select(if app.filtered_indices.is_empty() {
                    None
                } else {
                    Some(0)
                });
                app.detail_scroll = 0;
                app.load_selected_detail(client).await;
            }
            KeyCode::Char('G') => {
                if !app.filtered_indices.is_empty() {
                    app.list_state.select(Some(app.filtered_indices.len() - 1));
                    app.detail_scroll = 0;
                    app.load_selected_detail(client).await;
                }
            }
            KeyCode::PageDown => {
                app.detail_scroll = app.detail_scroll.saturating_add(5);
            }
            KeyCode::PageUp => {
                app.detail_scroll = app.detail_scroll.saturating_sub(5);
            }
            KeyCode::Char('s') => {
                app.state_filter = app.state_filter.next();
                app.apply_filters();
                app.load_selected_detail(client).await;
            }
            KeyCode::Char('/') => {
                app.search_mode = true;
            }
            KeyCode::Char('r') => {
                app.refresh(client).await;
            }
            KeyCode::Char('c') => {
                if let Some(issue) = app.selected_issue().cloned() {
                    let action_res = if issue.assignee.is_some() {
                        client.unclaim_issue(&issue.id, true).await
                    } else {
                        client.claim_issue(&issue.id, &app.author, None).await
                    };
                    match action_res {
                        Ok(_) => {
                            app.status_msg = format!("Updated claim on {}", issue.id);
                            app.refresh(client).await;
                        }
                        Err(err) => {
                            app.status_msg = format!("Claim error: {}", err);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn state_color(state: IssueState) -> Color {
    match state {
        IssueState::Open => Color::Blue,
        IssueState::Processing => Color::Yellow,
        IssueState::Review => Color::Magenta,
        IssueState::Blocked => Color::Red,
        IssueState::Deferred => Color::Cyan,
        IssueState::Done => Color::Green,
        IssueState::Closed => Color::DarkGray,
        IssueState::Cancelled => Color::DarkGray,
    }
}

fn draw_ui(f: &mut ratatui::Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(2),
        ])
        .split(f.area());

    // Header
    let search_display = if app.search_mode {
        format!("/{}_", app.search)
    } else if app.search.is_empty() {
        "-".to_string()
    } else {
        app.search.clone()
    };
    let header = Paragraph::new(Line::from(vec![
        Span::styled(
            format!(" Tasklist [{}] ", app.project),
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            "| Filter: {} | Search: {} | Showing {}/{} ",
            app.state_filter.label(),
            search_display,
            app.filtered_indices.len(),
            app.all_issues.len()
        )),
    ]))
    .block(Block::default().borders(Borders::ALL).title("tl tui"));
    f.render_widget(header, chunks[0]);

    // Body split
    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(44), Constraint::Percentage(56)])
        .split(chunks[1]);

    // Issues list
    let items: Vec<ListItem> = app
        .filtered_indices
        .iter()
        .map(|&idx| {
            let i = &app.all_issues[idx];
            ListItem::new(Line::from(vec![
                Span::styled(format!("P{} ", i.priority), Style::default().fg(Color::Yellow)),
                Span::styled(
                    format!("{:<10} ", i.state.as_str()),
                    Style::default().fg(state_color(i.state)),
                ),
                Span::styled(
                    format!("{} ", i.id),
                    Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                ),
                Span::raw(i.title.clone()),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title("Issues"))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");
    f.render_stateful_widget(list, body[0], &mut app.list_state);

    // Detail pane
    let detail_lines = build_detail_lines(app.selected_detail.as_ref());
    let detail = Paragraph::new(detail_lines)
        .block(Block::default().borders(Borders::ALL).title("Details"))
        .wrap(Wrap { trim: false })
        .scroll((app.detail_scroll, 0));
    f.render_widget(detail, body[1]);

    // Footer
    let footer = Paragraph::new(Line::from(vec![
        Span::styled(" j/k", Style::default().fg(Color::Cyan)),
        Span::raw(":nav "),
        Span::styled("s", Style::default().fg(Color::Cyan)),
        Span::raw(":state "),
        Span::styled("/", Style::default().fg(Color::Cyan)),
        Span::raw(":search "),
        Span::styled("c", Style::default().fg(Color::Cyan)),
        Span::raw(":claim/unclaim "),
        Span::styled("PgUp/PgDn", Style::default().fg(Color::Cyan)),
        Span::raw(":scroll "),
        Span::styled("r", Style::default().fg(Color::Cyan)),
        Span::raw(":refresh "),
        Span::styled("q", Style::default().fg(Color::Cyan)),
        Span::raw(format!(":quit  |  {}", app.status_msg)),
    ]));
    f.render_widget(footer, chunks[2]);
}

fn build_detail_lines(detail: Option<&IssueDetail>) -> Vec<Line<'static>> {
    let Some(d) = detail else {
        return vec![Line::from("Select an issue to inspect details.")];
    };
    let i = &d.issue;
    let mut lines = vec![
        Line::from(vec![
            Span::styled(
                format!("{}  ", i.id),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::styled(i.title.clone(), Style::default().add_modifier(Modifier::BOLD)),
        ]),
        Line::from(format!(
            "State: {} | Priority: P{} | Type: {} | Assignee: {}",
            i.state,
            i.priority,
            i.issue_type,
            i.assignee.as_deref().unwrap_or("-")
        )),
    ];

    if !i.tags.is_empty() {
        lines.push(Line::from(format!("Tags: {}", i.tags.join(", "))));
    }
    if i.pr_id.is_some() || i.pr_url.is_some() {
        lines.push(Line::from(format!(
            "PR: {} {}",
            i.pr_id.as_deref().unwrap_or(""),
            i.pr_url.as_deref().unwrap_or("")
        )));
    }
    if !i.metadata.is_empty() {
        let kvs: Vec<String> = i
            .metadata
            .iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect();
        lines.push(Line::from(format!("Metadata: {}", kvs.join(", "))));
    }

    if let Some(desc) = &i.description {
        if !desc.trim().is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Description:",
                Style::default().add_modifier(Modifier::BOLD),
            )));
            for l in desc.lines() {
                lines.push(Line::from(l.to_string()));
            }
        }
    }

    if !d.relations.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("Relations ({}):", d.relations.len()),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        for r in &d.relations {
            lines.push(Line::from(format!(
                "  {} --[{}]--> {}",
                r.from_issue_id, r.relation_type, r.to_issue_id
            )));
        }
    }

    if !d.commits.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("Commits ({}):", d.commits.len()),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        for c in &d.commits {
            let short: String = c.sha.chars().take(10).collect();
            lines.push(Line::from(format!(
                "  {} {}",
                short,
                c.message.as_deref().unwrap_or("")
            )));
        }
    }

    if !d.sessions.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("Sessions ({}):", d.sessions.len()),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        for s in &d.sessions {
            lines.push(Line::from(format!(
                "  [{}] {} @ {} ({})",
                s.created_at.format("%Y-%m-%d %H:%M"),
                s.session_id,
                s.machine_name,
                s.author
            )));
            if let Some(summary) = &s.summary {
                lines.push(Line::from(format!("    {}", summary)));
            }
        }
    }

    if !d.logs.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("Logs ({}):", d.logs.len()),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        for l in &d.logs {
            lines.push(Line::from(format!(
                "  [{}] {}: {}",
                l.created_at.format("%Y-%m-%d %H:%M"),
                l.author,
                l.message
            )));
        }
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use std::collections::BTreeMap;

    fn sample_issue(id: &str, title: &str, state: IssueState) -> Issue {
        let now = Utc::now();
        Issue {
            id: id.to_string(),
            project_id: "demo".to_string(),
            title: title.to_string(),
            description: None,
            issue_type: IssueType::Task,
            state,
            priority: 2,
            assignee: None,
            created_by: None,
            external_ref: None,
            source_repo: None,
            discovered_from_session: None,
            claim_expires_at: None,
            pr_id: None,
            pr_url: None,
            tags: vec![],
            metadata: BTreeMap::new(),
            created_at: now,
            updated_at: now,
            closed_at: None,
        }
    }

    #[test]
    fn state_filter_and_search_work() {
        let mut app = App::new("demo".into(), "bot".into());
        app.all_issues = vec![
            sample_issue("dm-1", "Build parser", IssueState::Open),
            sample_issue("dm-2", "Ship binary", IssueState::Done),
        ];
        app.apply_filters();
        assert_eq!(app.filtered_indices.len(), 2);

        app.state_filter = StateFilter::Active;
        app.apply_filters();
        assert_eq!(app.filtered_indices, vec![0]);

        app.state_filter = StateFilter::All;
        app.search = "binary".into();
        app.apply_filters();
        assert_eq!(app.filtered_indices, vec![1]);
    }
}
