-- Shared blob registry (Workbench roadmap 0.3 step 5). A file under
-- Data/Runtime/Stardust/blobs/ is live exactly while its row exists; rows that
-- use a blob reference it by foreign key, so a referenced row cannot be removed.

CREATE TABLE workbench_blobs (
    hash TEXT PRIMARY KEY CHECK (hash ~ '^[0-9a-f]{64}$'),
    byte_len BIGINT NOT NULL CHECK (byte_len > 0),
    created_at TEXT NOT NULL
);

-- Documents and images keep their original in the blob store; a note's
-- original is its text, so its blob_hash is NULL.
ALTER TABLE workbench_resource_revisions
    ADD COLUMN blob_hash TEXT REFERENCES workbench_blobs(hash),
    ADD CONSTRAINT workbench_resource_revisions_blob_hash
        CHECK (blob_hash IS NULL OR blob_hash = content_hash);
CREATE INDEX idx_workbench_resource_revisions_blob
    ON workbench_resource_revisions(blob_hash) WHERE blob_hash IS NOT NULL;
