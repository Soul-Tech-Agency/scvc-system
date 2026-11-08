SET LOCAL lock_timeout = '5s';

ALTER TABLE auth.assistant_confirmations
  ADD COLUMN summary JSONB NULL,
  ADD COLUMN approval TEXT NULL CHECK (approval IN ('required', 'approved', 'refused')),
  ADD COLUMN decided_at TIMESTAMPTZ NULL;
