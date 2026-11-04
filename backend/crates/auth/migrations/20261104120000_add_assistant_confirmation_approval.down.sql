SET LOCAL lock_timeout = '5s';

UPDATE auth.assistant_confirmations SET expires_at = now()
  WHERE approval IS NOT NULL AND approval <> 'approved';

ALTER TABLE auth.assistant_confirmations
  DROP COLUMN decided_at,
  DROP COLUMN approval,
  DROP COLUMN summary;
