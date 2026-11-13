-- ADR 0024 Delta 1, N1 (DBA C1): a sale contract's customer credit (#71 S3b). Additive: a
-- unique key on a small table, then three new, empty tables. Composite (x_id, company_id) foreign
-- keys only, never a single-column one beside them (the 2026-11-10 installments purge defect).
-- "Same contract" for a use, its parts and its title, and the sum of the parts, stay in the
-- aggregate (audit queries P-2 to P-4), so CR-8 needs no schema change.
SET LOCAL lock_timeout = '5s';

-- Key for the composite foreign key to contracts. Guarded: ADR 0012 G2 (or another wave) may add
-- the same name first; another definition under that name is an error. The accounts key is owned
-- by 20261110140000_add_accounts_id_company_key.
DO $$
DECLARE def text;
BEGIN
  SELECT pg_get_constraintdef(c.oid) INTO def FROM pg_constraint c
   WHERE c.conrelid = 'finance.contracts'::regclass
     AND c.conname = 'contracts_id_company_key' AND c.contype = 'u';
  IF def IS NULL THEN
    IF to_regclass('finance.contracts_id_company_key') IS NOT NULL THEN
      RAISE EXCEPTION 'finance.contracts_id_company_key exists but is not a unique constraint of finance.contracts';
    END IF;
    ALTER TABLE finance.contracts
      ADD CONSTRAINT contracts_id_company_key UNIQUE (id, company_id);
  ELSIF def <> 'UNIQUE (id, company_id)' THEN
    RAISE EXCEPTION 'finance.contracts_id_company_key exists with another definition: %', def;
  END IF;
END $$;

CREATE TABLE finance.customer_credits (
  id UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  contract_id UUID NOT NULL,
  account_id UUID NOT NULL,
  amount BIGINT NOT NULL CHECK (amount > 0),
  used_amount BIGINT NOT NULL DEFAULT 0,
  received_on DATE NOT NULL,
  notes TEXT,
  version BIGINT NOT NULL DEFAULT 0,
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ,
  -- AC-38a: who reversed it (a party user id, no cross-module FK); set with deleted_at.
  removed_by UUID,
  CONSTRAINT customer_credits_id_company_key UNIQUE (id, company_id),
  CONSTRAINT customer_credits_contract_company_fkey FOREIGN KEY (contract_id, company_id)
    REFERENCES finance.contracts (id, company_id),
  CONSTRAINT customer_credits_account_company_fkey FOREIGN KEY (account_id, company_id)
    REFERENCES finance.accounts (id, company_id),
  CONSTRAINT customer_credits_used_check CHECK (used_amount BETWEEN 0 AND amount),
  CONSTRAINT customer_credits_removed_unused_check CHECK (deleted_at IS NULL OR used_amount = 0),
  CONSTRAINT customer_credits_notes_check CHECK (notes IS NULL OR char_length(notes) <= 200),
  CONSTRAINT customer_credits_removed_by_check CHECK ((deleted_at IS NULL) = (removed_by IS NULL))
);
CREATE INDEX customer_credits_contract_idx ON finance.customer_credits (company_id, contract_id)
  WHERE deleted_at IS NULL;

CREATE TABLE finance.credit_uses (
  id UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  contract_id UUID NOT NULL,
  -- No inline CHECK here: Postgres would name it credit_uses_kind_check, the name of the
  -- table check below, which already allows only 'compensation' and 'refund'.
  kind TEXT NOT NULL,
  title_id UUID,
  account_id UUID,
  amount BIGINT NOT NULL CHECK (amount > 0),
  used_on DATE NOT NULL,
  notes TEXT,
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ,
  -- AC-38a/AC-38c (DBA V1): the reversal's trace; ids only, no cross-module FK (party user,
  -- fiscal invoice). reversed_by is NULL when System reversed it.
  reversed_by UUID,
  reversal_reason TEXT,
  reversal_invoice_id UUID,
  CONSTRAINT credit_uses_id_company_key UNIQUE (id, company_id),
  CONSTRAINT credit_uses_contract_company_fkey FOREIGN KEY (contract_id, company_id)
    REFERENCES finance.contracts (id, company_id),
  CONSTRAINT credit_uses_title_company_fkey FOREIGN KEY (title_id, company_id)
    REFERENCES finance.titles (id, company_id),
  CONSTRAINT credit_uses_account_company_fkey FOREIGN KEY (account_id, company_id)
    REFERENCES finance.accounts (id, company_id),
  CONSTRAINT credit_uses_kind_check CHECK (
    (kind = 'compensation' AND title_id IS NOT NULL AND account_id IS NULL)
    OR (kind = 'refund' AND account_id IS NOT NULL AND title_id IS NULL)),
  CONSTRAINT credit_uses_notes_check CHECK (notes IS NULL OR char_length(notes) <= 200),
  CONSTRAINT credit_uses_reversal_check CHECK (
    (deleted_at IS NULL AND reversal_reason IS NULL AND reversed_by IS NULL
     AND reversal_invoice_id IS NULL)
    OR (deleted_at IS NOT NULL
        AND reversal_reason IS NOT NULL
        AND reversal_reason IN ('manual', 'invoice_canceled', 'sale_undone')
        AND (reversal_reason <> 'manual' OR reversed_by IS NOT NULL)
        AND ((reversal_reason = 'invoice_canceled') = (reversal_invoice_id IS NOT NULL))))
);
CREATE INDEX credit_uses_contract_idx ON finance.credit_uses (company_id, contract_id)
  WHERE deleted_at IS NULL;
-- Not partial on deleted_at: the foreign key check on a title delete must see reversed uses.
CREATE INDEX credit_uses_title_idx ON finance.credit_uses (title_id) WHERE title_id IS NOT NULL;

CREATE TABLE finance.credit_use_parts (
  credit_use_id UUID NOT NULL,
  credit_id UUID NOT NULL,
  company_id UUID NOT NULL,
  amount BIGINT NOT NULL CHECK (amount > 0),
  PRIMARY KEY (credit_use_id, credit_id),
  CONSTRAINT credit_use_parts_use_company_fkey FOREIGN KEY (credit_use_id, company_id)
    REFERENCES finance.credit_uses (id, company_id),
  CONSTRAINT credit_use_parts_credit_company_fkey FOREIGN KEY (credit_id, company_id)
    REFERENCES finance.customer_credits (id, company_id)
);
CREATE INDEX credit_use_parts_credit_idx ON finance.credit_use_parts (credit_id);
