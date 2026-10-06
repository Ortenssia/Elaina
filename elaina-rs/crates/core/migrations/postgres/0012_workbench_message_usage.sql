-- Stardust Workbench token usage (Workbench roadmap 0.4 step 8): the tokens a
-- provider reported for an answer, absent when it reported none.
ALTER TABLE workbench_messages ADD COLUMN usage JSONB;
