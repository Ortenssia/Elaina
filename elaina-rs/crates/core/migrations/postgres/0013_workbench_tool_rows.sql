-- Stardust Workbench tool rows (Workbench roadmap 0.5 step 1): the tool calls
-- an answer made are its children in call order. A tool row's content is its
-- result and its error column its failure.
ALTER TABLE workbench_messages ADD COLUMN tool JSONB;
ALTER TABLE workbench_messages DROP CONSTRAINT workbench_messages_role_check;
ALTER TABLE workbench_messages ADD CONSTRAINT workbench_messages_role_check
    CHECK (role IN ('user', 'assistant', 'tool'));
ALTER TABLE workbench_messages DROP CONSTRAINT workbench_messages_status_check;
ALTER TABLE workbench_messages ADD CONSTRAINT workbench_messages_status_check
    CHECK (status IN ('queued', 'running', 'completed', 'failed', 'cancelled',
                      'interrupted', 'pending_approval', 'denied'));
ALTER TABLE workbench_messages DROP CONSTRAINT workbench_messages_shape;
ALTER TABLE workbench_messages ADD CONSTRAINT workbench_messages_shape CHECK (
    (role = 'user' AND route IS NULL AND status IS NULL AND context IS NOT NULL
        AND tool IS NULL)
    OR (role = 'assistant' AND route IS NOT NULL AND status IS NOT NULL
        AND parent_id IS NOT NULL AND context IS NULL AND languages IS NULL
        AND tool IS NULL
        AND status IN ('queued', 'running', 'completed', 'failed', 'cancelled', 'interrupted'))
    OR (role = 'tool' AND route IS NULL AND status IS NOT NULL AND parent_id IS NOT NULL
        AND context IS NULL AND languages IS NULL AND selected_child_id IS NULL
        AND tool IS NOT NULL
        AND status IN ('running', 'pending_approval', 'completed', 'failed', 'denied',
                       'cancelled', 'interrupted'))
);
CREATE UNIQUE INDEX idx_workbench_messages_tool_order
    ON workbench_messages(parent_id, position) WHERE role = 'tool';
