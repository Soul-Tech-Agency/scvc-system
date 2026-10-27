SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.barter_purchases (
  input_purchase_id UUID PRIMARY KEY REFERENCES finance.input_purchases (id),
  company_id        UUID NOT NULL,
  contract_id       UUID NOT NULL REFERENCES finance.contracts (id),
  created_at        TIMESTAMPTZ NOT NULL
);

CREATE INDEX barter_purchases_contract_idx ON finance.barter_purchases (contract_id);

CREATE TABLE finance.offsets (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  contract_id UUID NOT NULL REFERENCES finance.contracts (id),
  sale_id     UUID NOT NULL REFERENCES finance.sales (id),
  amount      BIGINT NOT NULL CHECK (amount > 0),
  settled_on  DATE NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  deleted_at  TIMESTAMPTZ
);

CREATE INDEX offsets_contract_idx ON finance.offsets (contract_id) WHERE deleted_at IS NULL;
CREATE INDEX offsets_sale_idx ON finance.offsets (sale_id);

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM finance.settlements
    WHERE account_id IS NULL OR interest < 0 OR discount < 0
  ) THEN
    RAISE EXCEPTION 'finance.settlements has a row without an account';
  END IF;
END
$$;

ALTER TABLE finance.settlements
  ADD COLUMN kind TEXT NOT NULL DEFAULT 'payment',
  ADD COLUMN offset_id UUID REFERENCES finance.offsets (id),
  ALTER COLUMN account_id DROP NOT NULL,
  ADD CONSTRAINT settlements_kind_check CHECK (
    (kind = 'payment' AND account_id IS NOT NULL AND offset_id IS NULL)
    OR (kind = 'offset' AND account_id IS NULL AND offset_id IS NOT NULL
        AND interest = 0 AND discount = 0)
  );

CREATE INDEX settlements_offset_idx ON finance.settlements (offset_id)
  WHERE offset_id IS NOT NULL;
