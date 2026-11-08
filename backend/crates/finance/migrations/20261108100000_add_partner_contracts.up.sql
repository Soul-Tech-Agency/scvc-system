SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.partner_contracts (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  number         TEXT NOT NULL,
  seller_id      UUID NOT NULL,
  buyer_id       UUID NOT NULL,
  product_id     UUID NOT NULL,
  harvest_id     UUID NOT NULL,
  quantity       BIGINT NOT NULL CHECK (quantity > 0),
  price_per_sack BIGINT NOT NULL CHECK (price_per_sack >= 0),
  delivery_from  DATE NOT NULL,
  delivery_until DATE NOT NULL,
  notes          TEXT,
  closed_at      TIMESTAMPTZ,
  closed_by      UUID,
  removed_at     TIMESTAMPTZ,
  removed_by     UUID,
  version        BIGINT NOT NULL DEFAULT 0,
  created_at     TIMESTAMPTZ NOT NULL,
  created_by     UUID NOT NULL,
  CONSTRAINT partner_contracts_id_company_key UNIQUE (id, company_id),
  CONSTRAINT partner_contracts_delivery_check CHECK (delivery_until >= delivery_from),
  CONSTRAINT partner_contracts_parties_check CHECK (seller_id <> buyer_id),
  CONSTRAINT partner_contracts_closing_check CHECK ((closed_at IS NULL) = (closed_by IS NULL)),
  CONSTRAINT partner_contracts_removal_check CHECK ((removed_at IS NULL) = (removed_by IS NULL))
);

CREATE UNIQUE INDEX partner_contracts_number_key
  ON finance.partner_contracts (company_id, lower(number))
  WHERE removed_at IS NULL;

CREATE INDEX partner_contracts_position_idx
  ON finance.partner_contracts (company_id, harvest_id, product_id);

CREATE INDEX partner_contracts_open_seller_idx
  ON finance.partner_contracts (company_id, seller_id, product_id)
  WHERE closed_at IS NULL AND removed_at IS NULL;

CREATE INDEX partner_contracts_list_idx
  ON finance.partner_contracts (company_id, created_at DESC, id DESC);

ALTER TABLE finance.withdrawals
  ADD CONSTRAINT withdrawals_id_company_key UNIQUE (id, company_id);

ALTER TABLE finance.withdrawals
  ADD COLUMN partner_contract_id UUID,
  ADD COLUMN partner_contract_linked_at TIMESTAMPTZ,
  ADD COLUMN partner_contract_linked_by UUID;

ALTER TABLE finance.withdrawals
  ADD CONSTRAINT withdrawals_partner_contract_fkey
  FOREIGN KEY (partner_contract_id, company_id)
  REFERENCES finance.partner_contracts (id, company_id)
  NOT VALID;

ALTER TABLE finance.withdrawals
  ADD CONSTRAINT withdrawals_partner_contract_link_check CHECK (
    (partner_contract_id IS NULL) = (partner_contract_linked_at IS NULL)
    AND (partner_contract_id IS NULL) = (partner_contract_linked_by IS NULL)
  )
  NOT VALID;

ALTER TABLE finance.withdrawals VALIDATE CONSTRAINT withdrawals_partner_contract_fkey;
ALTER TABLE finance.withdrawals VALIDATE CONSTRAINT withdrawals_partner_contract_link_check;

CREATE INDEX withdrawals_partner_contract_idx
  ON finance.withdrawals (partner_contract_id)
  WHERE partner_contract_id IS NOT NULL;

CREATE TABLE finance.partner_contract_attachments (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  partner_contract_id UUID NOT NULL,
  withdrawal_id       UUID,
  kind                TEXT NOT NULL,
  content_type        TEXT NOT NULL,
  size_bytes          BIGINT NOT NULL CHECK (size_bytes > 0),
  sha256              TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  uploaded_by         UUID NOT NULL,
  uploaded_at         TIMESTAMPTZ NOT NULL,
  removed_by          UUID,
  removed_at          TIMESTAMPTZ,
  CONSTRAINT partner_contract_attachments_contract_fkey
    FOREIGN KEY (partner_contract_id, company_id)
    REFERENCES finance.partner_contracts (id, company_id),
  CONSTRAINT partner_contract_attachments_withdrawal_fkey
    FOREIGN KEY (withdrawal_id, company_id)
    REFERENCES finance.withdrawals (id, company_id),
  CONSTRAINT partner_contract_attachments_type_check CHECK (
    (kind = 'photo' AND content_type IN ('image/jpeg', 'image/png', 'image/webp'))
    OR (kind = 'document' AND content_type = 'application/pdf')
  ),
  CONSTRAINT partner_contract_attachments_removal_check CHECK (
    (removed_by IS NULL) = (removed_at IS NULL)
  )
);

CREATE INDEX partner_contract_attachments_contract_idx
  ON finance.partner_contract_attachments (partner_contract_id);

CREATE UNIQUE INDEX partner_contract_attachments_sha256_idx
  ON finance.partner_contract_attachments (partner_contract_id, sha256)
  WHERE removed_at IS NULL;
