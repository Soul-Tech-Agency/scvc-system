SET LOCAL lock_timeout = '5s';

CREATE TABLE tasks.task_steps (
  id          UUID        PRIMARY KEY,
  company_id  UUID        NOT NULL,
  task_id     UUID        NOT NULL REFERENCES tasks.tasks (id),
  text        TEXT        NOT NULL,
  position    INTEGER     NOT NULL,
  done_by     UUID        NULL,
  done_at     TIMESTAMPTZ NULL,
  created_by  UUID        NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  version     BIGINT      NOT NULL DEFAULT 0,
  CONSTRAINT task_steps_text_check CHECK (char_length(text) BETWEEN 1 AND 200),
  CONSTRAINT task_steps_position_check CHECK (position > 0),
  CONSTRAINT task_steps_done_check CHECK ((done_by IS NULL) = (done_at IS NULL))
);

CREATE INDEX task_steps_task_position_idx ON tasks.task_steps (task_id, position);

CREATE INDEX task_steps_company_id_idx ON tasks.task_steps (company_id);
