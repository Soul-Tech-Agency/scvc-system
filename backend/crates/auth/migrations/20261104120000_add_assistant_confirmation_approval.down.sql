SET LOCAL lock_timeout = '5s';

ALTER TABLE auth.assistant_confirmations
  DROP COLUMN decided_at,
  DROP COLUMN approval,
  DROP COLUMN summary;
