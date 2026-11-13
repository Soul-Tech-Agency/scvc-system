-- Restores the add_documents views only while they are still this migration's text (a later
-- union with another kind raises instead of being erased); the old index comes back first.
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  def TEXT;
  view TEXT;
BEGIN
  FOREACH view IN ARRAY ARRAY['titles_missing_receipt', 'titles_receipt_mismatch',
                              'payment_proof_balances', 'document_counting_links'] LOOP
    SELECT pg_get_viewdef(('finance.' || view)::regclass) INTO def;
    IF def NOT LIKE '%''payment''%' OR def NOT LIKE '%''intercompany''%' OR def LIKE '%credit%' THEN
      RAISE EXCEPTION 'finance.% is not 20261111210000''s text: %', view, def;
    END IF;
  END LOOP;
END $$;

CREATE INDEX settlements_active_payment_idx ON finance.settlements (title_id)
  WHERE deleted_at IS NULL AND kind = 'payment';

CREATE OR REPLACE VIEW finance.document_counting_links AS
SELECT v.*
FROM finance.document_visible_links v
WHERE v.target = 'title' OR (NOT v.settlement_reversed AND v.settlement_kind = 'payment');

CREATE OR REPLACE VIEW finance.payment_proof_balances AS
SELECT l.company_id, l.document_id,
       SUM(s.amount + s.interest - s.discount)::bigint AS linked_net_total,
       count(*) AS active_settlements
FROM finance.document_links l
JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
WHERE l.unlinked_at IS NULL AND l.doc_type IN ('comprovante', 'recibo')
  AND s.deleted_at IS NULL AND s.kind = 'payment'
GROUP BY l.company_id, l.document_id;

CREATE OR REPLACE VIEW finance.titles_missing_receipt AS
SELECT DISTINCT s.company_id, s.title_id
FROM finance.settlements s
WHERE s.deleted_at IS NULL AND s.kind = 'payment'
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
WHERE s.deleted_at IS NULL AND s.kind = 'payment'
  AND p.amount <> (
    SELECT SUM(s2.amount + s2.interest - s2.discount)::bigint
    FROM finance.document_links l2
    JOIN finance.settlements s2 ON s2.id = l2.settlement_id AND s2.company_id = l2.company_id
    WHERE l2.document_id = l.document_id AND l2.unlinked_at IS NULL
      AND s2.deleted_at IS NULL AND s2.kind = 'payment'
  );

DROP INDEX IF EXISTS finance.settlements_active_receipt_idx;
