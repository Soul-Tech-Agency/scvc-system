SET LOCAL lock_timeout = '5s';

CREATE TABLE fiscal.profiles (
  company_id         UUID PRIMARY KEY,
  legal_name         TEXT NOT NULL,
  trade_name         TEXT,
  state_registration TEXT NOT NULL CHECK (state_registration ~ '^[0-9]{2,14}$'),
  tax_regime         TEXT NOT NULL CHECK (tax_regime IN ('simples', 'simples_excess', 'normal', 'mei')),
  street             TEXT NOT NULL,
  number             TEXT NOT NULL,
  complement         TEXT,
  district           TEXT NOT NULL,
  city               TEXT NOT NULL,
  city_code          TEXT NOT NULL CHECK (city_code ~ '^[0-9]{7}$'),
  state              TEXT NOT NULL CHECK (state ~ '^[A-Z]{2}$'),
  zip                TEXT NOT NULL CHECK (zip ~ '^[0-9]{8}$'),
  environment        TEXT NOT NULL DEFAULT 'homologation' CHECK (environment IN ('homologation', 'production')),
  series             INTEGER NOT NULL DEFAULT 1 CHECK (series BETWEEN 1 AND 999),
  next_number        BIGINT NOT NULL DEFAULT 1 CHECK (next_number BETWEEN 1 AND 999999999),
  updated_at         TIMESTAMPTZ NOT NULL
);

CREATE TABLE fiscal.certificates (
  company_id       UUID PRIMARY KEY REFERENCES fiscal.profiles (company_id) ON DELETE CASCADE,
  pfx              BYTEA NOT NULL,
  password         BYTEA NOT NULL,
  owner            TEXT NOT NULL,
  expires_at       TIMESTAMPTZ NOT NULL,
  last_warned_days SMALLINT CHECK (last_warned_days IN (30, 15, 7, 1, 0))
);

CREATE TABLE fiscal.product_taxes (
  company_id UUID NOT NULL,
  product_id UUID NOT NULL,
  ncm        TEXT NOT NULL CHECK (ncm ~ '^[0-9]{8}$'),
  unit       TEXT NOT NULL CHECK (char_length(unit) BETWEEN 1 AND 6),
  PRIMARY KEY (company_id, product_id)
);

CREATE TABLE fiscal.customer_tax_profiles (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  name       TEXT NOT NULL,
  system_key TEXT CHECK (system_key IN ('rural_producer', 'taxpayer', 'non_taxpayer')),
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ,
  CONSTRAINT customer_tax_profiles_system_kept CHECK (system_key IS NULL OR deleted_at IS NULL)
);

CREATE UNIQUE INDEX customer_tax_profiles_name_key
  ON fiscal.customer_tax_profiles (company_id, name) WHERE deleted_at IS NULL;

CREATE UNIQUE INDEX customer_tax_profiles_system_key
  ON fiscal.customer_tax_profiles (company_id, system_key) WHERE system_key IS NOT NULL;

CREATE TABLE fiscal.partner_tax_profiles (
  company_id UUID NOT NULL,
  partner_id UUID NOT NULL,
  profile_id UUID NOT NULL REFERENCES fiscal.customer_tax_profiles (id),
  PRIMARY KEY (company_id, partner_id)
);

CREATE INDEX partner_tax_profiles_profile_idx ON fiscal.partner_tax_profiles (profile_id);

CREATE TABLE fiscal.tax_rules (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  name            TEXT NOT NULL,
  operation       TEXT NOT NULL CHECK (operation IN ('sale')),
  profile_id      UUID NOT NULL REFERENCES fiscal.customer_tax_profiles (id),
  destination     TEXT NOT NULL CHECK (destination IN ('in_state', 'out_of_state')),
  ncm             TEXT CHECK (ncm ~ '^[0-9]{8}$'),
  nature          TEXT NOT NULL,
  cfop            TEXT NOT NULL CHECK (cfop ~ '^[0-9]{4}$'),
  taxes           JSONB NOT NULL CHECK (jsonb_typeof(taxes) = 'object'),
  additional_info TEXT,
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ
);

CREATE UNIQUE INDEX tax_rules_name_key
  ON fiscal.tax_rules (company_id, name) WHERE deleted_at IS NULL;

CREATE UNIQUE INDEX tax_rules_scope_key
  ON fiscal.tax_rules (company_id, operation, profile_id, destination, ncm) NULLS NOT DISTINCT
  WHERE deleted_at IS NULL;

CREATE INDEX tax_rules_profile_idx ON fiscal.tax_rules (profile_id);

CREATE TABLE fiscal.invoices (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  direction          TEXT NOT NULL CHECK (direction IN ('issued', 'received')),
  kind               TEXT NOT NULL CHECK (kind IN ('nfe', 'cte', 'other')),
  access_key         TEXT CHECK (access_key ~ '^[0-9]{44}$'),
  number             TEXT NOT NULL,
  series             TEXT,
  issuer_document    TEXT NOT NULL,
  issuer_name        TEXT NOT NULL,
  recipient_document TEXT,
  issued_on          DATE NOT NULL,
  total              BIGINT NOT NULL CHECK (total >= 0),
  created_at         TIMESTAMPTZ NOT NULL,
  deleted_at         TIMESTAMPTZ,
  CONSTRAINT invoices_issued_shape CHECK (
    direction = 'received'
    OR (kind = 'nfe' AND series IS NOT NULL AND deleted_at IS NULL)
  ),
  CONSTRAINT invoices_received_key CHECK (
    direction = 'issued' OR kind = 'other' OR access_key IS NOT NULL
  )
);

CREATE UNIQUE INDEX invoices_access_key_key
  ON fiscal.invoices (company_id, access_key) WHERE deleted_at IS NULL;

CREATE UNIQUE INDEX invoices_number_key
  ON fiscal.invoices (company_id, series, number) WHERE direction = 'issued';

CREATE INDEX invoices_company_created_idx ON fiscal.invoices (company_id, created_at DESC, id DESC);

CREATE TABLE fiscal.invoice_operations (
  invoice_id   UUID PRIMARY KEY REFERENCES fiscal.invoices (id) ON DELETE CASCADE,
  operation    TEXT NOT NULL CHECK (operation IN ('sale', 'purchase', 'freight', 'input_purchase')),
  operation_id UUID NOT NULL
);

CREATE INDEX invoice_operations_operation_idx ON fiscal.invoice_operations (operation, operation_id);

CREATE TABLE fiscal.issued_invoices (
  invoice_id       UUID PRIMARY KEY REFERENCES fiscal.invoices (id) ON DELETE CASCADE,
  sale_id          UUID NOT NULL,
  status           TEXT NOT NULL CHECK (status IN ('processing', 'authorized', 'rejected', 'denied', 'canceled')),
  environment      TEXT NOT NULL CHECK (environment IN ('homologation', 'production')),
  tax_rule_id      UUID NOT NULL REFERENCES fiscal.tax_rules (id),
  processing_since TIMESTAMPTZ NOT NULL,
  additional_info  TEXT CHECK (char_length(additional_info) BETWEEN 1 AND 5000)
);

CREATE INDEX issued_invoices_processing_idx
  ON fiscal.issued_invoices (processing_since) WHERE status = 'processing';

CREATE UNIQUE INDEX issued_invoices_active_sale_key
  ON fiscal.issued_invoices (sale_id) WHERE status IN ('processing', 'authorized');

CREATE TABLE fiscal.sefaz_answers (
  invoice_id  UUID NOT NULL REFERENCES fiscal.invoices (id) ON DELETE CASCADE,
  answered_at TIMESTAMPTZ NOT NULL,
  step        TEXT NOT NULL CHECK (step IN ('transmission', 'query', 'cancellation')),
  result      TEXT NOT NULL CHECK (result IN ('processing', 'authorized', 'rejected', 'denied', 'canceled')),
  code        TEXT NOT NULL,
  message     TEXT NOT NULL,
  reference   TEXT,
  PRIMARY KEY (invoice_id, answered_at)
);

CREATE TABLE fiscal.invoice_cancellations (
  invoice_id  UUID PRIMARY KEY REFERENCES fiscal.invoices (id) ON DELETE CASCADE,
  reason      TEXT NOT NULL CHECK (char_length(reason) BETWEEN 15 AND 255),
  protocol    TEXT NOT NULL,
  canceled_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE fiscal.invoice_files (
  invoice_id   UUID NOT NULL REFERENCES fiscal.invoices (id) ON DELETE CASCADE,
  kind         TEXT NOT NULL CHECK (kind IN ('signed_xml', 'authorized_xml', 'danfe', 'cancellation_xml', 'received_xml', 'received_pdf')),
  content_type TEXT NOT NULL,
  size         BIGINT NOT NULL CHECK (size >= 0),
  sha256       TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  content      BYTEA NOT NULL,
  PRIMARY KEY (invoice_id, kind)
);

CREATE TABLE fiscal.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
