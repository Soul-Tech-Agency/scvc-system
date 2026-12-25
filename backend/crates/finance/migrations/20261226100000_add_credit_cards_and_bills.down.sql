SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.cards, finance.accounts, finance.transactions,
  finance.account_period_closes, finance.document_links IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.cards WHERE kind = 'credit')
     OR EXISTS (SELECT 1 FROM finance.credit_cards) THEN
    RAISE EXCEPTION 'finance.cards holds credit cards: roll forward';
  END IF;
  IF EXISTS (SELECT 1 FROM finance.transactions WHERE origin IN ('card_bill', 'card_refund')) THEN
    RAISE EXCEPTION 'finance.transactions holds card bill payments or refunds: roll forward';
  END IF;
  IF EXISTS (SELECT 1 FROM finance.document_links WHERE target = 'card_bill_payment') THEN
    RAISE EXCEPTION 'finance.document_links holds links to bill payments: roll forward';
  END IF;
  IF EXISTS (SELECT 1 FROM finance.account_period_closes WHERE compared_source = 'bill') THEN
    RAISE EXCEPTION 'finance.account_period_closes holds closes compared with a bill: roll forward';
  END IF;
END $$;

DROP TRIGGER transactions_card_check ON finance.transactions;

CREATE OR REPLACE FUNCTION finance.transactions_period_guard() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
BEGIN
  IF TG_OP = 'TRUNCATE' THEN
    RAISE EXCEPTION USING ERRCODE = 'SC002', MESSAGE = 'period_guard', DETAIL = TG_TABLE_NAME;
  END IF;
  IF TG_OP = 'DELETE'
     AND current_setting('finance.purging_company', true)
           = OLD.company_id::text || ':' || txid_current()::text THEN
    RETURN OLD;
  END IF;
  IF TG_OP = 'UPDATE'
     AND OLD.account_id IS NOT DISTINCT FROM NEW.account_id
     AND OLD.direction IS NOT DISTINCT FROM NEW.direction
     AND OLD.amount IS NOT DISTINCT FROM NEW.amount
     AND OLD.occurred_on IS NOT DISTINCT FROM NEW.occurred_on
     AND OLD.deleted_at IS NOT DISTINCT FROM NEW.deleted_at
     AND OLD.category_id IS NOT DISTINCT FROM NEW.category_id
     AND OLD.planting_id IS NOT DISTINCT FROM NEW.planting_id
     AND OLD.origin IS NOT DISTINCT FROM NEW.origin
     AND OLD.origin_id IS NOT DISTINCT FROM NEW.origin_id
     AND OLD.company_id IS NOT DISTINCT FROM NEW.company_id THEN
    RETURN NEW;
  END IF;
  IF TG_OP IN ('UPDATE', 'DELETE') THEN
    PERFORM finance.check_transaction_period(OLD.company_id, OLD.account_id, OLD.occurred_on);
  END IF;
  IF TG_OP IN ('INSERT', 'UPDATE') THEN
    PERFORM finance.check_transaction_period(NEW.company_id, NEW.account_id, NEW.occurred_on);
    RETURN NEW;
  END IF;
  RETURN OLD;
END
$$;

DROP INDEX finance.document_links_card_bill_payment_idx;
DROP INDEX finance.document_links_live_card_bill_payment_key;
ALTER TABLE finance.document_links
  DROP CONSTRAINT document_links_card_bill_payment_fkey,
  DROP CONSTRAINT document_links_target_check,
  DROP CONSTRAINT document_links_target_shape_check,
  DROP CONSTRAINT document_links_type_target_check,
  DROP COLUMN card_bill_payment_id,
  ADD CONSTRAINT document_links_target_check CHECK (target IN ('title', 'settlement')),
  ADD CONSTRAINT document_links_target_shape_check CHECK (
    (target = 'title' AND title_id IS NOT NULL AND settlement_id IS NULL)
    OR (target = 'settlement' AND settlement_id IS NOT NULL AND title_id IS NULL)),
  ADD CONSTRAINT document_links_type_target_check CHECK (
    (target = 'title'
      AND doc_type IN ('nota_fiscal', 'boleto', 'cupom', 'contrato', 'pedido', 'outro'))
    OR (target = 'settlement' AND doc_type IN ('comprovante', 'recibo', 'outro')));

ALTER TABLE finance.account_period_closes
  DROP CONSTRAINT account_period_closes_compared_source_check,
  ADD CONSTRAINT account_period_closes_compared_source_check
    CHECK (compared_source IN ('ledger', 'typed', 'counted'));

ALTER TABLE finance.transactions
  DROP CONSTRAINT transactions_origin_check,
  ADD CONSTRAINT transactions_origin_check
    CHECK (origin IN ('manual', 'settlement', 'transfer', 'intercompany'));

DROP TABLE finance.card_bill_payments;
DROP TABLE finance.card_carries;
DROP TABLE finance.card_installments;
DROP TABLE finance.card_entries;
DROP TABLE finance.card_bills;
DROP TABLE finance.credit_card_terms;
DROP TABLE finance.credit_cards;

DROP FUNCTION finance.card_dates_check();
DROP FUNCTION finance.card_append_only();
DROP FUNCTION finance.card_transactions_check();
DROP FUNCTION finance.check_card_transaction(uuid);
DROP FUNCTION finance.card_rows_check();
DROP FUNCTION finance.card_closed_bills_check();
DROP FUNCTION finance.check_card_start(uuid, uuid, date);
DROP FUNCTION finance.card_entries_period_guard();
DROP FUNCTION finance.card_installments_period_guard();
DROP FUNCTION finance.check_card_bill_month(uuid, uuid, date);
DROP FUNCTION finance.card_bill_figures(uuid);

ALTER TABLE finance.accounts DROP CONSTRAINT accounts_id_company_kind_key;
ALTER TABLE finance.cards
  DROP CONSTRAINT cards_id_company_kind_key,
  DROP CONSTRAINT cards_kind_check;
ALTER TABLE finance.cards ADD CONSTRAINT cards_kind_check CHECK (kind = 'debit');
