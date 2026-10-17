SET LOCAL lock_timeout = '5s';

CREATE TABLE party.partner_payment_accounts (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  partner_id      UUID NOT NULL REFERENCES party.partners (id) ON DELETE CASCADE,
  method          TEXT NOT NULL CHECK (method IN ('pix', 'bank_account', 'boleto', 'check', 'cash')),
  pix_key_type    TEXT CHECK (pix_key_type IN ('document', 'phone', 'email', 'random')),
  pix_key         TEXT,
  bank_code       TEXT,
  branch          TEXT,
  number          TEXT,
  account_kind    TEXT CHECK (account_kind IN ('checking', 'savings')),
  holder_name     TEXT,
  holder_document VARCHAR(14),
  notes           TEXT,
  is_primary      BOOLEAN NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ,
  CONSTRAINT partner_payment_accounts_pix_check CHECK (
    (method = 'pix') = (pix_key_type IS NOT NULL AND pix_key IS NOT NULL)
    AND (method = 'pix' OR (pix_key_type IS NULL AND pix_key IS NULL))
  ),
  CONSTRAINT partner_payment_accounts_bank_check CHECK (
    (method = 'bank_account') = (
      bank_code IS NOT NULL AND branch IS NOT NULL AND number IS NOT NULL AND account_kind IS NOT NULL
    )
    AND (
      method = 'bank_account'
      OR (bank_code IS NULL AND branch IS NULL AND number IS NULL AND account_kind IS NULL)
    )
  ),
  CONSTRAINT partner_payment_accounts_holder_check CHECK ((holder_name IS NULL) = (holder_document IS NULL))
);

CREATE INDEX partner_payment_accounts_partner_idx ON party.partner_payment_accounts (partner_id);
CREATE UNIQUE INDEX partner_payment_accounts_primary_key ON party.partner_payment_accounts (partner_id)
  WHERE is_primary AND deleted_at IS NULL;
CREATE UNIQUE INDEX partner_payment_accounts_pix_key ON party.partner_payment_accounts (partner_id, pix_key)
  WHERE method = 'pix' AND deleted_at IS NULL;
CREATE UNIQUE INDEX partner_payment_accounts_bank_key ON party.partner_payment_accounts (partner_id, bank_code, branch, number)
  WHERE method = 'bank_account' AND deleted_at IS NULL;
CREATE UNIQUE INDEX partner_payment_accounts_method_key ON party.partner_payment_accounts (partner_id, method)
  WHERE method IN ('boleto', 'check', 'cash') AND deleted_at IS NULL;
