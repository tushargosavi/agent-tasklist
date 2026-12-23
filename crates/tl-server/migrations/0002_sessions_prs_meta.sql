ALTER TABLE issues ADD COLUMN pr_id TEXT;
ALTER TABLE issues ADD COLUMN pr_url TEXT;

CREATE INDEX IF NOT EXISTS idx_issues_pr_id ON issues(project_id, pr_id);

CREATE TABLE IF NOT EXISTS issue_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    session_id TEXT NOT NULL,
    machine_name TEXT NOT NULL,
    author TEXT NOT NULL,
    summary TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_issue_sessions_issue ON issue_sessions(issue_id, created_at);
CREATE INDEX IF NOT EXISTS idx_issue_sessions_session_id ON issue_sessions(session_id);
CREATE INDEX IF NOT EXISTS idx_issue_sessions_machine ON issue_sessions(machine_name);

CREATE TABLE IF NOT EXISTS issue_metadata (
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (issue_id, key)
);

CREATE INDEX IF NOT EXISTS idx_issue_metadata_kv ON issue_metadata(key, value);
