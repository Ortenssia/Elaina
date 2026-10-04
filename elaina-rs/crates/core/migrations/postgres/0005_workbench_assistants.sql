-- Stardust Workbench assistants (Workbench roadmap 0.3 step 2). They back the
-- chat workspace catalog; removing a workspace archives its row so topics keep
-- a valid owner.

CREATE TABLE workbench_assistants (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    position INTEGER NOT NULL CHECK (position >= 0),
    revision BIGINT NOT NULL CHECK (revision > 0),
    settings JSONB NOT NULL,
    display JSONB NOT NULL,
    output_directory TEXT,
    archived_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_workbench_assistants_active
    ON workbench_assistants(position, id) WHERE archived_at IS NULL;

-- Catalog-level revision and selection; exactly one row once imported.
CREATE TABLE workbench_assistant_catalog (
    singleton BOOLEAN PRIMARY KEY DEFAULT true CHECK (singleton),
    revision BIGINT NOT NULL CHECK (revision > 0),
    selected_id TEXT NOT NULL REFERENCES workbench_assistants(id)
);

ALTER TABLE workbench_topics
    ADD CONSTRAINT workbench_topics_assistant_fk
    FOREIGN KEY (assistant_id) REFERENCES workbench_assistants(id);
