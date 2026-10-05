-- Stardust Workbench materials (Workbench roadmap 0.3 step 4): files, notes
-- and knowledge bases. Revisions are immutable; deletes are tombstones. Original
-- bytes live in the blob store; extracted text and its chunks live here.

CREATE TABLE workbench_resources (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('document', 'image', 'note')),
    display_name TEXT NOT NULL,
    current_revision BIGINT NOT NULL CHECK (current_revision > 0),
    deleted BOOLEAN NOT NULL DEFAULT false,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_workbench_resources_recent ON workbench_resources(updated_at DESC, id);

CREATE TABLE workbench_resource_revisions (
    resource_id TEXT NOT NULL REFERENCES workbench_resources(id),
    revision BIGINT NOT NULL CHECK (revision > 0),
    display_name TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    byte_len BIGINT NOT NULL CHECK (byte_len > 0),
    text_hash TEXT,
    text_chars BIGINT NOT NULL CHECK (text_chars >= 0),
    page_count INTEGER NOT NULL CHECK (page_count >= 0),
    image JSONB,
    -- Extracted content of documents and notes; NULL for images.
    extracted_text TEXT,
    pages JSONB,
    created_at TEXT NOT NULL,
    PRIMARY KEY (resource_id, revision),
    CHECK ((image IS NULL) = (extracted_text IS NOT NULL)),
    CHECK ((extracted_text IS NULL) = (pages IS NULL))
);

-- Keyword retrieval units of one revision. `search_text` is lowercased by the
-- application with the same mapping as its tokenizer (PostgreSQL lower()
-- differs for some characters); candidates are found through its trigram
-- index and ranked in the application.
CREATE TABLE workbench_resource_chunks (
    resource_id TEXT NOT NULL,
    revision BIGINT NOT NULL,
    chunk_index INTEGER NOT NULL CHECK (chunk_index >= 0),
    page INTEGER,
    line_start INTEGER NOT NULL,
    line_end INTEGER NOT NULL,
    text TEXT NOT NULL,
    search_text TEXT NOT NULL,
    PRIMARY KEY (resource_id, revision, chunk_index),
    FOREIGN KEY (resource_id, revision)
        REFERENCES workbench_resource_revisions(resource_id, revision)
);
CREATE INDEX idx_workbench_resource_chunks_search
    ON workbench_resource_chunks USING gin (search_text gin_trgm_ops);

CREATE TABLE workbench_knowledge_bases (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    revision BIGINT NOT NULL CHECK (revision > 0),
    deleted BOOLEAN NOT NULL DEFAULT false,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_workbench_knowledge_recent ON workbench_knowledge_bases(updated_at DESC, id);

CREATE TABLE workbench_knowledge_revisions (
    knowledge_id TEXT NOT NULL REFERENCES workbench_knowledge_bases(id),
    revision BIGINT NOT NULL CHECK (revision > 0),
    created_at TEXT NOT NULL,
    PRIMARY KEY (knowledge_id, revision)
);

-- Members pin an immutable resource revision.
CREATE TABLE workbench_knowledge_members (
    knowledge_id TEXT NOT NULL,
    knowledge_revision BIGINT NOT NULL,
    position INTEGER NOT NULL CHECK (position >= 0),
    resource_id TEXT NOT NULL,
    resource_revision BIGINT NOT NULL,
    PRIMARY KEY (knowledge_id, knowledge_revision, position),
    UNIQUE (knowledge_id, knowledge_revision, resource_id),
    FOREIGN KEY (knowledge_id, knowledge_revision)
        REFERENCES workbench_knowledge_revisions(knowledge_id, revision),
    FOREIGN KEY (resource_id, resource_revision)
        REFERENCES workbench_resource_revisions(resource_id, revision)
);
CREATE INDEX idx_workbench_knowledge_members_resource
    ON workbench_knowledge_members(resource_id);
