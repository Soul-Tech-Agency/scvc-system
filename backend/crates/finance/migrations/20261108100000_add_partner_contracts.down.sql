SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.partner_contracts, finance.partner_contract_attachments, finance.withdrawals
  IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.partner_contracts)
     OR EXISTS (SELECT 1 FROM finance.partner_contract_attachments)
     OR EXISTS (SELECT 1 FROM finance.withdrawals WHERE partner_contract_id IS NOT NULL) THEN
    RAISE EXCEPTION 'partner contracts or their links exist: the partner contracts migration cannot be reverted';
  END IF;
END $$;

DROP TABLE finance.partner_contract_attachments;

DROP INDEX finance.withdrawals_partner_contract_idx;

ALTER TABLE finance.withdrawals
  DROP CONSTRAINT withdrawals_partner_contract_link_check,
  DROP CONSTRAINT withdrawals_partner_contract_fkey,
  DROP COLUMN partner_contract_linked_by,
  DROP COLUMN partner_contract_linked_at,
  DROP COLUMN partner_contract_id,
  DROP CONSTRAINT withdrawals_id_company_key;

DROP TABLE finance.partner_contracts;
