SET LOCAL lock_timeout = '5s';

CREATE TABLE tasks.task_files (
  id             UUID        PRIMARY KEY,
  company_id     UUID        NOT NULL,
  task_id        UUID        NOT NULL REFERENCES tasks.tasks (id),
  kind           TEXT        NOT NULL,
  content_type   TEXT        NOT NULL,
  size_bytes     BIGINT      NOT NULL CONSTRAINT task_files_size_bytes_check CHECK (size_bytes > 0),
  sha256         TEXT        NOT NULL CONSTRAINT task_files_sha256_check CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  original_name  TEXT        NULL,
  uploaded_by    UUID        NOT NULL,
  uploaded_at    TIMESTAMPTZ NOT NULL,
  removed_by     UUID        NULL,
  removed_at     TIMESTAMPTZ NULL,
  CONSTRAINT task_files_kind_content_type_check CHECK (
    (kind = 'photo' AND content_type IN ('image/jpeg', 'image/png', 'image/webp'))
    OR (kind = 'pdf' AND content_type = 'application/pdf')
    OR (kind = 'word' AND content_type = 'application/vnd.openxmlformats-officedocument.wordprocessingml.document')
    OR (kind = 'excel' AND content_type = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet')
  ),
  CONSTRAINT task_files_removal_check CHECK ((removed_by IS NULL) = (removed_at IS NULL)),
  CONSTRAINT task_files_removed_name_check CHECK (removed_at IS NULL OR original_name IS NULL)
);

CREATE INDEX task_files_task_uploaded_at_idx ON tasks.task_files (task_id, uploaded_at, id);
CREATE INDEX task_files_task_removed_at_idx ON tasks.task_files (task_id, removed_at, id)
  WHERE removed_at IS NOT NULL;
CREATE INDEX task_files_company_id_idx ON tasks.task_files (company_id);
