-- Stardust Workbench MCP servers (Workbench roadmap 0.5 step 4): one row per
-- server. The transport names environment variables to copy at launch;
-- their values are never stored.
CREATE TABLE workbench_mcp_servers (
    id TEXT PRIMARY KEY CHECK (id ~ '^[a-z0-9][a-z0-9_-]{0,31}$'),
    revision BIGINT NOT NULL CHECK (revision >= 1),
    name TEXT NOT NULL,
    enabled BOOLEAN NOT NULL,
    timeout_seconds INTEGER NOT NULL CHECK (timeout_seconds BETWEEN 1 AND 600),
    transport JSONB NOT NULL CHECK (transport->>'kind' IN ('stdio', 'http')),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
