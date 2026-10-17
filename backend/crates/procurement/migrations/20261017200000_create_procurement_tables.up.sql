SET LOCAL lock_timeout = '5s';

CREATE FUNCTION procurement.fold(value TEXT) RETURNS TEXT
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
AS $$
  SELECT lower(translate(
    value,
    'ÁÀÂÃÄÅáàâãäåÉÈÊËéèêëÍÌÎÏíìîïÓÒÔÕÖóòôõöÚÙÛÜúùûüÇçÑñÝýÿ',
    'AAAAAAaaaaaaEEEEeeeeIIIIiiiiOOOOOoooooUUUUuuuuCcNnYyy'
  ))
$$;

CREATE TABLE procurement.purchase_requests (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  year         INTEGER NOT NULL,
  sequence     INTEGER NOT NULL CHECK (sequence > 0),
  requested_on DATE NOT NULL,
  item         TEXT NOT NULL,
  product_id   UUID,
  quantity     NUMERIC(15,3) NOT NULL CHECK (quantity > 0),
  unit         TEXT NOT NULL CHECK (unit IN (
    'unit', 'piece', 'pair', 'set', 'box', 'pack', 'bale', 'bag', 'roll', 'bar', 'can',
    'gallon', 'bucket', 'meter', 'square_meter', 'cubic_meter', 'liter', 'kilogram', 'ton',
    'hour', 'day', 'service'
  )),
  requested_by TEXT NOT NULL,
  notes        TEXT,
  status       TEXT NOT NULL CHECK (status IN (
    'waiting', 'quoting', 'awaiting_approval', 'approved', 'rejected', 'bought', 'canceled'
  )),
  version      BIGINT NOT NULL DEFAULT 0,
  created_at   TIMESTAMPTZ NOT NULL,
  CONSTRAINT purchase_requests_number_key UNIQUE (company_id, year, sequence)
);

CREATE INDEX purchase_requests_company_status_idx ON procurement.purchase_requests (company_id, status);

CREATE TABLE procurement.quotes (
  id                 UUID PRIMARY KEY,
  request_id         UUID NOT NULL REFERENCES procurement.purchase_requests (id) ON DELETE CASCADE,
  company_id         UUID NOT NULL,
  store_name         TEXT NOT NULL,
  product_unit_price BIGINT NOT NULL CHECK (product_unit_price >= 0),
  service_unit_price BIGINT NOT NULL CHECK (service_unit_price >= 0),
  created_at         TIMESTAMPTZ NOT NULL,
  CHECK (product_unit_price + service_unit_price > 0)
);

CREATE INDEX quotes_request_idx ON procurement.quotes (request_id);
CREATE INDEX quotes_company_idx ON procurement.quotes (company_id);

CREATE TABLE procurement.request_choices (
  request_id UUID PRIMARY KEY REFERENCES procurement.purchase_requests (id) ON DELETE CASCADE,
  quote_id   UUID REFERENCES procurement.quotes (id),
  store_name TEXT NOT NULL,
  amount     BIGINT NOT NULL CHECK (amount > 0),
  reason     TEXT,
  chosen_by  UUID,
  chosen_at  TIMESTAMPTZ NOT NULL
);

CREATE TABLE procurement.request_approvals (
  request_id UUID PRIMARY KEY REFERENCES procurement.purchase_requests (id) ON DELETE CASCADE,
  decision   TEXT NOT NULL CHECK (decision IN ('approved', 'rejected')),
  quote_id   UUID,
  store_name TEXT NOT NULL,
  amount     BIGINT NOT NULL,
  note       TEXT,
  decided_by UUID NOT NULL,
  decided_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE procurement.request_buys (
  request_id UUID PRIMARY KEY REFERENCES procurement.purchase_requests (id) ON DELETE CASCADE,
  bought_on  DATE NOT NULL,
  bought_by  TEXT NOT NULL
);

CREATE TABLE procurement.request_cancellations (
  request_id  UUID PRIMARY KEY REFERENCES procurement.purchase_requests (id) ON DELETE CASCADE,
  reason      TEXT NOT NULL,
  canceled_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE procurement.request_expenses (
  request_id UUID PRIMARY KEY REFERENCES procurement.purchase_requests (id) ON DELETE CASCADE,
  origin     TEXT NOT NULL CHECK (origin IN ('input_purchase', 'title')),
  origin_id  UUID NOT NULL,
  amount     BIGINT NOT NULL,
  recorded   BOOLEAN NOT NULL,
  changed_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE procurement.settings (
  company_id        UUID PRIMARY KEY,
  approval_required BOOLEAN NOT NULL DEFAULT false
);

CREATE TABLE procurement.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
