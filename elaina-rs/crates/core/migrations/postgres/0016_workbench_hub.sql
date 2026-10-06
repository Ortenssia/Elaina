-- Stardust Workbench Coding Hub (Workbench roadmap 0.6 step 1). A task is a
-- goal for one repository; runs are worker attempts on it, at most one active
-- at a time; each run keeps a bounded transcript and the inbox items its
-- worker opened. A task's status is derived from its latest run.

CREATE TABLE workbench_hub_tasks (
    id TEXT PRIMARY KEY,
    revision BIGINT NOT NULL CHECK (revision >= 1),
    title TEXT NOT NULL,
    goal TEXT NOT NULL,
    repository TEXT NOT NULL,
    base_ref TEXT NOT NULL,
    acceptance JSONB NOT NULL CHECK (jsonb_typeof(acceptance) = 'array'),
    closed TEXT CHECK (closed IN ('done', 'discarded')),
    merged JSONB,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK (merged IS NULL OR closed = 'done')
);
CREATE INDEX idx_workbench_hub_tasks_recent ON workbench_hub_tasks(updated_at DESC, id);

CREATE TABLE workbench_hub_runs (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES workbench_hub_tasks(id) ON DELETE CASCADE,
    attempt INTEGER NOT NULL CHECK (attempt >= 1),
    plugin_id TEXT NOT NULL,
    resume_of TEXT REFERENCES workbench_hub_runs(id) ON DELETE CASCADE,
    status TEXT NOT NULL CHECK (status IN ('queued', 'starting', 'running', 'waiting',
                                           'settled', 'failed', 'cancelled', 'interrupted')),
    revision BIGINT NOT NULL CHECK (revision >= 1),
    seq BIGINT NOT NULL CHECK (seq >= 0),
    worktree JSONB,
    native_session_id TEXT,
    process_generation TEXT,
    current_turn_id TEXT,
    result JSONB,
    error TEXT,
    log_bytes BIGINT NOT NULL CHECK (log_bytes >= 0),
    truncated BOOLEAN NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    ended_at TEXT,
    UNIQUE (task_id, attempt),
    -- Only failed and interrupted runs carry an error, and they always do.
    CHECK ((status IN ('failed', 'interrupted')) = (coalesce(error, '') <> '')),
    CHECK ((status IN ('failed', 'cancelled', 'interrupted')) = (ended_at IS NOT NULL))
);
CREATE UNIQUE INDEX idx_workbench_hub_runs_active ON workbench_hub_runs(task_id)
    WHERE status IN ('queued', 'starting', 'running', 'waiting');

CREATE TABLE workbench_hub_run_events (
    run_id TEXT NOT NULL REFERENCES workbench_hub_runs(id) ON DELETE CASCADE,
    seq BIGINT NOT NULL CHECK (seq >= 1),
    turn_id TEXT,
    event JSONB NOT NULL CHECK (event ? 'kind'),
    created_at TEXT NOT NULL,
    PRIMARY KEY (run_id, seq)
);

CREATE TABLE workbench_hub_inbox (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES workbench_hub_runs(id) ON DELETE CASCADE,
    turn_id TEXT NOT NULL,
    process_generation TEXT NOT NULL,
    request_id JSONB NOT NULL CHECK (jsonb_typeof(request_id) IN ('string', 'number')),
    kind TEXT NOT NULL CHECK (kind IN ('permission', 'question')),
    request JSONB NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'answered', 'expired', 'delivery_failed')),
    revision BIGINT NOT NULL CHECK (revision >= 1),
    answer JSONB,
    created_at TEXT NOT NULL,
    settled_at TEXT,
    UNIQUE (run_id, process_generation, request_id),
    CHECK ((status IN ('answered', 'delivery_failed')) = (answer IS NOT NULL)),
    CHECK ((status = 'pending') = (settled_at IS NULL))
);
CREATE INDEX idx_workbench_hub_inbox_run ON workbench_hub_inbox(run_id, created_at);
CREATE INDEX idx_workbench_hub_inbox_pending ON workbench_hub_inbox(created_at, id)
    WHERE status = 'pending';
