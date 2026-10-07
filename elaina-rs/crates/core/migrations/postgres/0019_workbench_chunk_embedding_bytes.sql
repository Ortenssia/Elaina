-- Knowledge chunk vectors as little-endian f32 bytes (Workbench roadmap 0.7
-- step 4). Decoding REAL[] took about two seconds for 8,500 vectors in the
-- debug build the app runs; bytes decode in milliseconds. The table is a
-- cache of derived vectors, so it is recreated empty and the indexer
-- refills it.
DROP TABLE workbench_chunk_embeddings;
CREATE TABLE workbench_chunk_embeddings (
    resource_id TEXT NOT NULL,
    revision BIGINT NOT NULL,
    chunk_index INTEGER NOT NULL,
    embedder TEXT NOT NULL CHECK (embedder <> ''),
    -- 1 to 4096 values of four bytes each.
    embedding BYTEA NOT NULL
        CHECK (octet_length(embedding) BETWEEN 4 AND 16384 AND octet_length(embedding) % 4 = 0),
    created_at TEXT NOT NULL,
    PRIMARY KEY (resource_id, revision, chunk_index, embedder),
    FOREIGN KEY (resource_id, revision, chunk_index)
        REFERENCES workbench_resource_chunks(resource_id, revision, chunk_index)
);
CREATE INDEX idx_workbench_chunk_embeddings_embedder
    ON workbench_chunk_embeddings(embedder);
