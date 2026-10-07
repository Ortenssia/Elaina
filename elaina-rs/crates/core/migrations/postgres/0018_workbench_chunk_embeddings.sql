-- Vectors of knowledge chunks (Workbench roadmap 0.7 step 2). A chunk
-- belongs to an immutable revision, so its vector for one embedder is
-- computed once; `embedder` names the model and its input scheme. Only
-- chunks of current knowledge-base members are indexed.
CREATE TABLE workbench_chunk_embeddings (
    resource_id TEXT NOT NULL,
    revision BIGINT NOT NULL,
    chunk_index INTEGER NOT NULL,
    embedder TEXT NOT NULL CHECK (embedder <> ''),
    embedding REAL[] NOT NULL CHECK (cardinality(embedding) BETWEEN 1 AND 4096),
    created_at TEXT NOT NULL,
    PRIMARY KEY (resource_id, revision, chunk_index, embedder),
    FOREIGN KEY (resource_id, revision, chunk_index)
        REFERENCES workbench_resource_chunks(resource_id, revision, chunk_index)
);
CREATE INDEX idx_workbench_chunk_embeddings_embedder
    ON workbench_chunk_embeddings(embedder);
