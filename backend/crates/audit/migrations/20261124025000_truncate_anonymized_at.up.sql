SET LOCAL lock_timeout = '5s';

UPDATE audit.request_records
SET anonymized_at = date_trunc('month', anonymized_at, 'UTC')
WHERE anonymized_at IS NOT NULL AND anonymized_at <> date_trunc('month', anonymized_at, 'UTC');

UPDATE audit.change_records
SET anonymized_at = date_trunc('month', anonymized_at, 'UTC')
WHERE anonymized_at IS NOT NULL AND anonymized_at <> date_trunc('month', anonymized_at, 'UTC');
