CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TABLE dialogue_history (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    timestamp TEXT NOT NULL DEFAULT elaina_utc_now(),
    session_id TEXT NOT NULL DEFAULT 'default',
    sender TEXT NOT NULL,
    zh_text TEXT NOT NULL,
    ja_text TEXT NOT NULL DEFAULT '',
    mood_state TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_dialogue_session_time ON dialogue_history(session_id, id DESC);
CREATE INDEX idx_dialogue_zh_trgm ON dialogue_history USING gin (zh_text gin_trgm_ops);
CREATE INDEX idx_dialogue_ja_trgm ON dialogue_history USING gin (ja_text gin_trgm_ops);

CREATE TABLE user_facts (
    fact_key TEXT PRIMARY KEY,
    fact_value TEXT NOT NULL,
    confidence DOUBLE PRECISION NOT NULL DEFAULT 1.0,
    updated_at TEXT NOT NULL DEFAULT elaina_utc_now()
);

CREATE TABLE character_state (
    key TEXT PRIMARY KEY,
    val_text TEXT NOT NULL DEFAULT '',
    val_num DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    updated_at TEXT NOT NULL DEFAULT elaina_utc_now()
);
INSERT INTO character_state (key, val_text, val_num)
VALUES ('intimacy', 'polite', 20.0), ('mood', 'Normal', 0.0)
ON CONFLICT (key) DO NOTHING;

CREATE TABLE episodic_milestones (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event_type TEXT NOT NULL,
    event_description TEXT NOT NULL,
    timestamp TEXT NOT NULL DEFAULT elaina_utc_now()
);

CREATE TABLE world_book (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    source TEXT NOT NULL DEFAULT 'manual',
    secondary_keys TEXT NOT NULL DEFAULT '',
    priority INTEGER NOT NULL DEFAULT 100,
    insertion_position TEXT NOT NULL DEFAULT 'in_context',
    scan_depth INTEGER NOT NULL DEFAULT 5,
    scope TEXT NOT NULL DEFAULT 'global',
    match_mode TEXT NOT NULL DEFAULT 'substring',
    case_sensitive BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TEXT NOT NULL DEFAULT elaina_utc_now(),
    CHECK (match_mode IN ('substring', 'word', 'regex', 'exact'))
);
CREATE INDEX idx_world_book_active_priority ON world_book(is_active, priority DESC);

CREATE TABLE lore_embeddings (
    text TEXT PRIMARY KEY,
    embedding REAL[] NOT NULL,
    created_at TEXT NOT NULL DEFAULT elaina_utc_now()
);
CREATE TABLE embedding_cache (
    namespace TEXT NOT NULL,
    text_hash TEXT NOT NULL,
    text TEXT NOT NULL,
    embedding REAL[] NOT NULL,
    dim INTEGER NOT NULL,
    created_at TEXT NOT NULL DEFAULT elaina_utc_now(),
    PRIMARY KEY (namespace, text_hash),
    CHECK (dim = cardinality(embedding))
);
CREATE INDEX idx_embedding_cache_created_at ON embedding_cache(created_at);

CREATE TABLE security_audit_log (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    timestamp TEXT NOT NULL DEFAULT elaina_utc_now(),
    command_id TEXT NOT NULL,
    correlation_id TEXT NOT NULL DEFAULT '',
    causation_id TEXT NOT NULL DEFAULT '',
    source TEXT NOT NULL,
    target TEXT NOT NULL,
    kind TEXT NOT NULL,
    protected BOOLEAN NOT NULL,
    allowed BOOLEAN NOT NULL,
    reason TEXT NOT NULL,
    allowed_sources TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX idx_security_audit_timestamp ON security_audit_log(timestamp DESC);
CREATE INDEX idx_security_audit_allowed ON security_audit_log(allowed);

CREATE TABLE security_grants (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    source TEXT NOT NULL,
    target TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT '',
    allowed BOOLEAN NOT NULL DEFAULT TRUE,
    reason TEXT NOT NULL DEFAULT '',
    scope_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    expires_at TEXT,
    granted_by TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT elaina_utc_now(),
    updated_at TEXT NOT NULL DEFAULT elaina_utc_now(),
    UNIQUE(source, target, kind)
);
CREATE INDEX idx_security_grants_source_target ON security_grants(source, target, allowed);
CREATE INDEX idx_security_grants_expiry ON security_grants(expires_at);

CREATE TABLE task_records (
    id TEXT PRIMARY KEY,
    status TEXT NOT NULL,
    priority INTEGER NOT NULL DEFAULT 50,
    payload_json JSONB NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_task_records_status_priority ON task_records(status, priority, updated_at);
CREATE TABLE action_plans (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    status TEXT NOT NULL,
    payload_json JSONB NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_action_plans_task_status ON action_plans(task_id, status, updated_at);

CREATE TABLE social_connector_policy (
    connector_id TEXT PRIMARY KEY,
    platform TEXT NOT NULL,
    policy_json JSONB NOT NULL,
    updated_at TEXT NOT NULL DEFAULT elaina_utc_now()
);
CREATE TABLE social_connector_status (
    connector_id TEXT PRIMARY KEY,
    platform TEXT NOT NULL,
    status_json JSONB NOT NULL,
    updated_at TEXT NOT NULL DEFAULT elaina_utc_now()
);
CREATE TABLE social_inbox (
    event_id TEXT PRIMARY KEY,
    connector_id TEXT NOT NULL,
    platform TEXT NOT NULL,
    conversation_id TEXT NOT NULL DEFAULT '',
    sender_id TEXT NOT NULL DEFAULT '',
    event_json JSONB NOT NULL,
    received_at TEXT NOT NULL
);
CREATE INDEX idx_social_inbox_connector ON social_inbox(connector_id, received_at);
CREATE TABLE social_drafts (
    draft_id TEXT PRIMARY KEY,
    connector_id TEXT NOT NULL,
    platform TEXT NOT NULL,
    conversation_id TEXT NOT NULL DEFAULT '',
    draft_json JSONB NOT NULL,
    created_at TEXT NOT NULL DEFAULT elaina_utc_now()
);
CREATE INDEX idx_social_drafts_connector ON social_drafts(connector_id, created_at);
CREATE TABLE social_audit (
    audit_id TEXT PRIMARY KEY,
    connector_id TEXT NOT NULL,
    platform TEXT NOT NULL,
    entry_json JSONB NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_social_audit_connector ON social_audit(connector_id, created_at);

CREATE TABLE agent_memory (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    profile_id TEXT NOT NULL,
    namespace TEXT NOT NULL DEFAULT 'default',
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT elaina_utc_now(),
    updated_at TEXT NOT NULL DEFAULT elaina_utc_now(),
    access_count BIGINT NOT NULL DEFAULT 0,
    UNIQUE(profile_id, namespace, key)
);
CREATE INDEX idx_agent_memory_profile ON agent_memory(profile_id);
CREATE INDEX idx_agent_memory_search ON agent_memory(profile_id, namespace);
CREATE INDEX idx_agent_memory_updated ON agent_memory(updated_at DESC);

CREATE TABLE activity_instances (
    id TEXT PRIMARY KEY,
    lifecycle_state TEXT NOT NULL,
    cartridge_id TEXT NOT NULL,
    ruleset_version TEXT NOT NULL,
    state_schema_version TEXT NOT NULL,
    state_payload_json JSONB NOT NULL,
    state_content_hash TEXT NOT NULL,
    main_branch_id TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE activity_branches (
    id TEXT PRIMARY KEY,
    instance_id TEXT NOT NULL REFERENCES activity_instances(id) ON DELETE CASCADE,
    parent_branch_id TEXT,
    fork_sequence BIGINT,
    is_god_modified BOOLEAN NOT NULL DEFAULT FALSE,
    event_count BIGINT NOT NULL DEFAULT 0,
    last_event_hash TEXT,
    last_state_hash TEXT,
    created_at_logical_time BIGINT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_activity_branches_instance ON activity_branches(instance_id);
CREATE TABLE activity_events (
    id TEXT PRIMARY KEY,
    instance_id TEXT NOT NULL REFERENCES activity_instances(id) ON DELETE CASCADE,
    branch_id TEXT NOT NULL REFERENCES activity_branches(id) ON DELETE CASCADE,
    sequence BIGINT NOT NULL,
    previous_event_hash TEXT,
    resulting_state_hash TEXT NOT NULL,
    canonical_payload_hash TEXT NOT NULL,
    action_id TEXT NOT NULL,
    actor TEXT NOT NULL,
    visibility TEXT NOT NULL,
    logical_time BIGINT NOT NULL,
    event_json JSONB NOT NULL,
    committed_at TEXT NOT NULL,
    UNIQUE(branch_id, sequence),
    UNIQUE(instance_id, action_id)
);
CREATE INDEX idx_activity_events_branch ON activity_events(branch_id, sequence);
CREATE INDEX idx_activity_events_instance_action ON activity_events(instance_id, action_id);
CREATE TABLE activity_checkpoints (
    id TEXT PRIMARY KEY,
    instance_id TEXT NOT NULL REFERENCES activity_instances(id) ON DELETE CASCADE,
    branch_id TEXT NOT NULL REFERENCES activity_branches(id) ON DELETE CASCADE,
    sequence BIGINT NOT NULL,
    state_hash TEXT NOT NULL,
    event_hash TEXT NOT NULL,
    logical_time BIGINT NOT NULL,
    state_snapshot_json JSONB NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_activity_checkpoints_branch ON activity_checkpoints(branch_id, sequence DESC);
CREATE TABLE activity_play_sessions (
    id TEXT PRIMARY KEY,
    instance_id TEXT NOT NULL REFERENCES activity_instances(id) ON DELETE CASCADE,
    participant_id TEXT NOT NULL,
    started_at TEXT NOT NULL,
    ended_at TEXT
);
CREATE INDEX idx_activity_sessions_instance ON activity_play_sessions(instance_id);
CREATE TABLE activity_effect_records (
    id TEXT PRIMARY KEY,
    instance_id TEXT NOT NULL REFERENCES activity_instances(id) ON DELETE CASCADE,
    event_id TEXT NOT NULL,
    capability TEXT NOT NULL,
    payload_json JSONB NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    result_json JSONB,
    error_text TEXT,
    correlation_id TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_activity_effects_pending ON activity_effect_records(instance_id, status);
CREATE TABLE activity_audit (
    id TEXT PRIMARY KEY,
    instance_id TEXT NOT NULL REFERENCES activity_instances(id) ON DELETE CASCADE,
    branch_id TEXT NOT NULL,
    event_id TEXT,
    kind TEXT NOT NULL,
    description TEXT NOT NULL,
    audit_json JSONB NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_activity_audit_instance ON activity_audit(instance_id, created_at);
CREATE TABLE activity_package_identities (
    id TEXT PRIMARY KEY,
    package_type TEXT NOT NULL,
    version TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    metadata_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TEXT NOT NULL
);
CREATE TABLE activity_participant_bindings (
    instance_id TEXT NOT NULL REFERENCES activity_instances(id) ON DELETE CASCADE,
    participant_id TEXT NOT NULL,
    controller_kind TEXT NOT NULL,
    controller_label TEXT,
    team_id TEXT,
    binding_snapshot_json JSONB NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (instance_id, participant_id)
);
