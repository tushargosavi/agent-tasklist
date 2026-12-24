ALTER TABLE issues ADD COLUMN created_by TEXT;
ALTER TABLE issues ADD COLUMN external_ref TEXT;
ALTER TABLE issues ADD COLUMN source_repo TEXT;
ALTER TABLE issues ADD COLUMN discovered_from_session TEXT;

CREATE INDEX IF NOT EXISTS idx_issues_created_by ON issues(project_id, created_by);
CREATE INDEX IF NOT EXISTS idx_issues_source_repo ON issues(project_id, source_repo);
CREATE INDEX IF NOT EXISTS idx_issues_discovered_session ON issues(discovered_from_session);
