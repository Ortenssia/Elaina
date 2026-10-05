-- Stardust Workbench drawing (Workbench roadmap 0.3 step 5). Drawing presets
-- back the drawing workspace catalog with the assistant semantics (removal
-- archives a row); each job is one row and references its image through the
-- shared blob registry.

CREATE TABLE workbench_drawing_presets (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    position INTEGER NOT NULL CHECK (position >= 0),
    revision BIGINT NOT NULL CHECK (revision > 0),
    default_model JSONB,
    options JSONB NOT NULL,
    output_directory TEXT,
    archived_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_workbench_drawing_presets_active
    ON workbench_drawing_presets(position, id) WHERE archived_at IS NULL;

-- Catalog-level revision and selection; exactly one row once imported.
CREATE TABLE workbench_drawing_preset_catalog (
    singleton BOOLEAN PRIMARY KEY DEFAULT true CHECK (singleton),
    revision BIGINT NOT NULL CHECK (revision > 0),
    selected_id TEXT NOT NULL REFERENCES workbench_drawing_presets(id)
);

CREATE TABLE workbench_drawing_jobs (
    id TEXT PRIMARY KEY,
    preset_id TEXT NOT NULL REFERENCES workbench_drawing_presets(id),
    prompt TEXT NOT NULL,
    route JSONB NOT NULL,
    options JSONB NOT NULL,
    status TEXT NOT NULL CHECK (status IN
        ('queued', 'running', 'completed', 'failed', 'cancelled', 'interrupted')),
    seq BIGINT NOT NULL CHECK (seq >= 0),
    revision BIGINT NOT NULL CHECK (revision = seq + 1),
    error TEXT,
    artifact JSONB,
    artifact_hash TEXT REFERENCES workbench_blobs(hash),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK ((status = 'completed') = (artifact_hash IS NOT NULL)),
    CHECK ((artifact IS NULL) = (artifact_hash IS NULL)),
    CHECK (artifact IS NULL OR artifact->>'contentHash' = artifact_hash),
    -- Only failed and interrupted jobs carry an error, and they always do.
    CHECK ((status IN ('failed', 'interrupted')) = (coalesce(error, '') <> ''))
);
CREATE INDEX idx_workbench_drawing_jobs_recent ON workbench_drawing_jobs(updated_at DESC, id);
CREATE INDEX idx_workbench_drawing_jobs_artifact
    ON workbench_drawing_jobs(artifact_hash) WHERE artifact_hash IS NOT NULL;
