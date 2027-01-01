SET LOCAL lock_timeout = '5s';

-- #107: a purchase whose goods enter the stock at the delivery, and an undone one. Every purchase
-- from before keeps `awaits_delivery` false: its goods entered at its register.
ALTER TABLE finance.input_purchases
  ADD COLUMN awaits_delivery BOOLEAN NOT NULL DEFAULT false,
  ADD COLUMN undone_at       TIMESTAMPTZ,
  ADD COLUMN undone_by       UUID,
  ADD COLUMN undo_reason     TEXT;

CREATE TABLE finance.input_receipts (
  id                UUID PRIMARY KEY,
  company_id        UUID NOT NULL,
  input_purchase_id UUID NOT NULL REFERENCES finance.input_purchases (id) ON DELETE CASCADE,
  received_on       DATE NOT NULL,
  excess_reason     TEXT,
  received_by       UUID NOT NULL,
  created_at        TIMESTAMPTZ NOT NULL,
  undone_at         TIMESTAMPTZ,
  undone_by         UUID,
  undo_reason       TEXT,
  CONSTRAINT input_receipts_purchase_key UNIQUE (id, input_purchase_id),
  CONSTRAINT input_receipts_undo_check
    CHECK (undone_at IS NOT NULL OR num_nonnulls(undone_by, undo_reason) = 0)
);
CREATE INDEX input_receipts_purchase_idx ON finance.input_receipts (input_purchase_id);

CREATE TABLE finance.input_receipt_items (
  input_receipt_id  UUID NOT NULL,
  input_purchase_id UUID NOT NULL,
  line              SMALLINT NOT NULL,
  quantity          BIGINT NOT NULL CHECK (quantity > 0),
  excess            BIGINT NOT NULL,
  cost              BIGINT NOT NULL CHECK (cost >= 0),
  PRIMARY KEY (input_receipt_id, line),
  CONSTRAINT input_receipt_items_excess_check CHECK (excess BETWEEN 0 AND quantity),
  FOREIGN KEY (input_receipt_id, input_purchase_id)
    REFERENCES finance.input_receipts (id, input_purchase_id) ON DELETE CASCADE,
  FOREIGN KEY (input_purchase_id, line)
    REFERENCES finance.input_purchase_items (input_purchase_id, line) ON DELETE CASCADE
);
CREATE INDEX input_receipt_items_line_idx
  ON finance.input_receipt_items (input_purchase_id, line);

-- What was closed as "não vai chegar". A line may be closed again after it was reopened.
CREATE TABLE finance.input_purchase_closings (
  id                UUID PRIMARY KEY,
  company_id        UUID NOT NULL,
  input_purchase_id UUID NOT NULL,
  line              SMALLINT NOT NULL,
  quantity          BIGINT NOT NULL CHECK (quantity > 0),
  cost              BIGINT NOT NULL CHECK (cost >= 0),
  reason            TEXT NOT NULL,
  closed_by         UUID NOT NULL,
  closed_at         TIMESTAMPTZ NOT NULL,
  reopened_at       TIMESTAMPTZ,
  reopened_by       UUID,
  reopen_reason     TEXT,
  CONSTRAINT input_purchase_closings_reopen_check
    CHECK (num_nonnulls(reopened_at, reopened_by, reopen_reason) IN (0, 3)),
  FOREIGN KEY (input_purchase_id, line)
    REFERENCES finance.input_purchase_items (input_purchase_id, line) ON DELETE CASCADE
);
CREATE INDEX input_purchase_closings_line_idx
  ON finance.input_purchase_closings (input_purchase_id, line);
