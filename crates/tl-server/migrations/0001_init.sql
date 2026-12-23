PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    prefix TEXT NOT NULL,
    description TEXT,
    next_issue_seq INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS issues (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    description TEXT,
    issue_type TEXT NOT NULL,
    state TEXT NOT NULL,
    priority INTEGER NOT NULL,
    assignee TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    closed_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_issues_project_state ON issues(project_id, state);
CREATE INDEX IF NOT EXISTS idx_issues_project_priority ON issues(project_id, priority, created_at);
CREATE INDEX IF NOT EXISTS idx_issues_assignee ON issues(project_id, assignee);

CREATE TABLE IF NOT EXISTS issue_tags (
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    PRIMARY KEY (issue_id, tag)
);

CREATE INDEX IF NOT EXISTS idx_issue_tags_tag ON issue_tags(tag);

CREATE TABLE IF NOT EXISTS issue_relations (
    from_issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    to_issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    relation_type TEXT NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (from_issue_id, to_issue_id, relation_type)
);

CREATE INDEX IF NOT EXISTS idx_issue_relations_to ON issue_relations(to_issue_id, relation_type);

CREATE TABLE IF NOT EXISTS issue_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    author TEXT NOT NULL,
    message TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_issue_logs_issue ON issue_logs(issue_id, created_at);

CREATE TABLE IF NOT EXISTS issue_commits (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    branch TEXT,
    sha TEXT NOT NULL,
    message TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_issue_commits_issue ON issue_commits(issue_id, created_at);
