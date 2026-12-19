SET LOCAL lock_timeout = '5s';

CREATE TABLE IF NOT EXISTS fiscal.invoice_vehicles (
  invoice_id UUID NOT NULL REFERENCES fiscal.invoices (id) ON DELETE CASCADE,
  position   SMALLINT NOT NULL CHECK (position >= 0),
  role       TEXT NOT NULL CHECK (role IN ('tractor', 'trailer')),
  plate      TEXT NOT NULL CHECK (char_length(plate) BETWEEN 1 AND 20),
  plate_key  TEXT NOT NULL CHECK (plate_key ~ '^[A-Z0-9]+$'),
  uf         TEXT NOT NULL CHECK (uf ~ '^[A-Z]{2}$'),
  PRIMARY KEY (invoice_id, position)
);

CREATE INDEX IF NOT EXISTS invoice_vehicles_plate_key_idx
  ON fiscal.invoice_vehicles (plate_key);
