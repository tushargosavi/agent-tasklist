CREATE VIRTUAL TABLE IF NOT EXISTS issue_search_fts USING fts5(
    issue_id UNINDEXED,
    source UNINDEXED,
    content,
    tokenize = 'unicode61'
);

-- Backfill existing issues, logs, and session summaries
INSERT INTO issue_search_fts (issue_id, source, content)
SELECT id, 'issue', title || ' ' || COALESCE(description, '')
FROM issues;

INSERT INTO issue_search_fts (issue_id, source, content)
SELECT issue_id, 'log:' || id, message
FROM issue_logs;

INSERT INTO issue_search_fts (issue_id, source, content)
SELECT issue_id, 'session:' || id, summary
FROM issue_sessions
WHERE summary IS NOT NULL AND summary != '';

-- Triggers for issues
CREATE TRIGGER IF NOT EXISTS trg_issues_fts_insert
AFTER INSERT ON issues
BEGIN
    INSERT INTO issue_search_fts (issue_id, source, content)
    VALUES (NEW.id, 'issue', NEW.title || ' ' || COALESCE(NEW.description, ''));
END;

CREATE TRIGGER IF NOT EXISTS trg_issues_fts_update
AFTER UPDATE OF title, description ON issues
BEGIN
    DELETE FROM issue_search_fts WHERE issue_id = OLD.id AND source = 'issue';
    INSERT INTO issue_search_fts (issue_id, source, content)
    VALUES (NEW.id, 'issue', NEW.title || ' ' || COALESCE(NEW.description, ''));
END;

CREATE TRIGGER IF NOT EXISTS trg_issues_fts_delete
AFTER DELETE ON issues
BEGIN
    DELETE FROM issue_search_fts WHERE issue_id = OLD.id;
END;

-- Triggers for issue_logs
CREATE TRIGGER IF NOT EXISTS trg_issue_logs_fts_insert
AFTER INSERT ON issue_logs
BEGIN
    INSERT INTO issue_search_fts (issue_id, source, content)
    VALUES (NEW.issue_id, 'log:' || NEW.id, NEW.message);
END;

CREATE TRIGGER IF NOT EXISTS trg_issue_logs_fts_delete
AFTER DELETE ON issue_logs
BEGIN
    DELETE FROM issue_search_fts WHERE issue_id = OLD.issue_id AND source = 'log:' || OLD.id;
END;

-- Triggers for issue_sessions
CREATE TRIGGER IF NOT EXISTS trg_issue_sessions_fts_insert
AFTER INSERT ON issue_sessions
WHEN NEW.summary IS NOT NULL AND NEW.summary != ''
BEGIN
    INSERT INTO issue_search_fts (issue_id, source, content)
    VALUES (NEW.issue_id, 'session:' || NEW.id, NEW.summary);
END;

CREATE TRIGGER IF NOT EXISTS trg_issue_sessions_fts_delete
AFTER DELETE ON issue_sessions
BEGIN
    DELETE FROM issue_search_fts WHERE issue_id = OLD.issue_id AND source = 'session:' || OLD.id;
END;
