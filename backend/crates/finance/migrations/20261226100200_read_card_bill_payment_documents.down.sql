SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.document_links IN SHARE ROW EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.document_links WHERE target = 'card_bill_payment') THEN
    RAISE EXCEPTION 'finance.document_links holds links to bill payments: roll forward';
  END IF;
END $$;

CREATE OR REPLACE VIEW finance.document_visible_links AS
SELECT l.id, l.company_id, l.document_id, l.doc_type, l.target, l.title_id, l.settlement_id,
       t.id AS owner_title_id,
       s.deleted_at IS NOT NULL AS settlement_reversed,
       s.kind AS settlement_kind,
       l.linked_by, l.linked_at
FROM finance.document_links l
JOIN finance.documents d ON d.id = l.document_id AND d.company_id = l.company_id
LEFT JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
JOIN finance.titles t ON t.id = COALESCE(l.title_id, s.title_id) AND t.company_id = l.company_id
WHERE l.unlinked_at IS NULL AND d.purged_at IS NULL AND t.deleted_at IS NULL;

CREATE OR REPLACE VIEW finance.restricted_documents AS
SELECT DISTINCT l.company_id, l.document_id
FROM finance.document_links l
LEFT JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
JOIN finance.payroll_titles p
  ON p.title_id = COALESCE(l.title_id, s.title_id) AND p.company_id = l.company_id
UNION
SELECT d.company_id, d.id AS document_id
FROM finance.documents d
WHERE d.restricted_sticky;
