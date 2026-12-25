SET LOCAL lock_timeout = '5s';

ALTER TABLE procurement.purchase_requests ADD COLUMN task_id UUID;

CREATE INDEX purchase_requests_task_idx ON procurement.purchase_requests (company_id, task_id)
  WHERE task_id IS NOT NULL;

ALTER TABLE procurement.quotes
  ADD COLUMN link     TEXT,
  ADD COLUMN model    TEXT,
  ADD COLUMN quantity NUMERIC(15,3) CONSTRAINT quotes_quantity_check CHECK (quantity > 0),
  ADD COLUMN freight  BIGINT NOT NULL DEFAULT 0 CONSTRAINT quotes_freight_check CHECK (freight >= 0),
  ADD COLUMN notes    TEXT;

CREATE TABLE procurement.request_marks (
  request_id UUID PRIMARY KEY REFERENCES procurement.purchase_requests (id) ON DELETE CASCADE,
  quote_id   UUID NOT NULL REFERENCES procurement.quotes (id) ON DELETE CASCADE,
  reason     TEXT,
  marked_by  UUID,
  marked_at  TIMESTAMPTZ NOT NULL
);

CREATE INDEX request_marks_quote_idx ON procurement.request_marks (quote_id);
