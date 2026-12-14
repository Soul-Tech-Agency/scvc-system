SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.shareholder_reference_prices (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  partner_id     UUID NOT NULL,
  product_id     UUID NOT NULL,
  price_per_sack BIGINT NOT NULL CHECK (price_per_sack > 0),
  created_by     UUID NOT NULL,
  created_at     TIMESTAMPTZ NOT NULL
);

CREATE INDEX shareholder_reference_prices_current_idx
  ON finance.shareholder_reference_prices (company_id, partner_id, product_id, created_at DESC, id DESC);

CREATE FUNCTION finance.refuse_reference_price_update() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'finance.%: a reference price is never changed', TG_TABLE_NAME
    USING ERRCODE = 'restrict_violation';
END $$;

CREATE TRIGGER shareholder_reference_prices_update
  BEFORE UPDATE ON finance.shareholder_reference_prices
  FOR EACH ROW EXECUTE FUNCTION finance.refuse_reference_price_update();

CREATE TABLE finance.shareholder_bill_marks (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  title_id      UUID NOT NULL,
  partner_id    UUID NOT NULL,
  marked_by     UUID NOT NULL,
  marked_at     TIMESTAMPTZ NOT NULL,
  unmarked_by   UUID,
  unmarked_at   TIMESTAMPTZ,
  unmark_reason TEXT,
  CONSTRAINT shareholder_bill_marks_title_fkey
    FOREIGN KEY (title_id, company_id) REFERENCES finance.titles (id, company_id),
  CONSTRAINT shareholder_bill_marks_unmark_check CHECK (
    (unmarked_by IS NULL AND unmarked_at IS NULL AND unmark_reason IS NULL)
    OR (unmarked_by IS NOT NULL AND unmarked_at IS NOT NULL AND unmark_reason IS NOT NULL)
  ),
  CONSTRAINT shareholder_bill_marks_reason_check CHECK (
    unmark_reason IS NULL OR char_length(unmark_reason) BETWEEN 1 AND 200
  )
);

CREATE UNIQUE INDEX shareholder_bill_marks_live_title_key
  ON finance.shareholder_bill_marks (title_id) WHERE unmarked_at IS NULL;

CREATE INDEX shareholder_bill_marks_partner_idx
  ON finance.shareholder_bill_marks (company_id, partner_id) WHERE unmarked_at IS NULL;
