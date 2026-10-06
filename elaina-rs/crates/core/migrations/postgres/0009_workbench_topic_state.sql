-- Stardust Workbench topic state (Workbench roadmap 0.4 step 3): pinning, the
-- last time a topic was opened and its unsent composer draft. None of them
-- changes the topic revision.
ALTER TABLE workbench_topics
    ADD COLUMN pinned_position INTEGER CHECK (pinned_position >= 0),
    ADD COLUMN opened_at TEXT,
    ADD COLUMN draft TEXT NOT NULL DEFAULT '' CHECK (char_length(draft) <= 65536);
CREATE INDEX idx_workbench_topics_pinned
    ON workbench_topics(assistant_id, purpose, pinned_position)
    WHERE pinned_position IS NOT NULL;

-- The built-in default assistant still carries its workspace-era name. Rename
-- it as an ordinary edit, and only while the user has not changed it.
WITH renamed AS (
    UPDATE workbench_assistants
       SET name = '默认助手',
           revision = revision + 1,
           updated_at = to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"+00:00"')
     WHERE id = 'default' AND name = '默认聊天工作区'
 RETURNING id
)
UPDATE workbench_assistant_catalog
   SET revision = revision + 1
 WHERE EXISTS (SELECT 1 FROM renamed);
