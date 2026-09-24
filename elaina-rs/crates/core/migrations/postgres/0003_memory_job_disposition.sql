ALTER TABLE memory_consolidation_jobs
    ADD COLUMN disposition TEXT NOT NULL DEFAULT '' CHECK (disposition IN ('', 'skipped')),
    ADD COLUMN resolution_reason TEXT NOT NULL DEFAULT '',
    ADD COLUMN resolved_by TEXT NOT NULL DEFAULT '',
    ADD COLUMN resolved_at TIMESTAMPTZ;
CREATE INDEX idx_memory_consolidation_active ON memory_consolidation_jobs(id)
    WHERE disposition = '';
