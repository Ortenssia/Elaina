-- Stardust Workbench per-turn tool choice (Workbench roadmap 0.5 step 5): the
-- tools an input's answers may call when the user narrowed them for that turn.
-- NULL offers every tool the topic admits.
ALTER TABLE workbench_messages ADD COLUMN tool_choice JSONB;
ALTER TABLE workbench_messages ADD CONSTRAINT workbench_messages_tool_choice CHECK (
    tool_choice IS NULL OR (role = 'user' AND jsonb_typeof(tool_choice) = 'array')
);
