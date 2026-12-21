-- ADR 0046 D3.2 with R2.9 and R3.5 (#127), migration M-I1, slice G1: the grain-debt actions.
-- A new table: no existing row changes.
SET LOCAL lock_timeout = '5s';

CREATE TABLE inventory.grain_debt_actions (
  id                       UUID PRIMARY KEY,
  company_id               UUID NOT NULL,
  kind                     TEXT NOT NULL,
  owner_id                 UUID NOT NULL,
  product_id               UUID NOT NULL,
  harvest_id               UUID,
  from_harvest_id          UUID,
  quantity                 BIGINT NOT NULL,
  price_per_sack           BIGINT,
  due_on                   DATE,
  reference_board_price_id UUID,
  reference_price_per_sack BIGINT,
  reason                   TEXT,
  movement_id              UUID NOT NULL,
  created_by               UUID NOT NULL,
  created_at               TIMESTAMPTZ NOT NULL,
  reversal_movement_id     UUID,
  reversed_by              UUID,
  reversed_at              TIMESTAMPTZ,
  reversal_reason          TEXT,
  CONSTRAINT grain_debt_actions_movement_key UNIQUE (movement_id),
  CONSTRAINT grain_debt_actions_product_fkey FOREIGN KEY (company_id, product_id)
    REFERENCES inventory.products (company_id, id),
  CONSTRAINT grain_debt_actions_harvest_fkey FOREIGN KEY (company_id, harvest_id)
    REFERENCES inventory.harvests (company_id, id),
  CONSTRAINT grain_debt_actions_from_harvest_fkey FOREIGN KEY (company_id, from_harvest_id)
    REFERENCES inventory.harvests (company_id, id),
  CONSTRAINT grain_debt_actions_movement_fkey FOREIGN KEY (company_id, movement_id)
    REFERENCES inventory.movements (company_id, id),
  CONSTRAINT grain_debt_actions_reversal_movement_fkey FOREIGN KEY (company_id, reversal_movement_id)
    REFERENCES inventory.movements (company_id, id),
  CONSTRAINT grain_debt_actions_kind_check CHECK (kind IN ('charge', 'waive', 'offset')),
  CONSTRAINT grain_debt_actions_quantity_check CHECK (quantity > 0),
  CONSTRAINT grain_debt_actions_price_check
    CHECK (price_per_sack IS NULL OR price_per_sack BETWEEN 1 AND 10000000000000),
  CONSTRAINT grain_debt_actions_reference_price_check
    CHECK (reference_price_per_sack IS NULL OR reference_price_per_sack BETWEEN 1 AND 10000000000000),
  CONSTRAINT grain_debt_actions_reason_check CHECK (reason IS NULL OR (
    reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]'
    AND length(reason) <= 200
    AND length(regexp_replace(reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$', '', 'g')) >= 10
  )),
  CONSTRAINT grain_debt_actions_reversal_reason_check CHECK (reversal_reason IS NULL OR (
    reversal_reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]'
    AND length(reversal_reason) <= 200
    AND length(regexp_replace(reversal_reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$', '', 'g')) >= 10
  )),
  CONSTRAINT gda_charge_shape CHECK (kind NOT IN ('charge', 'shareholder_charge')
    OR (price_per_sack IS NOT NULL AND reason IS NULL AND from_harvest_id IS NULL)),
  CONSTRAINT gda_waive_shape CHECK (kind <> 'waive'
    OR (reason IS NOT NULL AND price_per_sack IS NULL AND from_harvest_id IS NULL AND due_on IS NULL)),
  CONSTRAINT gda_offset_shape CHECK (kind <> 'offset'
    OR (from_harvest_id IS DISTINCT FROM harvest_id AND price_per_sack IS NULL AND reason IS NULL
      AND due_on IS NULL AND reference_board_price_id IS NULL AND reference_price_per_sack IS NULL)),
  CONSTRAINT gda_price_only_charge
    CHECK (price_per_sack IS NULL OR kind IN ('charge', 'shareholder_charge')),
  CONSTRAINT gda_due_only_charge CHECK (due_on IS NULL OR kind = 'charge'),
  CONSTRAINT gda_reversal_shape CHECK ((reversal_movement_id IS NULL) = (reversed_by IS NULL)
    AND (reversal_movement_id IS NULL) = (reversed_at IS NULL)),
  CONSTRAINT gda_reversal_reason
    CHECK ((reversal_reason IS NOT NULL) = (kind = 'waive' AND reversal_movement_id IS NOT NULL))
);

CREATE INDEX grain_debt_actions_history_idx
  ON inventory.grain_debt_actions (company_id, created_at DESC, id DESC);
CREATE INDEX grain_debt_actions_debt_idx
  ON inventory.grain_debt_actions (company_id, owner_id, product_id, harvest_id);
