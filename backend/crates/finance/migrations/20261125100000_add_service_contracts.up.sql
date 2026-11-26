-- ADR 0034 D10 migration 1 (#84): the service contracts' new tables, with the waiver's own end
-- date (D13.8). Purely additive: no existing table, row or constraint changes.
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.service_contracts (
  id                          UUID PRIMARY KEY,
  company_id                  UUID NOT NULL,
  number                      TEXT NOT NULL,
  partner_id                  UUID NOT NULL,
  product_id                  UUID NOT NULL,
  harvest_id                  UUID NOT NULL,
  estimated_quantity          BIGINT,
  billing_basis               TEXT NOT NULL,
  payment_modality            TEXT NOT NULL,
  payment_term_days           INTEGER,
  payment_due_on              DATE,
  delivery_from               DATE NOT NULL,
  delivery_until              DATE NOT NULL,
  waives_withdrawal_fee       BOOLEAN NOT NULL DEFAULT false,
  waives_withdrawal_fee_until DATE,
  notes                       TEXT,
  closed_at                   TIMESTAMPTZ,
  version                     BIGINT NOT NULL DEFAULT 0,
  created_at                  TIMESTAMPTZ NOT NULL,
  deleted_at                  TIMESTAMPTZ,
  CONSTRAINT service_contracts_id_company_key UNIQUE (id, company_id),
  CONSTRAINT service_contracts_billing_basis_check
    CHECK (billing_basis IN ('net_before_discounts', 'final_after_discounts')),
  CONSTRAINT service_contracts_payment_modality_check
    CHECK (payment_modality IN ('term', 'on_delivery')),
  CONSTRAINT service_contracts_term_days_check
    CHECK (payment_term_days IS NULL OR payment_term_days >= 0),
  CONSTRAINT service_contracts_payment_check CHECK (
    (payment_modality = 'term'
      AND (payment_term_days IS NULL) <> (payment_due_on IS NULL))
    OR (payment_modality = 'on_delivery'
      AND payment_term_days IS NULL AND payment_due_on IS NULL)
  ),
  CONSTRAINT service_contracts_delivery_check CHECK (delivery_until >= delivery_from),
  CONSTRAINT service_contracts_waiver_check
    CHECK (waives_withdrawal_fee = (waives_withdrawal_fee_until IS NOT NULL)),
  CONSTRAINT service_contracts_waiver_start_check
    CHECK (waives_withdrawal_fee_until IS NULL OR waives_withdrawal_fee_until >= delivery_from),
  CONSTRAINT service_contracts_waiver_end_check CHECK (
    waives_withdrawal_fee_until IS NULL
    OR waives_withdrawal_fee_until <= (delivery_until + INTERVAL '1 year')::date
  ),
  CONSTRAINT service_contracts_estimated_quantity_check
    CHECK (estimated_quantity IS NULL OR estimated_quantity > 0),
  CONSTRAINT service_contracts_number_length_check
    CHECK (char_length(number) BETWEEN 1 AND 30)
);

CREATE UNIQUE INDEX service_contracts_number_key
  ON finance.service_contracts (company_id, lower(number))
  WHERE deleted_at IS NULL;

CREATE INDEX service_contracts_list_idx
  ON finance.service_contracts (company_id, created_at DESC, id DESC)
  WHERE deleted_at IS NULL;

CREATE INDEX service_contracts_partner_idx
  ON finance.service_contracts (company_id, partner_id);

CREATE INDEX service_contracts_waiver_idx
  ON finance.service_contracts (company_id, partner_id, product_id)
  WHERE waives_withdrawal_fee AND deleted_at IS NULL;

CREATE INDEX service_contracts_open_client_idx
  ON finance.service_contracts (company_id, partner_id, product_id)
  WHERE closed_at IS NULL AND deleted_at IS NULL;

CREATE TABLE finance.service_lines (
  service_contract_id UUID NOT NULL,
  company_id          UUID NOT NULL,
  service_type        TEXT NOT NULL,
  pricing             TEXT NOT NULL,
  price               BIGINT NOT NULL,
  base_moisture       NUMERIC(6,3),
  CONSTRAINT service_lines_pkey PRIMARY KEY (service_contract_id, service_type),
  CONSTRAINT service_lines_contract_fkey
    FOREIGN KEY (service_contract_id, company_id)
    REFERENCES finance.service_contracts (id, company_id),
  CONSTRAINT service_lines_service_type_check CHECK (service_type IN ('cleaning', 'drying')),
  CONSTRAINT service_lines_pricing_check
    CHECK (pricing IN ('per_sack', 'per_ton', 'per_sack_per_moisture_point')),
  CONSTRAINT service_lines_price_check CHECK (price > 0),
  CONSTRAINT service_lines_base_moisture_check CHECK (
    (pricing = 'per_sack_per_moisture_point') = (base_moisture IS NOT NULL)
    AND (base_moisture IS NULL OR base_moisture BETWEEN 0 AND 100)
  ),
  CONSTRAINT service_lines_moisture_drying_check
    CHECK (pricing <> 'per_sack_per_moisture_point' OR service_type = 'drying')
);

CREATE TABLE finance.service_statements (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  service_contract_id UUID NOT NULL,
  issued_on           DATE NOT NULL,
  category_id         UUID NOT NULL REFERENCES finance.categories (id),
  total               BIGINT NOT NULL,
  status              TEXT NOT NULL,
  reversed_at         TIMESTAMPTZ,
  created_at          TIMESTAMPTZ NOT NULL,
  CONSTRAINT service_statements_id_company_key UNIQUE (id, company_id),
  CONSTRAINT service_statements_id_contract_key UNIQUE (id, service_contract_id),
  CONSTRAINT service_statements_contract_fkey
    FOREIGN KEY (service_contract_id, company_id)
    REFERENCES finance.service_contracts (id, company_id),
  CONSTRAINT service_statements_status_check CHECK (status IN ('confirmed', 'reversed')),
  CONSTRAINT service_statements_reversal_check
    CHECK ((status = 'reversed') = (reversed_at IS NOT NULL)),
  CONSTRAINT service_statements_total_check CHECK (total >= 0)
);

CREATE INDEX service_statements_list_idx
  ON finance.service_statements (company_id, issued_on DESC, id DESC);

CREATE INDEX service_statements_contract_idx
  ON finance.service_statements (service_contract_id);

CREATE TABLE finance.service_statement_items (
  statement_id       UUID NOT NULL,
  company_id         UUID NOT NULL,
  ticket_id          UUID NOT NULL,
  service_type       TEXT NOT NULL,
  pricing            TEXT NOT NULL,
  price              BIGINT NOT NULL,
  base_moisture      NUMERIC(6,3),
  basis_weight_grams BIGINT NOT NULL,
  measured_moisture  NUMERIC(9,3),
  moisture_points    NUMERIC(9,3),
  value              BIGINT NOT NULL,
  scale_code         TEXT NOT NULL,
  second_weighing_at TIMESTAMPTZ NOT NULL,
  CONSTRAINT service_statement_items_pkey PRIMARY KEY (statement_id, ticket_id, service_type),
  CONSTRAINT service_statement_items_statement_fkey
    FOREIGN KEY (statement_id, company_id)
    REFERENCES finance.service_statements (id, company_id),
  CONSTRAINT service_statement_items_service_type_check
    CHECK (service_type IN ('cleaning', 'drying')),
  CONSTRAINT service_statement_items_pricing_check
    CHECK (pricing IN ('per_sack', 'per_ton', 'per_sack_per_moisture_point')),
  CONSTRAINT service_statement_items_price_check CHECK (price > 0),
  CONSTRAINT service_statement_items_moisture_check CHECK (
    (pricing = 'per_sack_per_moisture_point') = (base_moisture IS NOT NULL)
    AND (pricing = 'per_sack_per_moisture_point') = (measured_moisture IS NOT NULL)
    AND (pricing = 'per_sack_per_moisture_point') = (moisture_points IS NOT NULL)
    AND (moisture_points IS NULL OR moisture_points >= 0)
  ),
  CONSTRAINT service_statement_items_weight_check CHECK (basis_weight_grams > 0),
  CONSTRAINT service_statement_items_value_check CHECK (value >= 0)
);

CREATE INDEX service_statement_items_ticket_idx
  ON finance.service_statement_items (ticket_id);

CREATE TABLE finance.service_ticket_links (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  service_contract_id UUID NOT NULL,
  ticket_id           UUID NOT NULL,
  statement_id        UUID,
  created_at          TIMESTAMPTZ NOT NULL,
  CONSTRAINT service_ticket_links_ticket_key UNIQUE (ticket_id),
  CONSTRAINT service_ticket_links_contract_fkey
    FOREIGN KEY (service_contract_id, company_id)
    REFERENCES finance.service_contracts (id, company_id),
  CONSTRAINT service_ticket_links_statement_fkey
    FOREIGN KEY (statement_id, service_contract_id)
    REFERENCES finance.service_statements (id, service_contract_id)
);

CREATE INDEX service_ticket_links_contract_idx
  ON finance.service_ticket_links (service_contract_id, created_at, id);

CREATE INDEX service_ticket_links_unbilled_idx
  ON finance.service_ticket_links (service_contract_id, created_at, id)
  WHERE statement_id IS NULL;

CREATE INDEX service_ticket_links_statement_idx
  ON finance.service_ticket_links (statement_id);

CREATE TABLE finance.service_contract_attachments (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  service_contract_id UUID NOT NULL,
  kind                TEXT NOT NULL,
  content_type        TEXT NOT NULL,
  size_bytes          BIGINT NOT NULL,
  sha256              TEXT NOT NULL,
  uploaded_by         UUID NOT NULL,
  uploaded_at         TIMESTAMPTZ NOT NULL,
  removed_by          UUID,
  removed_at          TIMESTAMPTZ,
  original_name       TEXT,
  CONSTRAINT service_contract_attachments_contract_fkey
    FOREIGN KEY (service_contract_id, company_id)
    REFERENCES finance.service_contracts (id, company_id),
  CONSTRAINT service_contract_attachments_type_check CHECK (
    (kind = 'photo' AND content_type IN ('image/jpeg', 'image/png', 'image/webp'))
    OR (kind = 'document' AND content_type = 'application/pdf')
  ),
  CONSTRAINT service_contract_attachments_sha256_check CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  CONSTRAINT service_contract_attachments_size_check CHECK (size_bytes > 0),
  CONSTRAINT service_contract_attachments_removal_check
    CHECK ((removed_by IS NULL) = (removed_at IS NULL)),
  CONSTRAINT service_contract_attachments_original_name_check
    CHECK (original_name IS NULL OR char_length(original_name) BETWEEN 1 AND 255),
  CONSTRAINT service_contract_attachments_removed_name_check
    CHECK (removed_at IS NULL OR original_name IS NULL)
);

CREATE INDEX service_contract_attachments_contract_idx
  ON finance.service_contract_attachments (service_contract_id);

CREATE UNIQUE INDEX service_contract_attachments_sha256_idx
  ON finance.service_contract_attachments (service_contract_id, sha256)
  WHERE removed_at IS NULL;
