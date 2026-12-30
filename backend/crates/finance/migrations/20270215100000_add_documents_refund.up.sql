-- The proof that the money of a reversed payment came back (CVR-30): a document of the settlement
-- that never counts as the payment's own receipt. Only adds: every document of today is false.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.documents
  ADD COLUMN refund BOOLEAN NOT NULL DEFAULT false,
  ADD CONSTRAINT documents_refund_check CHECK (NOT refund OR doc_type = 'comprovante') NOT VALID;

CREATE INDEX documents_refund_idx ON finance.documents (id) WHERE refund;

CREATE OR REPLACE VIEW finance.document_counting_links AS
SELECT v.*
FROM finance.document_visible_links v
WHERE v.target = 'title'
   OR (NOT v.settlement_reversed AND v.settlement_kind IN ('payment', 'intercompany')
       AND NOT EXISTS (SELECT 1 FROM finance.documents r WHERE r.id = v.document_id AND r.refund));

CREATE OR REPLACE VIEW finance.payment_proof_balances AS
SELECT l.company_id, l.document_id,
       SUM(s.amount + s.interest - s.discount)::bigint AS linked_net_total,
       count(*) AS active_settlements
FROM finance.document_links l
JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
WHERE l.unlinked_at IS NULL AND l.doc_type IN ('comprovante', 'recibo')
  AND s.deleted_at IS NULL AND s.kind IN ('payment', 'intercompany')
  AND NOT EXISTS (SELECT 1 FROM finance.documents r WHERE r.id = l.document_id AND r.refund)
GROUP BY l.company_id, l.document_id;

CREATE OR REPLACE VIEW finance.titles_missing_receipt AS
SELECT DISTINCT s.company_id, s.title_id
FROM finance.settlements s
WHERE s.deleted_at IS NULL AND s.kind IN ('payment', 'intercompany')
  AND NOT EXISTS (
    SELECT 1 FROM finance.document_links l
    JOIN finance.documents d ON d.id = l.document_id AND d.company_id = l.company_id
    WHERE l.company_id = s.company_id AND l.settlement_id = s.id AND l.unlinked_at IS NULL
      AND l.doc_type IN ('comprovante', 'recibo') AND d.purged_at IS NULL AND NOT d.refund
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
  AND NOT EXISTS (SELECT 1 FROM finance.documents r WHERE r.id = l.document_id AND r.refund)
  AND p.amount <> (
    SELECT SUM(s2.amount + s2.interest - s2.discount)::bigint
    FROM finance.document_links l2
    JOIN finance.settlements s2 ON s2.id = l2.settlement_id AND s2.company_id = l2.company_id
    WHERE l2.document_id = l.document_id AND l2.unlinked_at IS NULL
      AND s2.deleted_at IS NULL AND s2.kind IN ('payment', 'intercompany')
  );
