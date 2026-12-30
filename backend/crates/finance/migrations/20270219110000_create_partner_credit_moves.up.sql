-- What a person did with a customer's credit: used it on a bill (an offset) or gave the money back
-- (an entry and its proofs). The balance of a credit is its amount less its moves not undone, never
-- stored. Only adds.
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.partner_credit_moves (
  id                UUID PRIMARY KEY,
  company_id        UUID NOT NULL,
  partner_credit_id UUID NOT NULL,
  offset_id         UUID,
  transaction_id    UUID,
  document_ids      UUID[] NOT NULL DEFAULT '{}',
  amount            BIGINT NOT NULL
    CONSTRAINT partner_credit_moves_amount_check CHECK (amount > 0),
  moved_on          DATE NOT NULL,
  created_by        UUID NOT NULL,
  created_at        TIMESTAMPTZ NOT NULL,
  reversed_by       UUID,
  reversed_at       TIMESTAMPTZ,
  reversal_reason   TEXT,
  CONSTRAINT partner_credit_moves_target_check
    CHECK (num_nonnulls(offset_id, transaction_id) = 1),
  CONSTRAINT partner_credit_moves_proof_check
    CHECK ((transaction_id IS NOT NULL) = (cardinality(document_ids) > 0)),
  CONSTRAINT partner_credit_moves_reversal_check
    CHECK (num_nonnulls(reversed_by, reversed_at, reversal_reason) IN (0, 3)),
  CONSTRAINT partner_credit_moves_offset_key UNIQUE (offset_id),
  CONSTRAINT partner_credit_moves_transaction_key UNIQUE (transaction_id),
  CONSTRAINT partner_credit_moves_credit_company_fkey
    FOREIGN KEY (partner_credit_id, company_id) REFERENCES finance.partner_credits (id, company_id)
    ON DELETE CASCADE,
  CONSTRAINT partner_credit_moves_offset_company_fkey
    FOREIGN KEY (offset_id, company_id) REFERENCES finance.offsets (id, company_id),
  CONSTRAINT partner_credit_moves_transaction_fkey
    FOREIGN KEY (transaction_id) REFERENCES finance.transactions (id)
);

CREATE INDEX partner_credit_moves_credit_idx
  ON finance.partner_credit_moves (company_id, partner_credit_id, created_at, id);
