-- Stardust Workbench chat and translation topics (Workbench roadmap 0.3 step 1).
-- One row per user input or model response. assistant_id holds today's chat
-- workspace id; its foreign key arrives with workbench_assistants.

CREATE TABLE workbench_topics (
    id TEXT PRIMARY KEY,
    assistant_id TEXT NOT NULL,
    purpose TEXT NOT NULL CHECK (purpose IN ('chat', 'translation')),
    title TEXT NOT NULL,
    settings JSONB NOT NULL,
    revision BIGINT NOT NULL CHECK (revision > 0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_workbench_topics_recent ON workbench_topics(updated_at DESC, id);
CREATE INDEX idx_workbench_topics_assistant ON workbench_topics(assistant_id);

CREATE TABLE workbench_messages (
    id TEXT PRIMARY KEY,
    topic_id TEXT NOT NULL REFERENCES workbench_topics(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    -- A response's parent is its user row; a user row's parent is the
    -- response it continues.
    parent_id TEXT REFERENCES workbench_messages(id),
    -- Exchange order for user rows, response order within an exchange otherwise.
    position INTEGER NOT NULL CHECK (position >= 0),
    content TEXT NOT NULL,
    route JSONB,
    status TEXT CHECK (status IN ('queued', 'running', 'completed', 'failed', 'cancelled', 'interrupted')),
    error TEXT,
    seq BIGINT NOT NULL DEFAULT 0 CHECK (seq >= 0),
    context JSONB,
    languages JSONB,
    selected_child_id TEXT REFERENCES workbench_messages(id),
    created_at TEXT NOT NULL,
    CHECK (
        (role = 'user' AND route IS NULL AND status IS NULL AND context IS NOT NULL)
        OR (role = 'assistant' AND route IS NOT NULL AND status IS NOT NULL
            AND parent_id IS NOT NULL AND context IS NULL AND languages IS NULL
            AND selected_child_id IS NULL)
    )
);
CREATE UNIQUE INDEX idx_workbench_messages_exchange_order
    ON workbench_messages(topic_id, position) WHERE role = 'user';
CREATE UNIQUE INDEX idx_workbench_messages_response_order
    ON workbench_messages(parent_id, position) WHERE role = 'assistant';
CREATE INDEX idx_workbench_messages_parent ON workbench_messages(parent_id);
CREATE INDEX idx_workbench_messages_selected ON workbench_messages(selected_child_id);
CREATE INDEX idx_workbench_messages_active
    ON workbench_messages(topic_id) WHERE status IN ('queued', 'running');
