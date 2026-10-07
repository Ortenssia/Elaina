-- Stardust Workbench Coding Hub worker plugins (Workbench roadmap 0.6 step 3).
-- One row per plugin the user has set up. Preset rows hold state only (their
-- manifests ship with the app); custom rows also hold a name and a manifest.
CREATE TABLE workbench_hub_worker_plugins (
    id TEXT PRIMARY KEY CHECK (id ~ '^[a-z0-9][a-z0-9_-]{0,31}$'),
    revision BIGINT NOT NULL CHECK (revision >= 1),
    name TEXT,
    manifest JSONB,
    enabled BOOLEAN NOT NULL,
    login TEXT NOT NULL CHECK (login IN ('own', 'provider')),
    route JSONB,
    settings JSONB NOT NULL CHECK (jsonb_typeof(settings) = 'object'),
    installation JSONB,
    probe JSONB,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK ((name IS NULL) = (manifest IS NULL)),
    CHECK ((login = 'provider') = (route IS NOT NULL))
);
