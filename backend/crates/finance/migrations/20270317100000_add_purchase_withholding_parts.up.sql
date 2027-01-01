SET LOCAL lock_timeout = '5s';

-- What a purchase's withheld amount has on a guide of the month besides its own (#155). The rest of
-- `purchase_withholdings.amount` is on the guide that row names, or on the month's first.
CREATE TABLE finance.purchase_withholding_parts (
  purchase_id    UUID NOT NULL REFERENCES finance.purchases (id) ON DELETE CASCADE,
  tax_id         UUID NOT NULL REFERENCES finance.withholding_taxes (id),
  guide_title_id UUID NOT NULL REFERENCES finance.titles (id) ON DELETE CASCADE,
  amount         BIGINT NOT NULL CHECK (amount > 0),
  PRIMARY KEY (purchase_id, tax_id, guide_title_id)
);
CREATE INDEX purchase_withholding_parts_tax_idx ON finance.purchase_withholding_parts (tax_id);
CREATE INDEX purchase_withholding_parts_guide_idx
  ON finance.purchase_withholding_parts (guide_title_id);
