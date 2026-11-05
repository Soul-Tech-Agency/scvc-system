-- ADR 0015 Erratum 4 (E4-3), the user's decision 3a: the amount of the employee-payment
-- change records written before it was marked becomes personal, readable with
-- employee_payment:read, and is anonymized where the employee's partner was already purged.
-- Idempotent: running it again changes nothing.
SET LOCAL lock_timeout = '5s';

-- The purges' lock (PURGES_LOCK in src/infra/database/mod.rs): waits for a running
-- anonymization and holds back new registrations until this transaction commits.
SELECT pg_advisory_xact_lock(7022629598040911989);

DO $$
DECLARE
  other_permission BIGINT;
  unexpected_shape BIGINT;
BEGIN
  SELECT count(*) INTO other_permission
  FROM audit.change_records
  WHERE entity = 'employee_payment'
    AND read_permission IS NOT NULL
    AND read_permission <> 'employee_payment:read';

  SELECT count(*) INTO unexpected_shape
  FROM audit.change_records
  WHERE entity = 'employee_payment'
    AND action IN ('finance.employee_payment.register', 'finance.employee_payment.cancel')
    AND ((before IS NOT NULL AND NOT before ? 'amount')
         OR (after IS NOT NULL AND NOT after ? 'amount')
         OR NOT (personal_fields <@ ARRAY['/notes', '/amount']));

  IF other_permission > 0 OR unexpected_shape > 0 THEN
    RAISE EXCEPTION 'employee_payment change records check failed: % with another read_permission, % with an unexpected shape',
      other_permission, unexpected_shape;
  END IF;
END $$;

UPDATE audit.change_records
   SET personal_fields = CASE WHEN '/amount' = ANY (personal_fields) THEN personal_fields
                              ELSE array_append(personal_fields, '/amount') END,
       read_permission = 'employee_payment:read'
 WHERE entity = 'employee_payment'
   AND action IN ('finance.employee_payment.register', 'finance.employee_payment.cancel')
   AND (NOT ('/amount' = ANY (personal_fields)) OR read_permission IS NULL);

-- Only the records whose subject was purged: their subject_ids hold the purged subject's
-- replacement id. anonymized_at alone is not enough, since a purged actor sets it too.
-- As in the audit's own anonymization, null stays null and any other value becomes
-- "[anonymized]".
UPDATE audit.change_records
   SET before = CASE WHEN COALESCE(jsonb_typeof(before -> 'amount'), 'null') <> 'null'
                     THEN jsonb_set(before, '{amount}', '"[anonymized]"') ELSE before END,
       after  = CASE WHEN COALESCE(jsonb_typeof(after -> 'amount'), 'null') <> 'null'
                     THEN jsonb_set(after, '{amount}', '"[anonymized]"') ELSE after END
 WHERE entity = 'employee_payment'
   AND action IN ('finance.employee_payment.register', 'finance.employee_payment.cancel')
   AND anonymized_at IS NOT NULL
   AND subject_ids && ARRAY(SELECT replacement_id FROM audit.purged_subjects
                            WHERE replacement_id IS NOT NULL)
   AND ((COALESCE(jsonb_typeof(before -> 'amount'), 'null') <> 'null'
         AND before -> 'amount' <> '"[anonymized]"'::jsonb)
        OR (COALESCE(jsonb_typeof(after -> 'amount'), 'null') <> 'null'
            AND after -> 'amount' <> '"[anonymized]"'::jsonb));

DO $$
DECLARE
  unmarked BIGINT;
  clear_after_purge BIGINT;
BEGIN
  SELECT count(*) INTO unmarked
  FROM audit.change_records
  WHERE entity = 'employee_payment'
    AND action IN ('finance.employee_payment.register', 'finance.employee_payment.cancel')
    AND (NOT ('/amount' = ANY (personal_fields))
         OR read_permission IS DISTINCT FROM 'employee_payment:read');

  SELECT count(*) INTO clear_after_purge
  FROM audit.change_records
  WHERE entity = 'employee_payment'
    AND action IN ('finance.employee_payment.register', 'finance.employee_payment.cancel')
    AND subject_ids && ARRAY(SELECT replacement_id FROM audit.purged_subjects
                             WHERE replacement_id IS NOT NULL)
    AND ((COALESCE(jsonb_typeof(before -> 'amount'), 'null') <> 'null'
          AND before -> 'amount' <> '"[anonymized]"'::jsonb)
         OR (COALESCE(jsonb_typeof(after -> 'amount'), 'null') <> 'null'
             AND after -> 'amount' <> '"[anonymized]"'::jsonb));

  IF unmarked > 0 OR clear_after_purge > 0 THEN
    RAISE EXCEPTION 'employee_payment change records left behind: % unmarked, % with a clear amount after a purge',
      unmarked, clear_after_purge;
  END IF;
END $$;
