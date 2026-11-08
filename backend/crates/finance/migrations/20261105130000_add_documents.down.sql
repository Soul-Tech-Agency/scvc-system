SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.documents) THEN
    RAISE EXCEPTION 'finance.documents has rows: the documents migration cannot be reverted';
  END IF;
  IF EXISTS (SELECT 1 FROM finance.categories WHERE is_payroll) THEN
    RAISE EXCEPTION 'a category is marked as payroll: the documents migration cannot be reverted';
  END IF;
  IF EXISTS (SELECT 1 FROM finance.contract_attachments WHERE original_name IS NOT NULL) THEN
    RAISE EXCEPTION 'a contract attachment keeps its original name: the documents migration cannot be reverted';
  END IF;
END $$;

DROP VIEW finance.document_retention;
DROP VIEW finance.titles_receipt_mismatch;
DROP VIEW finance.titles_missing_invoice;
DROP VIEW finance.titles_missing_receipt;
DROP VIEW finance.payment_proof_balances;
DROP VIEW finance.restricted_documents;
DROP VIEW finance.document_counting_links;
DROP VIEW finance.document_visible_links;
DROP VIEW finance.payroll_titles;

DROP TABLE finance.document_idempotency;
DROP TABLE finance.fiscal_notes;
DROP TABLE finance.document_receipts;
DROP TABLE finance.document_payment_proofs;
DROP TABLE finance.document_boletos;
DROP TABLE finance.document_invoices;
DROP TABLE finance.document_links;
DROP TABLE finance.document_versions;
DROP TABLE finance.documents;

ALTER TABLE finance.contract_attachments
  DROP CONSTRAINT contract_attachments_removed_name_check,
  DROP CONSTRAINT contract_attachments_original_name_check,
  DROP COLUMN original_name;

DROP INDEX finance.settlements_active_payment_idx;

ALTER TABLE finance.categories DROP CONSTRAINT categories_payroll_kind_check;
ALTER TABLE finance.categories DROP COLUMN is_payroll;

ALTER TABLE finance.settlements DROP CONSTRAINT settlements_id_company_key;
ALTER TABLE finance.titles DROP CONSTRAINT titles_id_company_key;
