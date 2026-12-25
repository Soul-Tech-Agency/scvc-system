SET LOCAL lock_timeout = '5s';

-- ADR 0053 D5: a link to the payment of a card's bill is visible, also after the payment is
-- undone, as a reversed settlement's is. It has no title.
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
WHERE l.unlinked_at IS NULL AND d.purged_at IS NULL AND t.deleted_at IS NULL
UNION ALL
SELECT l.id, l.company_id, l.document_id, l.doc_type, l.target, l.title_id, l.settlement_id,
       NULL::uuid, y.reversed_at IS NOT NULL, NULL::text, l.linked_by, l.linked_at
FROM finance.document_links l
JOIN finance.documents d ON d.id = l.document_id AND d.company_id = l.company_id
JOIN finance.card_bill_payments y
  ON y.id = l.card_bill_payment_id AND y.company_id = l.company_id
WHERE l.unlinked_at IS NULL AND d.purged_at IS NULL;

-- ADR 0053 D5: the document of a bill's payment is restricted when any purchase the bill ever had
-- is of a payroll title.
CREATE OR REPLACE VIEW finance.restricted_documents AS
SELECT DISTINCT l.company_id, l.document_id
FROM finance.document_links l
LEFT JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
JOIN finance.payroll_titles p
  ON p.title_id = COALESCE(l.title_id, s.title_id) AND p.company_id = l.company_id
UNION
SELECT d.company_id, d.id AS document_id
FROM finance.documents d
WHERE d.restricted_sticky
UNION
SELECT l.company_id, l.document_id
FROM finance.document_links l
JOIN finance.card_bill_payments y
  ON y.id = l.card_bill_payment_id AND y.company_id = l.company_id
JOIN finance.card_installments i ON i.bill_id = y.bill_id
JOIN finance.card_entries e ON e.id = i.entry_id
JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'settlement'
JOIN finance.settlements s ON s.id = x.origin_id AND s.company_id = l.company_id
JOIN finance.payroll_titles p ON p.title_id = s.title_id AND p.company_id = l.company_id;
