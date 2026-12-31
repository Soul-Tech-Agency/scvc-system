-- Money that moved on a contract before the bill it pays exists, and what was done with it: a part
-- deducted from a bill (an offset) or given back (an entry). The balance of an advance is its amount
-- less its live moves, never stored. Only adds: nothing here changes a stored row.
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.contract_advances (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  contract_id     UUID NOT NULL,
  transaction_id  UUID NOT NULL,
  amount          BIGINT NOT NULL CONSTRAINT contract_advances_amount_check CHECK (amount > 0),
  linked          BOOLEAN NOT NULL,
  notes           TEXT,
  created_by      UUID NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  reversed_by     UUID,
  reversed_at     TIMESTAMPTZ,
  reversal_reason TEXT,
  CONSTRAINT contract_advances_reversal_check
    CHECK (num_nonnulls(reversed_by, reversed_at, reversal_reason) IN (0, 3)),
  CONSTRAINT contract_advances_id_company_key UNIQUE (id, company_id),
  CONSTRAINT contract_advances_contract_company_fkey
    FOREIGN KEY (contract_id, company_id) REFERENCES finance.contracts (id, company_id),
  CONSTRAINT contract_advances_transaction_fkey
    FOREIGN KEY (transaction_id) REFERENCES finance.transactions (id)
);

CREATE INDEX contract_advances_contract_idx
  ON finance.contract_advances (company_id, contract_id, created_at, id);

CREATE UNIQUE INDEX contract_advances_live_transaction_key
  ON finance.contract_advances (transaction_id) WHERE reversed_at IS NULL;

CREATE TABLE finance.contract_advance_moves (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  contract_advance_id UUID NOT NULL,
  offset_id           UUID,
  transaction_id      UUID,
  amount              BIGINT NOT NULL
    CONSTRAINT contract_advance_moves_amount_check CHECK (amount > 0),
  moved_on            DATE NOT NULL,
  created_by          UUID NOT NULL,
  created_at          TIMESTAMPTZ NOT NULL,
  reversed_by         UUID,
  reversed_at         TIMESTAMPTZ,
  reversal_reason     TEXT,
  CONSTRAINT contract_advance_moves_target_check
    CHECK (num_nonnulls(offset_id, transaction_id) = 1),
  CONSTRAINT contract_advance_moves_reversal_check
    CHECK (num_nonnulls(reversed_by, reversed_at, reversal_reason) IN (0, 3)),
  CONSTRAINT contract_advance_moves_offset_key UNIQUE (offset_id),
  CONSTRAINT contract_advance_moves_transaction_key UNIQUE (transaction_id),
  CONSTRAINT contract_advance_moves_advance_company_fkey
    FOREIGN KEY (contract_advance_id, company_id)
    REFERENCES finance.contract_advances (id, company_id),
  CONSTRAINT contract_advance_moves_offset_company_fkey
    FOREIGN KEY (offset_id, company_id) REFERENCES finance.offsets (id, company_id),
  CONSTRAINT contract_advance_moves_transaction_fkey
    FOREIGN KEY (transaction_id) REFERENCES finance.transactions (id)
);

CREATE INDEX contract_advance_moves_advance_idx
  ON finance.contract_advance_moves (company_id, contract_advance_id, created_at, id);
