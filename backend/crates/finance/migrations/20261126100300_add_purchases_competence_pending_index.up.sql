-- ADR 0028 D1 (M-D): the pending filter and the recompute's scan.
SET LOCAL lock_timeout = '5s';

CREATE INDEX purchases_competence_pending_idx ON finance.purchases (company_id, competence_pending)
  WHERE competence_pending IS NOT NULL;
