SET LOCAL lock_timeout = '5s';

CREATE TABLE tasks.task_comments (
  id          UUID        PRIMARY KEY,
  company_id  UUID        NOT NULL,
  task_id     UUID        NOT NULL REFERENCES tasks.tasks (id),
  text        TEXT        NOT NULL,
  author_id   UUID        NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  edited_at   TIMESTAMPTZ NULL,
  version     BIGINT      NOT NULL DEFAULT 0,
  CONSTRAINT task_comments_text_check CHECK (char_length(text) BETWEEN 1 AND 2000)
);

CREATE INDEX task_comments_task_created_at_idx
  ON tasks.task_comments (task_id, created_at, id);

CREATE INDEX task_comments_company_id_idx ON tasks.task_comments (company_id);

CREATE TABLE tasks.task_events (
  id          UUID        PRIMARY KEY,
  company_id  UUID        NOT NULL,
  task_id     UUID        NOT NULL REFERENCES tasks.tasks (id),
  from_status TEXT        NULL,
  to_status   TEXT        NOT NULL,
  changed_by  UUID        NULL,
  changed_at  TIMESTAMPTZ NOT NULL,
  CONSTRAINT task_events_from_status_check
    CHECK (from_status IN ('to_do', 'in_progress', 'done', 'canceled')),
  CONSTRAINT task_events_to_status_check
    CHECK (to_status IN ('to_do', 'in_progress', 'done', 'canceled'))
);

CREATE INDEX task_events_task_changed_at_idx
  ON tasks.task_events (task_id, changed_at, id);

CREATE INDEX task_events_company_id_idx ON tasks.task_events (company_id);
