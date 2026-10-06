-- Stardust Workbench message tree (Workbench roadmap 0.4 step 4). The active
-- path starts at the topic's selected root exchange and follows each
-- exchange's selected response and each response's selected continuation.
ALTER TABLE workbench_topics
    ADD COLUMN selected_root_id TEXT REFERENCES workbench_messages(id);

-- A response may now record its selected continuation, as an exchange records
-- its selected response.
ALTER TABLE workbench_messages DROP CONSTRAINT workbench_messages_check;
ALTER TABLE workbench_messages ADD CONSTRAINT workbench_messages_shape CHECK (
    (role = 'user' AND route IS NULL AND status IS NULL AND context IS NOT NULL)
    OR (role = 'assistant' AND route IS NOT NULL AND status IS NOT NULL
        AND parent_id IS NOT NULL AND context IS NULL AND languages IS NULL)
);

-- Existing topics continue where they were: the newest root exchange and the
-- newest continuation of each response.
UPDATE workbench_messages r
   SET selected_child_id = (
       SELECT c.id FROM workbench_messages c
        WHERE c.parent_id = r.id AND c.role = 'user'
        ORDER BY c.position DESC, c.id DESC LIMIT 1)
 WHERE r.role = 'assistant'
   AND EXISTS (SELECT 1 FROM workbench_messages c WHERE c.parent_id = r.id);
UPDATE workbench_topics t
   SET selected_root_id = (
       SELECT m.id FROM workbench_messages m
        WHERE m.topic_id = t.id AND m.role = 'user' AND m.parent_id IS NULL
        ORDER BY m.position DESC, m.id DESC LIMIT 1);
