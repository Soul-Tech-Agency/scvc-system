-- ADR 0025 Delta 8 (AC-36), DBA review C1-C6: a settlement bears a receipt when
-- deleted_at IS NULL AND kind IN ('payment', 'intercompany'). Catalog only: the four views by
-- CREATE OR REPLACE (same columns, only the predicate changes; no dependents), then the old
-- payment-only partial index is dropped last. The precondition and content guards raise instead
-- of overwriting a view another branch already widened (ADR 0024's credit has no receipt).
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  def TEXT;
  view TEXT;
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.settlements'::regclass AND conname = 'settlements_kind_check' AND contype = 'c';
  IF def IS NULL OR def NOT LIKE '%''intercompany''%' THEN
    RAISE EXCEPTION 'settlements_kind_check does not name intercompany: run 20261111190000 first';
  END IF;
  FOREACH view IN ARRAY ARRAY['titles_missing_receipt', 'titles_receipt_mismatch',
                              'payment_proof_balances', 'document_counting_links'] LOOP
    SELECT pg_get_viewdef(('finance.' || view)::regclass) INTO def;
    IF def NOT LIKE '%''payment''%' OR def LIKE '%intercompany%' OR def LIKE '%credit%' THEN
      RAISE EXCEPTION 'finance.% is not the add_documents text: %', view, def;
    END IF;
  END LOOP;
END $$;

CREATE OR REPLACE VIEW finance.document_counting_links AS
SELECT v.*
FROM finance.document_visible_links v
WHERE v.target = 'title'
   OR (NOT v.settlement_reversed AND v.settlement_kind IN ('payment', 'intercompany'));

CREATE OR REPLACE VIEW finance.payment_proof_balances AS
SELECT l.company_id, l.document_id,
       SUM(s.amount + s.interest - s.discount)::bigint AS linked_net_total,
       count(*) AS active_settlements
FROM finance.document_links l
JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
WHERE l.unlinked_at IS NULL AND l.doc_type IN ('comprovante', 'recibo')
  AND s.deleted_at IS NULL AND s.kind IN ('payment', 'intercompany')
GROUP BY l.company_id, l.document_id;

CREATE OR REPLACE VIEW finance.titles_missing_receipt AS
SELECT DISTINCT s.company_id, s.title_id
FROM finance.settlements s
WHERE s.deleted_at IS NULL AND s.kind IN ('payment', 'intercompany')
  AND NOT EXISTS (
    SELECT 1 FROM finance.document_links l
    JOIN finance.documents d ON d.id = l.document_id AND d.company_id = l.company_id
    WHERE l.company_id = s.company_id AND l.settlement_id = s.id AND l.unlinked_at IS NULL
      AND l.doc_type IN ('comprovante', 'recibo') AND d.purged_at IS NULL
  );

CREATE OR REPLACE VIEW finance.titles_receipt_mismatch AS
SELECT DISTINCT s.company_id, s.title_id
FROM finance.settlements s
JOIN finance.document_links l
  ON l.settlement_id = s.id AND l.company_id = s.company_id AND l.unlinked_at IS NULL
 AND l.doc_type IN ('comprovante', 'recibo')
JOIN finance.document_payment_proofs p
  ON p.document_id = l.document_id AND p.company_id = l.company_id AND p.amount IS NOT NULL
WHERE s.deleted_at IS NULL AND s.kind IN ('payment', 'intercompany')
  AND p.amount <> (
    SELECT SUM(s2.amount + s2.interest - s2.discount)::bigint
    FROM finance.document_links l2
    JOIN finance.settlements s2 ON s2.id = l2.settlement_id AND s2.company_id = l2.company_id
    WHERE l2.document_id = l.document_id AND l2.unlinked_at IS NULL
      AND s2.deleted_at IS NULL AND s2.kind IN ('payment', 'intercompany')
  );

DROP INDEX finance.settlements_active_payment_idx;
