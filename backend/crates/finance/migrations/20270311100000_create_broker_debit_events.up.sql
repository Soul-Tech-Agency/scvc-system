-- What became of each debit proposed to a broker (ADR 0037 R2 12.3): lowered, canceled, confirmed,
-- declined, or to check, one row a change, the amount being what the debit is worth after it; the
-- proposal itself never changes. `checked` (closes a to check) and `reopened` (takes back a refusal)
-- are only room for later: nothing writes them. And whether a reversed commission had something
-- settled. Only adds; no row changes: an empty had_payment is of a reversal from before.
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.broker_debit_events (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  proposal_id UUID NOT NULL,
  seq         SMALLINT NOT NULL,
  kind        TEXT NOT NULL,
  cause       TEXT,
  amount      BIGINT NOT NULL,
  title_id    UUID,
  reason      TEXT,
  created_by  UUID,
  created_at  TIMESTAMPTZ NOT NULL,
  CONSTRAINT broker_debit_events_proposal_fkey
    FOREIGN KEY (proposal_id, company_id)
    REFERENCES finance.broker_debit_proposals (id, company_id) ON DELETE CASCADE,
  CONSTRAINT broker_debit_events_title_fkey
    FOREIGN KEY (title_id, company_id) REFERENCES finance.titles (id, company_id),
  CONSTRAINT broker_debit_events_seq_key UNIQUE (proposal_id, seq),
  CONSTRAINT broker_debit_events_seq_check CHECK (seq > 0),
  CONSTRAINT broker_debit_events_kind_check
    CHECK (kind IN ('reduced', 'canceled', 'confirmed', 'declined', 'to_check', 'checked',
                    'reopened')),
  CONSTRAINT broker_debit_events_cause_check CHECK (cause IN ('payment_undone', 'load_back')),
  CONSTRAINT broker_debit_events_amount_check CHECK (amount >= 0),
  CONSTRAINT broker_debit_events_reason_check CHECK (length(reason) BETWEEN 1 AND 10000),
  CONSTRAINT broker_debit_events_shape_check CHECK (
    (kind IN ('reduced', 'canceled', 'to_check')) = (cause IS NOT NULL)
    AND (cause IS NULL) = (created_by IS NOT NULL)
    AND (kind <> 'canceled' OR amount = 0)
    AND (amount > 0 OR kind IN ('canceled', 'to_check', 'checked'))
    AND (kind = 'confirmed') = (title_id IS NOT NULL)
    AND (kind <> 'declined' OR reason IS NOT NULL)
    AND (reason IS NULL OR kind IN ('declined', 'checked', 'reopened')))
);

ALTER TABLE finance.commission_reversals ADD COLUMN had_payment BOOLEAN;
