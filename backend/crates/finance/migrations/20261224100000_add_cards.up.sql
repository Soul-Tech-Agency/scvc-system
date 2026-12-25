SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.cards (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  kind            TEXT NOT NULL,
  name            TEXT,
  brand           TEXT NOT NULL,
  last_digits     TEXT NOT NULL,
  bank_account_id UUID NOT NULL,
  version         BIGINT NOT NULL DEFAULT 0,
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ,
  CONSTRAINT cards_id_company_key UNIQUE (id, company_id),
  CONSTRAINT cards_kind_check CHECK (kind = 'debit'),
  CONSTRAINT cards_name_check CHECK ((kind = 'debit') = (name IS NOT NULL)),
  CONSTRAINT cards_last_digits_check CHECK (last_digits ~ '^[0-9]{4}$'),
  CONSTRAINT cards_bank_account_fkey FOREIGN KEY (bank_account_id, company_id)
    REFERENCES finance.accounts (id, company_id)
);
CREATE UNIQUE INDEX cards_name_key ON finance.cards (company_id, name)
  WHERE deleted_at IS NULL AND name IS NOT NULL;
CREATE INDEX cards_bank_account_idx ON finance.cards (bank_account_id);

CREATE TABLE finance.transaction_cards (
  transaction_id UUID PRIMARY KEY REFERENCES finance.transactions (id) ON DELETE CASCADE,
  company_id     UUID NOT NULL,
  card_id        UUID NOT NULL,
  account_id     UUID NOT NULL,
  CONSTRAINT transaction_cards_card_fkey FOREIGN KEY (card_id, company_id)
    REFERENCES finance.cards (id, company_id)
);
CREATE INDEX transaction_cards_card_idx ON finance.transaction_cards (card_id);
CREATE INDEX transaction_cards_company_idx ON finance.transaction_cards (company_id);

CREATE FUNCTION finance.transaction_cards_check() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM finance.transactions t
    WHERE t.id = NEW.transaction_id AND t.company_id = NEW.company_id
      AND t.account_id = NEW.account_id
  ) THEN
    RAISE EXCEPTION USING ERRCODE = 'SC003', MESSAGE = 'card_mismatch', DETAIL = TG_TABLE_NAME;
  END IF;
  RETURN NEW;
END
$$;

CREATE TRIGGER transaction_cards_check
  BEFORE INSERT OR UPDATE ON finance.transaction_cards
  FOR EACH ROW EXECUTE FUNCTION finance.transaction_cards_check();
