-- The company's grain that left without a buyer (#156): one row per movement, with why it left.
-- Only adds: nothing here changes a stored row.
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.company_withdrawals (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  movement_id  UUID NOT NULL,
  ticket_id    UUID,
  product_id   UUID NOT NULL,
  harvest_id   UUID,
  quantity     BIGINT NOT NULL CONSTRAINT company_withdrawals_quantity_check CHECK (quantity > 0),
  withdrawn_on DATE NOT NULL,
  occurred_at  TIMESTAMPTZ NOT NULL,
  status       TEXT NOT NULL
    CONSTRAINT company_withdrawals_status_check
      CHECK (status IN ('waiting', 'answered', 'sold', 'undone')),
  purpose      TEXT
    CONSTRAINT company_withdrawals_purpose_check
      CHECK (purpose IN ('own_use', 'donation', 'sample', 'other')),
  reason       TEXT
    CONSTRAINT company_withdrawals_reason_check CHECK (char_length(reason) BETWEEN 1 AND 10000),
  recipient_id UUID,
  answered_by  UUID,
  answered_at  TIMESTAMPTZ,
  version      BIGINT NOT NULL DEFAULT 0,
  created_at   TIMESTAMPTZ NOT NULL,
  CONSTRAINT company_withdrawals_movement_key UNIQUE (company_id, movement_id),
  CONSTRAINT company_withdrawals_answer_check CHECK (
    (purpose IS NULL) = (reason IS NULL)
    AND (purpose IS NULL) = (answered_at IS NULL)
    AND (purpose IS NOT NULL OR (recipient_id IS NULL AND answered_by IS NULL))
    AND (status <> 'answered' OR purpose IS NOT NULL)
    AND (status <> 'waiting' OR purpose IS NULL)
  )
);

CREATE INDEX company_withdrawals_company_idx
  ON finance.company_withdrawals (company_id, withdrawn_on);

CREATE INDEX company_withdrawals_ticket_idx
  ON finance.company_withdrawals (ticket_id) WHERE ticket_id IS NOT NULL;
