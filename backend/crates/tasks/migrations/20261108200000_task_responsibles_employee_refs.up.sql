SET LOCAL lock_timeout = '5s';

ALTER TABLE tasks.task_responsibles ADD COLUMN partner_id UUID NULL;

CREATE UNIQUE INDEX task_responsibles_task_user_key
  ON tasks.task_responsibles (task_id, user_id) WHERE user_id IS NOT NULL;

CREATE UNIQUE INDEX task_responsibles_task_partner_key
  ON tasks.task_responsibles (task_id, partner_id) WHERE partner_id IS NOT NULL;

CREATE INDEX task_responsibles_partner_id_idx
  ON tasks.task_responsibles (partner_id) WHERE partner_id IS NOT NULL;

ALTER TABLE tasks.task_responsibles DROP CONSTRAINT task_responsibles_pkey;

ALTER TABLE tasks.task_responsibles ALTER COLUMN user_id DROP NOT NULL;

ALTER TABLE tasks.task_responsibles
  ADD CONSTRAINT task_responsibles_one_person CHECK (num_nonnulls(user_id, partner_id) = 1);
