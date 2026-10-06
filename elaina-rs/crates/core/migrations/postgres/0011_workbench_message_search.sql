-- Stardust Workbench message search (Workbench roadmap 0.4 step 7): substring
-- search over every input and answer. pg_trgm comes from migration 0001.
CREATE INDEX idx_workbench_messages_search
    ON workbench_messages USING gin (content gin_trgm_ops);
