-- Dev only: production rolls forward. Removes the mark from every register and cancel
-- record, the ones written with it included; the anonymized amounts stay anonymized.
SET LOCAL lock_timeout = '5s';

SELECT pg_advisory_xact_lock(7022629598040911989);

UPDATE audit.change_records
   SET personal_fields = array_remove(personal_fields, '/amount'),
       read_permission = NULL
 WHERE entity = 'employee_payment'
   AND action IN ('finance.employee_payment.register', 'finance.employee_payment.cancel')
   AND ('/amount' = ANY (personal_fields) OR read_permission IS NOT NULL);
