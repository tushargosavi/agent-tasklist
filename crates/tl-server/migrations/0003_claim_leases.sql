ALTER TABLE issues ADD COLUMN claim_expires_at TEXT;

CREATE INDEX IF NOT EXISTS idx_issues_claim_expires ON issues(claim_expires_at);
