SET LOCAL lock_timeout = '5s';

UPDATE finance.purchases SET competence = NULL, competence_source = NULL
WHERE competence_source = 'purchased_on'
  AND competence = date_trunc('month', purchased_on::timestamp)::date
  AND competence_pending IS NULL;
