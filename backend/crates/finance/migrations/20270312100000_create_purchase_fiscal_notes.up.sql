-- The received note each purchase was opened from (#154, ADR 0060). The row holds the note until
-- `released_at` is filled, when the purchase is canceled. An older server cancels the purchase
-- without filling it, so whether a note is free also depends on the purchase's status. Only adds:
-- an empty table, whose rows go with their purchase.
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.purchase_fiscal_notes (
  purchase_id UUID PRIMARY KEY REFERENCES finance.purchases (id) ON DELETE CASCADE,
  company_id  UUID NOT NULL,
  invoice_id  UUID NOT NULL,
  number      TEXT NOT NULL,
  released_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX purchase_fiscal_notes_invoice_key
  ON finance.purchase_fiscal_notes (company_id, invoice_id) WHERE released_at IS NULL;
