-- Nothing to undo: the up file only sets repost_due, which the rollout job
-- clears ticket by ticket; clearing it here could drop a flag the
-- 20261104120000 rollout still owns.
SELECT 1;
