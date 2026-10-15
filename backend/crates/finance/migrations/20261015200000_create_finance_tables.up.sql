SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.accounts (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  name            TEXT NOT NULL,
  kind            TEXT NOT NULL CHECK (kind IN ('bank', 'cash')),
  opening_balance BIGINT NOT NULL,
  opening_on      DATE NOT NULL,
  version         BIGINT NOT NULL DEFAULT 0,
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ
);

CREATE UNIQUE INDEX accounts_name_key ON finance.accounts (company_id, name) WHERE deleted_at IS NULL;

CREATE TABLE finance.bank_accounts (
  account_id UUID PRIMARY KEY REFERENCES finance.accounts (id) ON DELETE CASCADE,
  bank_code  TEXT NOT NULL,
  branch     TEXT NOT NULL,
  number     TEXT NOT NULL
);

CREATE TABLE finance.categories (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  name       TEXT NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('expense', 'income')),
  system_key TEXT CHECK (system_key IN ('grain_purchase', 'grain_sale', 'freight', 'drying_cleaning_fee')),
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ,
  CONSTRAINT categories_system_kept_check CHECK (system_key IS NULL OR deleted_at IS NULL)
);

CREATE UNIQUE INDEX categories_name_key ON finance.categories (company_id, name) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX categories_system_key ON finance.categories (company_id, system_key) WHERE system_key IS NOT NULL;

CREATE TABLE finance.transactions (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  account_id  UUID NOT NULL REFERENCES finance.accounts (id),
  direction   TEXT NOT NULL CHECK (direction IN ('in', 'out')),
  amount      BIGINT NOT NULL CHECK (amount > 0),
  occurred_on DATE NOT NULL,
  description TEXT NOT NULL,
  origin      TEXT NOT NULL CHECK (origin IN ('manual', 'settlement', 'transfer')),
  origin_id   UUID,
  category_id UUID REFERENCES finance.categories (id),
  created_at  TIMESTAMPTZ NOT NULL,
  deleted_at  TIMESTAMPTZ,
  CONSTRAINT transactions_origin_category_check CHECK (
    (origin = 'manual' AND origin_id IS NULL AND category_id IS NOT NULL)
    OR (origin <> 'manual' AND origin_id IS NOT NULL AND category_id IS NULL)
  )
);

CREATE INDEX transactions_account_idx ON finance.transactions (account_id, occurred_on);
CREATE INDEX transactions_origin_idx ON finance.transactions (origin, origin_id);
CREATE INDEX transactions_company_idx ON finance.transactions (company_id, occurred_on);

CREATE TABLE finance.titles (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('payable', 'receivable')),
  partner_id  UUID NOT NULL,
  description TEXT NOT NULL,
  category_id UUID NOT NULL REFERENCES finance.categories (id),
  origin      TEXT NOT NULL CHECK (origin IN ('manual', 'purchase', 'sale', 'fixation', 'withdrawal', 'freight', 'input_purchase')),
  origin_id   UUID,
  version     BIGINT NOT NULL DEFAULT 0,
  created_at  TIMESTAMPTZ NOT NULL,
  deleted_at  TIMESTAMPTZ,
  CONSTRAINT titles_origin_id_check CHECK ((origin = 'manual') = (origin_id IS NULL))
);

CREATE UNIQUE INDEX titles_origin_key ON finance.titles (origin, origin_id)
  WHERE origin_id IS NOT NULL AND deleted_at IS NULL;
CREATE INDEX titles_company_idx ON finance.titles (company_id, kind);
CREATE INDEX titles_partner_idx ON finance.titles (partner_id);

CREATE TABLE finance.installments (
  title_id UUID NOT NULL REFERENCES finance.titles (id) ON DELETE CASCADE,
  number   SMALLINT NOT NULL CHECK (number > 0),
  due_on   DATE NOT NULL,
  amount   BIGINT NOT NULL CHECK (amount > 0),
  settled  BIGINT NOT NULL CHECK (settled >= 0),
  PRIMARY KEY (title_id, number),
  CONSTRAINT installments_settled_amount_check CHECK (settled <= amount)
);

CREATE INDEX installments_due_idx ON finance.installments (due_on);

CREATE TABLE finance.settlements (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  title_id           UUID NOT NULL REFERENCES finance.titles (id) ON DELETE CASCADE,
  installment_number SMALLINT NOT NULL,
  account_id         UUID NOT NULL REFERENCES finance.accounts (id),
  amount             BIGINT NOT NULL CHECK (amount > 0),
  interest           BIGINT NOT NULL CHECK (interest >= 0),
  discount           BIGINT NOT NULL CHECK (discount >= 0),
  settled_on         DATE NOT NULL,
  created_at         TIMESTAMPTZ NOT NULL,
  deleted_at         TIMESTAMPTZ,
  CONSTRAINT settlements_net_check CHECK (amount + interest - discount > 0)
);

CREATE INDEX settlements_title_idx ON finance.settlements (title_id);
CREATE INDEX settlements_account_idx ON finance.settlements (account_id, settled_on);
CREATE INDEX settlements_company_idx ON finance.settlements (company_id, settled_on);

CREATE TABLE finance.board_prices (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  product_id     UUID NOT NULL,
  effective_at   TIMESTAMPTZ NOT NULL,
  price_per_sack BIGINT NOT NULL CHECK (price_per_sack > 0),
  created_at     TIMESTAMPTZ NOT NULL,
  CONSTRAINT board_prices_effective_key UNIQUE (company_id, product_id, effective_at)
);

CREATE TABLE finance.settings (
  company_id                   UUID PRIMARY KEY,
  withdrawal_markup_per_sack   BIGINT NOT NULL CHECK (withdrawal_markup_per_sack >= 0),
  drying_cleaning_fee_per_sack BIGINT CHECK (drying_cleaning_fee_per_sack >= 0)
);

CREATE TABLE finance.contracts (
  id                UUID PRIMARY KEY,
  company_id        UUID NOT NULL,
  kind              TEXT NOT NULL CHECK (kind IN ('purchase', 'sale')),
  partner_id        UUID NOT NULL,
  product_id        UUID NOT NULL,
  harvest_id        UUID NOT NULL,
  quantity          BIGINT NOT NULL CHECK (quantity > 0),
  pricing           TEXT NOT NULL CHECK (pricing IN ('fixed', 'to_be_fixed')),
  price_per_sack    BIGINT CHECK (price_per_sack > 0),
  premium           BIGINT CHECK (premium >= 0),
  payment_modality  TEXT NOT NULL CHECK (payment_modality IN ('term', 'on_fixation', 'on_delivery')),
  payment_term_days INTEGER CHECK (payment_term_days >= 0),
  payment_due_on    DATE,
  delivery_from     DATE NOT NULL,
  delivery_until    DATE NOT NULL,
  notes             TEXT,
  closed_at         TIMESTAMPTZ,
  version           BIGINT NOT NULL DEFAULT 0,
  created_at        TIMESTAMPTZ NOT NULL,
  deleted_at        TIMESTAMPTZ,
  CONSTRAINT contracts_price_check CHECK ((pricing = 'fixed') = (price_per_sack IS NOT NULL)),
  CONSTRAINT contracts_premium_pricing_check CHECK ((premium IS NOT NULL) = (kind = 'purchase' AND pricing = 'to_be_fixed')),
  CONSTRAINT contracts_on_fixation_check CHECK (payment_modality <> 'on_fixation' OR pricing = 'to_be_fixed'),
  CONSTRAINT contracts_payment_check CHECK (
    (payment_modality = 'term' AND (payment_term_days IS NULL) <> (payment_due_on IS NULL))
    OR (payment_modality = 'on_fixation' AND payment_term_days IS NOT NULL AND payment_due_on IS NULL)
    OR (payment_modality = 'on_delivery' AND payment_term_days IS NULL AND payment_due_on IS NULL)
  ),
  CONSTRAINT contracts_delivery_check CHECK (delivery_until >= delivery_from)
);

CREATE INDEX contracts_company_idx ON finance.contracts (company_id, created_at);

CREATE TABLE finance.fixations (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  contract_id    UUID NOT NULL REFERENCES finance.contracts (id),
  quantity       BIGINT NOT NULL CHECK (quantity > 0),
  price_per_sack BIGINT NOT NULL CHECK (price_per_sack > 0),
  fixed_on       DATE NOT NULL,
  created_at     TIMESTAMPTZ NOT NULL
);

CREATE INDEX fixations_contract_idx ON finance.fixations (contract_id);

CREATE TABLE finance.contract_links (
  id                   UUID PRIMARY KEY,
  company_id           UUID NOT NULL,
  sale_contract_id     UUID NOT NULL REFERENCES finance.contracts (id),
  purchase_contract_id UUID NOT NULL REFERENCES finance.contracts (id),
  quantity             BIGINT NOT NULL CHECK (quantity > 0),
  created_at           TIMESTAMPTZ NOT NULL,
  CONSTRAINT contract_links_pair_key UNIQUE (sale_contract_id, purchase_contract_id)
);

CREATE INDEX contract_links_purchase_idx ON finance.contract_links (purchase_contract_id);

CREATE TABLE finance.purchases (
  id                UUID PRIMARY KEY,
  company_id        UUID NOT NULL,
  producer_id       UUID NOT NULL,
  product_id        UUID NOT NULL,
  quantity          BIGINT NOT NULL CHECK (quantity > 0),
  purchased_on      DATE NOT NULL,
  harvest_id        UUID,
  contract_id       UUID REFERENCES finance.contracts (id),
  status            TEXT NOT NULL CHECK (status IN ('pending', 'priced', 'canceled', 'reverted')),
  stock_movement_id UUID,
  rejection_code    TEXT,
  version           BIGINT NOT NULL DEFAULT 0,
  created_at        TIMESTAMPTZ NOT NULL,
  CONSTRAINT purchases_rejection_check CHECK (rejection_code IS NULL OR status IN ('canceled', 'reverted'))
);

CREATE INDEX purchases_company_idx ON finance.purchases (company_id, purchased_on);
CREATE INDEX purchases_contract_idx ON finance.purchases (contract_id) WHERE contract_id IS NOT NULL;

CREATE TABLE finance.purchase_spot_prices (
  purchase_id    UUID PRIMARY KEY REFERENCES finance.purchases (id) ON DELETE CASCADE,
  board_price_id UUID NOT NULL REFERENCES finance.board_prices (id),
  board_price    BIGINT NOT NULL CHECK (board_price > 0),
  premium        BIGINT NOT NULL CHECK (premium >= 0)
);

CREATE INDEX purchase_spot_prices_board_price_idx ON finance.purchase_spot_prices (board_price_id);

CREATE TABLE finance.purchase_items (
  purchase_id    UUID NOT NULL REFERENCES finance.purchases (id) ON DELETE CASCADE,
  line           SMALLINT NOT NULL CHECK (line > 0),
  quantity       BIGINT NOT NULL CHECK (quantity > 0),
  price_per_sack BIGINT CHECK (price_per_sack > 0),
  board_price_id UUID REFERENCES finance.board_prices (id),
  value          BIGINT,
  PRIMARY KEY (purchase_id, line),
  CONSTRAINT purchase_items_price_check CHECK ((price_per_sack IS NULL) = (value IS NULL)),
  CONSTRAINT purchase_items_board_price_check CHECK (price_per_sack IS NOT NULL OR board_price_id IS NULL)
);

CREATE INDEX purchase_items_board_price_idx ON finance.purchase_items (board_price_id) WHERE board_price_id IS NOT NULL;

CREATE TABLE finance.sales (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  movement_id    UUID NOT NULL,
  movement_kind  TEXT NOT NULL CHECK (movement_kind IN ('exit', 'transfer')),
  ticket_id      UUID,
  buyer_id       UUID,
  product_id     UUID NOT NULL,
  quantity       BIGINT NOT NULL CHECK (quantity > 0),
  sold_on        DATE NOT NULL,
  occurred_at    TIMESTAMPTZ NOT NULL,
  harvest_id     UUID,
  price_per_sack BIGINT CHECK (price_per_sack > 0),
  contract_id    UUID REFERENCES finance.contracts (id),
  status         TEXT NOT NULL CHECK (status IN ('pending', 'priced', 'canceled', 'reverted')),
  version        BIGINT NOT NULL DEFAULT 0,
  created_at     TIMESTAMPTZ NOT NULL,
  CONSTRAINT sales_movement_key UNIQUE (company_id, movement_id),
  CONSTRAINT sales_price_check CHECK (price_per_sack IS NULL OR contract_id IS NULL)
);

CREATE INDEX sales_company_idx ON finance.sales (company_id, sold_on);
CREATE INDEX sales_contract_idx ON finance.sales (contract_id) WHERE contract_id IS NOT NULL;
CREATE INDEX sales_ticket_idx ON finance.sales (ticket_id) WHERE ticket_id IS NOT NULL;

CREATE TABLE finance.sale_items (
  sale_id        UUID NOT NULL REFERENCES finance.sales (id) ON DELETE CASCADE,
  line           SMALLINT NOT NULL CHECK (line > 0),
  quantity       BIGINT NOT NULL CHECK (quantity > 0),
  price_per_sack BIGINT CHECK (price_per_sack > 0),
  fixation_id    UUID REFERENCES finance.fixations (id) ON DELETE SET NULL,
  board_price_id UUID REFERENCES finance.board_prices (id),
  value          BIGINT,
  PRIMARY KEY (sale_id, line),
  CONSTRAINT sale_items_price_check CHECK ((price_per_sack IS NULL) = (value IS NULL)),
  CONSTRAINT sale_items_source_check CHECK (price_per_sack IS NOT NULL OR (fixation_id IS NULL AND board_price_id IS NULL))
);

CREATE INDEX sale_items_fixation_idx ON finance.sale_items (fixation_id) WHERE fixation_id IS NOT NULL;
CREATE INDEX sale_items_board_price_idx ON finance.sale_items (board_price_id) WHERE board_price_id IS NOT NULL;

CREATE TABLE finance.withdrawals (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  movement_id  UUID NOT NULL,
  ticket_id    UUID,
  producer_id  UUID NOT NULL,
  product_id   UUID NOT NULL,
  quantity     BIGINT NOT NULL CHECK (quantity > 0),
  withdrawn_on DATE NOT NULL,
  harvest_id   UUID,
  status       TEXT NOT NULL CHECK (status IN ('pending', 'priced', 'canceled', 'reverted')),
  version      BIGINT NOT NULL DEFAULT 0,
  created_at   TIMESTAMPTZ NOT NULL,
  CONSTRAINT withdrawals_movement_key UNIQUE (company_id, movement_id)
);

CREATE INDEX withdrawals_company_idx ON finance.withdrawals (company_id, withdrawn_on);
CREATE INDEX withdrawals_ticket_idx ON finance.withdrawals (ticket_id) WHERE ticket_id IS NOT NULL;

CREATE TABLE finance.withdrawal_charges (
  withdrawal_id UUID PRIMARY KEY REFERENCES finance.withdrawals (id) ON DELETE CASCADE,
  fee_per_sack  BIGINT NOT NULL CHECK (fee_per_sack >= 0),
  value         BIGINT NOT NULL CHECK (value >= 0)
);

CREATE TABLE finance.input_purchases (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  supplier_id    UUID NOT NULL,
  invoice_number TEXT,
  purchased_on   DATE NOT NULL,
  category_id    UUID NOT NULL REFERENCES finance.categories (id),
  status         TEXT NOT NULL CHECK (status IN ('registered', 'canceled', 'reverted')),
  version        BIGINT NOT NULL DEFAULT 0,
  created_at     TIMESTAMPTZ NOT NULL
);

CREATE INDEX input_purchases_company_idx ON finance.input_purchases (company_id, purchased_on);

CREATE TABLE finance.input_purchase_items (
  input_purchase_id UUID NOT NULL REFERENCES finance.input_purchases (id) ON DELETE CASCADE,
  line              SMALLINT NOT NULL CHECK (line > 0),
  product_id        UUID NOT NULL,
  quantity          BIGINT NOT NULL CHECK (quantity > 0),
  cost              BIGINT NOT NULL CHECK (cost >= 0),
  PRIMARY KEY (input_purchase_id, line)
);

CREATE INDEX input_purchase_items_product_idx ON finance.input_purchase_items (product_id);

CREATE TABLE finance.freights (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  ticket_id      UUID,
  carrier_id     UUID NOT NULL,
  terms          TEXT NOT NULL CHECK (terms IN ('cif', 'fob')),
  company_pays   BOOLEAN NOT NULL,
  informed_value BIGINT CHECK (informed_value >= 0),
  version        BIGINT NOT NULL DEFAULT 0,
  created_at     TIMESTAMPTZ NOT NULL,
  deleted_at     TIMESTAMPTZ,
  CONSTRAINT freights_informed_value_payer_check CHECK (NOT company_pays OR informed_value IS NULL)
);

CREATE INDEX freights_ticket_idx ON finance.freights (ticket_id) WHERE ticket_id IS NOT NULL;
CREATE INDEX freights_company_idx ON finance.freights (company_id, created_at);

CREATE TABLE finance.freight_payments (
  freight_id UUID PRIMARY KEY REFERENCES finance.freights (id) ON DELETE CASCADE,
  method     TEXT NOT NULL CHECK (method IN ('per_km', 'per_ton', 'per_hour', 'fixed')),
  rate       BIGINT NOT NULL CHECK (rate > 0),
  measure    NUMERIC(12, 3) CHECK (measure > 0),
  value      BIGINT NOT NULL CHECK (value > 0),
  due_on     DATE NOT NULL,
  CONSTRAINT freight_payments_measure_method_check CHECK ((method = 'fixed') = (measure IS NULL))
);

CREATE TABLE finance.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
