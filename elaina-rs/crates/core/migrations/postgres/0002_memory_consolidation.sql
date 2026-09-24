CREATE TABLE memory_consolidation_jobs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_turn_id BIGINT NOT NULL REFERENCES dialogue_history(id) ON DELETE CASCADE,
    assistant_turn_id BIGINT NOT NULL REFERENCES dialogue_history(id) ON DELETE CASCADE,
    lease_token TEXT NOT NULL DEFAULT '',
    attempts INTEGER NOT NULL DEFAULT 0,
    failed BOOLEAN NOT NULL DEFAULT FALSE,
    available_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    last_error TEXT NOT NULL DEFAULT '',
    UNIQUE (user_turn_id, assistant_turn_id)
);
CREATE INDEX idx_memory_consolidation_pending ON memory_consolidation_jobs(id)
    WHERE NOT failed;
