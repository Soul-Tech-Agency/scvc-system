-- The received note each purchase of supplies was opened from (#184), with the shape of
-- `finance.purchase_fiscal_notes`: the row holds the note until `released_at` is filled, when the
-- purchase is canceled. An older server cancels the purchase without filling it, so whether a note
-- is free also depends on the purchase's status. Only adds: an empty table, whose rows go with
-- their purchase.
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.input_purchase_fiscal_notes (
  input_purchase_id UUID PRIMARY KEY REFERENCES finance.input_purchases (id) ON DELETE CASCADE,
  company_id        UUID NOT NULL,
  invoice_id        UUID NOT NULL,
  number            TEXT NOT NULL,
  released_at       TIMESTAMPTZ
);

CREATE UNIQUE INDEX input_purchase_fiscal_notes_invoice_key
  ON finance.input_purchase_fiscal_notes (company_id, invoice_id) WHERE released_at IS NULL;
