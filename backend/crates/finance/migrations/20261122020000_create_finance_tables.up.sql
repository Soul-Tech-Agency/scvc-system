SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.accounts (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  name            TEXT NOT NULL,
  kind            TEXT NOT NULL,
  opening_balance BIGINT NOT NULL,
  opening_on      DATE NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ,
  CONSTRAINT accounts_kind_check CHECK (kind IN ('bank', 'cash')),
  CONSTRAINT accounts_company_id_key UNIQUE (company_id, id)
);

CREATE UNIQUE INDEX accounts_company_name_key ON finance.accounts (company_id, name) WHERE deleted_at IS NULL;

CREATE TABLE finance.bank_accounts (
  account_id UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  bank_code  TEXT NOT NULL,
  branch     TEXT NOT NULL,
  number     TEXT NOT NULL,
  CONSTRAINT bank_accounts_account_fkey FOREIGN KEY (company_id, account_id) REFERENCES finance.accounts (company_id, id) ON DELETE CASCADE
);

CREATE TABLE finance.categories (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  name       TEXT NOT NULL,
  kind       TEXT NOT NULL,
  system_key TEXT,
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ,
  CONSTRAINT categories_kind_check CHECK (kind IN ('expense', 'income')),
  CONSTRAINT categories_system_key_check CHECK (
    system_key IS NULL
    OR (system_key IN ('grain_purchase', 'freight') AND kind = 'expense')
    OR (system_key IN ('grain_sale', 'drying_cleaning_fee') AND kind = 'income')
  ),
  CONSTRAINT categories_system_not_removed_check CHECK (system_key IS NULL OR deleted_at IS NULL),
  CONSTRAINT categories_company_id_key UNIQUE (company_id, id)
);

CREATE UNIQUE INDEX categories_company_name_key ON finance.categories (company_id, name) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX categories_company_system_key ON finance.categories (company_id, system_key) WHERE system_key IS NOT NULL;

CREATE TABLE finance.transactions (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  account_id  UUID NOT NULL,
  direction   TEXT NOT NULL,
  amount      BIGINT NOT NULL,
  occurred_on DATE NOT NULL,
  description TEXT NOT NULL,
  origin      TEXT NOT NULL,
  origin_id   UUID,
  category_id UUID,
  created_at  TIMESTAMPTZ NOT NULL,
  deleted_at  TIMESTAMPTZ,
  CONSTRAINT transactions_direction_check CHECK (direction IN ('in', 'out')),
  CONSTRAINT transactions_amount_check CHECK (amount > 0),
  CONSTRAINT transactions_origin_check CHECK (
    (origin = 'manual' AND origin_id IS NULL AND category_id IS NOT NULL)
    OR (origin IN ('settlement', 'transfer') AND origin_id IS NOT NULL AND category_id IS NULL)
  ),
  CONSTRAINT transactions_account_fkey FOREIGN KEY (company_id, account_id) REFERENCES finance.accounts (company_id, id),
  CONSTRAINT transactions_category_fkey FOREIGN KEY (company_id, category_id) REFERENCES finance.categories (company_id, id)
);

CREATE INDEX transactions_company_occurred_idx ON finance.transactions (company_id, occurred_on DESC, created_at DESC, id DESC);
CREATE INDEX transactions_balance_idx ON finance.transactions (account_id) INCLUDE (direction, amount) WHERE deleted_at IS NULL;
CREATE INDEX transactions_origin_idx ON finance.transactions (origin, origin_id);
CREATE INDEX transactions_category_idx ON finance.transactions (category_id) WHERE category_id IS NOT NULL;

CREATE TABLE finance.titles (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  kind        TEXT NOT NULL,
  partner_id  UUID NOT NULL,
  description TEXT NOT NULL,
  category_id UUID NOT NULL,
  origin      TEXT NOT NULL,
  origin_id   UUID,
  next_due_on DATE,
  version     BIGINT NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  deleted_at  TIMESTAMPTZ,
  CONSTRAINT titles_kind_check CHECK (kind IN ('payable', 'receivable')),
  CONSTRAINT titles_origin_check CHECK (
    (origin = 'manual' AND origin_id IS NULL)
    OR (origin IN ('purchase', 'sale', 'fixation', 'withdrawal', 'freight', 'input_purchase') AND origin_id IS NOT NULL)
  ),
  CONSTRAINT titles_company_id_key UNIQUE (company_id, id),
  CONSTRAINT titles_category_fkey FOREIGN KEY (company_id, category_id) REFERENCES finance.categories (company_id, id)
);

CREATE UNIQUE INDEX titles_origin_key ON finance.titles (origin, origin_id) WHERE origin_id IS NOT NULL AND deleted_at IS NULL;
CREATE INDEX titles_company_next_due_idx ON finance.titles (company_id, next_due_on, id);
CREATE INDEX titles_company_partner_idx ON finance.titles (company_id, partner_id);
CREATE INDEX titles_category_idx ON finance.titles (category_id);

CREATE TABLE finance.installments (
  title_id   UUID NOT NULL,
  number     SMALLINT NOT NULL,
  company_id UUID NOT NULL,
  due_on     DATE NOT NULL,
  amount     BIGINT NOT NULL,
  settled    BIGINT NOT NULL DEFAULT 0,
  PRIMARY KEY (title_id, number),
  CONSTRAINT installments_number_check CHECK (number >= 1),
  CONSTRAINT installments_amount_check CHECK (amount > 0),
  CONSTRAINT installments_settled_check CHECK (settled BETWEEN 0 AND amount),
  CONSTRAINT installments_title_fkey FOREIGN KEY (company_id, title_id) REFERENCES finance.titles (company_id, id) ON DELETE CASCADE
);

CREATE INDEX installments_company_due_idx ON finance.installments (company_id, due_on);

CREATE TABLE finance.settlements (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  title_id           UUID NOT NULL,
  installment_number SMALLINT NOT NULL,
  account_id         UUID NOT NULL,
  amount             BIGINT NOT NULL,
  interest           BIGINT NOT NULL,
  discount           BIGINT NOT NULL,
  settled_on         DATE NOT NULL,
  created_at         TIMESTAMPTZ NOT NULL,
  deleted_at         TIMESTAMPTZ,
  CONSTRAINT settlements_amount_check CHECK (amount > 0),
  CONSTRAINT settlements_interest_check CHECK (interest >= 0),
  CONSTRAINT settlements_discount_check CHECK (discount >= 0),
  CONSTRAINT settlements_total_check CHECK (amount + interest - discount > 0),
  CONSTRAINT settlements_company_id_key UNIQUE (company_id, id),
  CONSTRAINT settlements_title_fkey FOREIGN KEY (company_id, title_id) REFERENCES finance.titles (company_id, id) ON DELETE CASCADE,
  CONSTRAINT settlements_account_fkey FOREIGN KEY (company_id, account_id) REFERENCES finance.accounts (company_id, id)
);

CREATE INDEX settlements_company_settled_idx ON finance.settlements (company_id, settled_on DESC, id DESC);
CREATE INDEX settlements_title_idx ON finance.settlements (title_id);
CREATE INDEX settlements_account_idx ON finance.settlements (account_id);

CREATE TABLE finance.contracts (
  id                UUID PRIMARY KEY,
  company_id        UUID NOT NULL,
  kind              TEXT NOT NULL,
  partner_id        UUID NOT NULL,
  product_id        UUID NOT NULL,
  harvest_id        UUID NOT NULL,
  quantity          BIGINT NOT NULL,
  pricing           TEXT NOT NULL,
  price_per_sack    BIGINT,
  premium           BIGINT,
  payment_modality  TEXT NOT NULL,
  payment_term_days INT,
  payment_due_on    DATE,
  delivery_from     DATE NOT NULL,
  delivery_until    DATE NOT NULL,
  notes             TEXT,
  closed_at         TIMESTAMPTZ,
  created_at        TIMESTAMPTZ NOT NULL,
  deleted_at        TIMESTAMPTZ,
  CONSTRAINT contracts_kind_check CHECK (kind IN ('purchase', 'sale')),
  CONSTRAINT contracts_quantity_check CHECK (quantity > 0),
  CONSTRAINT contracts_pricing_check CHECK (
    (pricing = 'fixed' AND price_per_sack IS NOT NULL AND price_per_sack > 0 AND premium IS NULL)
    OR (pricing = 'to_be_fixed' AND price_per_sack IS NULL
        AND ((kind = 'purchase' AND premium IS NOT NULL AND premium >= 0) OR (kind = 'sale' AND premium IS NULL)))
  ),
  CONSTRAINT contracts_payment_modality_check CHECK (
    payment_modality IN ('term', 'on_fixation', 'on_delivery')
    AND (payment_modality <> 'on_fixation' OR pricing = 'to_be_fixed')
  ),
  CONSTRAINT contracts_payment_term_check CHECK (
    (payment_modality = 'term' AND ((payment_term_days IS NULL) <> (payment_due_on IS NULL)))
    OR (payment_modality = 'on_fixation' AND payment_term_days IS NOT NULL AND payment_due_on IS NULL)
    OR (payment_modality = 'on_delivery' AND payment_term_days IS NULL AND payment_due_on IS NULL)
  ),
  CONSTRAINT contracts_payment_term_days_check CHECK (payment_term_days IS NULL OR payment_term_days >= 0),
  CONSTRAINT contracts_delivery_check CHECK (delivery_until >= delivery_from),
  CONSTRAINT contracts_company_id_key UNIQUE (company_id, id)
);

CREATE INDEX contracts_company_created_idx ON finance.contracts (company_id, created_at DESC, id DESC);
CREATE INDEX contracts_company_partner_idx ON finance.contracts (company_id, partner_id);

CREATE TABLE finance.fixations (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  contract_id    UUID NOT NULL,
  quantity       BIGINT NOT NULL,
  price_per_sack BIGINT NOT NULL,
  fixed_on       DATE NOT NULL,
  created_at     TIMESTAMPTZ NOT NULL,
  CONSTRAINT fixations_quantity_check CHECK (quantity > 0),
  CONSTRAINT fixations_price_check CHECK (price_per_sack > 0),
  CONSTRAINT fixations_company_id_key UNIQUE (company_id, id),
  CONSTRAINT fixations_contract_fkey FOREIGN KEY (company_id, contract_id) REFERENCES finance.contracts (company_id, id)
);

CREATE INDEX fixations_contract_idx ON finance.fixations (contract_id, fixed_on, id);

CREATE TABLE finance.contract_links (
  id                   UUID PRIMARY KEY,
  company_id           UUID NOT NULL,
  sale_contract_id     UUID NOT NULL,
  purchase_contract_id UUID NOT NULL,
  quantity             BIGINT NOT NULL,
  created_at           TIMESTAMPTZ NOT NULL,
  CONSTRAINT contract_links_quantity_check CHECK (quantity > 0),
  CONSTRAINT contract_links_pair_key UNIQUE (sale_contract_id, purchase_contract_id),
  CONSTRAINT contract_links_sale_contract_fkey FOREIGN KEY (company_id, sale_contract_id) REFERENCES finance.contracts (company_id, id),
  CONSTRAINT contract_links_purchase_contract_fkey FOREIGN KEY (company_id, purchase_contract_id) REFERENCES finance.contracts (company_id, id)
);

CREATE INDEX contract_links_purchase_contract_idx ON finance.contract_links (purchase_contract_id);

CREATE TABLE finance.board_prices (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  product_id     UUID NOT NULL,
  effective_at   TIMESTAMPTZ NOT NULL,
  price_per_sack BIGINT NOT NULL,
  created_at     TIMESTAMPTZ NOT NULL,
  CONSTRAINT board_prices_price_check CHECK (price_per_sack > 0),
  CONSTRAINT board_prices_effective_key UNIQUE (company_id, product_id, effective_at),
  CONSTRAINT board_prices_company_id_key UNIQUE (company_id, id)
);

CREATE INDEX board_prices_company_effective_idx ON finance.board_prices (company_id, effective_at DESC, id DESC);

CREATE TABLE finance.settings (
  company_id                   UUID PRIMARY KEY,
  withdrawal_markup_per_sack   BIGINT NOT NULL DEFAULT 1000,
  drying_cleaning_fee_per_sack BIGINT,
  CONSTRAINT settings_markup_check CHECK (withdrawal_markup_per_sack >= 0),
  CONSTRAINT settings_fee_check CHECK (drying_cleaning_fee_per_sack IS NULL OR drying_cleaning_fee_per_sack >= 0)
);

CREATE TABLE finance.purchases (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  producer_id  UUID NOT NULL,
  product_id   UUID NOT NULL,
  quantity     BIGINT NOT NULL,
  purchased_on DATE NOT NULL,
  harvest_id   UUID,
  contract_id  UUID,
  status       TEXT NOT NULL,
  created_at   TIMESTAMPTZ NOT NULL,
  CONSTRAINT purchases_quantity_check CHECK (quantity > 0),
  CONSTRAINT purchases_status_check CHECK (status IN ('pending', 'priced', 'canceled', 'reverted')),
  CONSTRAINT purchases_company_id_key UNIQUE (company_id, id),
  CONSTRAINT purchases_contract_fkey FOREIGN KEY (company_id, contract_id) REFERENCES finance.contracts (company_id, id)
);

CREATE INDEX purchases_company_purchased_idx ON finance.purchases (company_id, purchased_on DESC, id DESC);
CREATE INDEX purchases_company_producer_idx ON finance.purchases (company_id, producer_id);
CREATE INDEX purchases_contract_idx ON finance.purchases (contract_id) WHERE contract_id IS NOT NULL;

CREATE TABLE finance.purchase_spot_prices (
  purchase_id    UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  board_price_id UUID NOT NULL,
  board_price    BIGINT NOT NULL,
  premium        BIGINT NOT NULL,
  CONSTRAINT purchase_spot_prices_board_price_check CHECK (board_price > 0),
  CONSTRAINT purchase_spot_prices_premium_check CHECK (premium >= 0),
  CONSTRAINT purchase_spot_prices_purchase_fkey FOREIGN KEY (company_id, purchase_id) REFERENCES finance.purchases (company_id, id) ON DELETE CASCADE,
  CONSTRAINT purchase_spot_prices_board_price_fkey FOREIGN KEY (company_id, board_price_id) REFERENCES finance.board_prices (company_id, id)
);

CREATE INDEX purchase_spot_prices_board_price_idx ON finance.purchase_spot_prices (board_price_id);

CREATE TABLE finance.purchase_items (
  purchase_id    UUID NOT NULL,
  line           SMALLINT NOT NULL,
  company_id     UUID NOT NULL,
  quantity       BIGINT NOT NULL,
  price_per_sack BIGINT,
  board_price_id UUID,
  value          BIGINT,
  PRIMARY KEY (purchase_id, line),
  CONSTRAINT purchase_items_quantity_check CHECK (quantity > 0),
  CONSTRAINT purchase_items_price_check CHECK (
    (price_per_sack IS NULL AND value IS NULL AND board_price_id IS NULL)
    OR (price_per_sack IS NOT NULL AND price_per_sack > 0 AND value IS NOT NULL AND value >= 0)
  ),
  CONSTRAINT purchase_items_purchase_fkey FOREIGN KEY (company_id, purchase_id) REFERENCES finance.purchases (company_id, id) ON DELETE CASCADE,
  CONSTRAINT purchase_items_board_price_fkey FOREIGN KEY (company_id, board_price_id) REFERENCES finance.board_prices (company_id, id)
);

CREATE INDEX purchase_items_board_price_idx ON finance.purchase_items (board_price_id) WHERE board_price_id IS NOT NULL;

CREATE TABLE finance.sales (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  movement_id    UUID NOT NULL,
  source         TEXT NOT NULL,
  ticket_id      UUID,
  buyer_id       UUID,
  product_id     UUID NOT NULL,
  quantity       BIGINT NOT NULL,
  sold_on        DATE NOT NULL,
  occurred_at    TIMESTAMPTZ NOT NULL,
  harvest_id     UUID,
  price_per_sack BIGINT,
  contract_id    UUID,
  status         TEXT NOT NULL,
  created_at     TIMESTAMPTZ NOT NULL,
  CONSTRAINT sales_source_check CHECK (source IN ('exit', 'transfer')),
  CONSTRAINT sales_quantity_check CHECK (quantity > 0),
  CONSTRAINT sales_price_check CHECK (price_per_sack IS NULL OR (price_per_sack > 0 AND contract_id IS NULL)),
  CONSTRAINT sales_status_check CHECK (status IN ('pending', 'priced', 'canceled', 'reverted')),
  CONSTRAINT sales_movement_key UNIQUE (movement_id),
  CONSTRAINT sales_company_id_key UNIQUE (company_id, id),
  CONSTRAINT sales_contract_fkey FOREIGN KEY (company_id, contract_id) REFERENCES finance.contracts (company_id, id)
);

CREATE INDEX sales_company_sold_idx ON finance.sales (company_id, sold_on DESC, id DESC);
CREATE INDEX sales_company_buyer_idx ON finance.sales (company_id, buyer_id);
CREATE INDEX sales_waiting_board_idx ON finance.sales (company_id, product_id, occurred_at) WHERE status = 'pending' AND source = 'transfer';
CREATE INDEX sales_contract_idx ON finance.sales (contract_id) WHERE contract_id IS NOT NULL;

CREATE TABLE finance.sale_items (
  sale_id        UUID NOT NULL,
  line           SMALLINT NOT NULL,
  company_id     UUID NOT NULL,
  quantity       BIGINT NOT NULL,
  price_per_sack BIGINT,
  fixation_id    UUID,
  board_price_id UUID,
  value          BIGINT,
  PRIMARY KEY (sale_id, line),
  CONSTRAINT sale_items_quantity_check CHECK (quantity > 0),
  CONSTRAINT sale_items_price_check CHECK (
    (price_per_sack IS NULL AND value IS NULL AND fixation_id IS NULL AND board_price_id IS NULL)
    OR (price_per_sack IS NOT NULL AND price_per_sack > 0 AND value IS NOT NULL AND value >= 0)
  ),
  CONSTRAINT sale_items_sale_fkey FOREIGN KEY (company_id, sale_id) REFERENCES finance.sales (company_id, id) ON DELETE CASCADE,
  CONSTRAINT sale_items_fixation_fkey FOREIGN KEY (company_id, fixation_id) REFERENCES finance.fixations (company_id, id),
  CONSTRAINT sale_items_board_price_fkey FOREIGN KEY (company_id, board_price_id) REFERENCES finance.board_prices (company_id, id)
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
  quantity     BIGINT NOT NULL,
  withdrawn_on DATE NOT NULL,
  harvest_id   UUID,
  status       TEXT NOT NULL,
  created_at   TIMESTAMPTZ NOT NULL,
  CONSTRAINT withdrawals_quantity_check CHECK (quantity > 0),
  CONSTRAINT withdrawals_status_check CHECK (status IN ('pending', 'priced', 'canceled', 'reverted')),
  CONSTRAINT withdrawals_movement_key UNIQUE (movement_id),
  CONSTRAINT withdrawals_company_id_key UNIQUE (company_id, id)
);

CREATE INDEX withdrawals_company_withdrawn_idx ON finance.withdrawals (company_id, withdrawn_on DESC, id DESC);
CREATE INDEX withdrawals_company_producer_idx ON finance.withdrawals (company_id, producer_id);
CREATE INDEX withdrawals_pending_idx ON finance.withdrawals (company_id) WHERE status = 'pending';

CREATE TABLE finance.withdrawal_charges (
  withdrawal_id UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  fee_per_sack  BIGINT NOT NULL,
  value         BIGINT NOT NULL,
  CONSTRAINT withdrawal_charges_fee_check CHECK (fee_per_sack >= 0),
  CONSTRAINT withdrawal_charges_value_check CHECK (value >= 0),
  CONSTRAINT withdrawal_charges_withdrawal_fkey FOREIGN KEY (company_id, withdrawal_id) REFERENCES finance.withdrawals (company_id, id) ON DELETE CASCADE
);

CREATE TABLE finance.input_purchases (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  supplier_id    UUID NOT NULL,
  invoice_number TEXT,
  purchased_on   DATE NOT NULL,
  category_id    UUID NOT NULL,
  status         TEXT NOT NULL,
  created_at     TIMESTAMPTZ NOT NULL,
  CONSTRAINT input_purchases_status_check CHECK (status IN ('registered', 'canceled', 'reverted')),
  CONSTRAINT input_purchases_company_id_key UNIQUE (company_id, id),
  CONSTRAINT input_purchases_category_fkey FOREIGN KEY (company_id, category_id) REFERENCES finance.categories (company_id, id)
);

CREATE INDEX input_purchases_company_purchased_idx ON finance.input_purchases (company_id, purchased_on DESC, id DESC);
CREATE INDEX input_purchases_company_supplier_idx ON finance.input_purchases (company_id, supplier_id);

CREATE TABLE finance.input_purchase_items (
  input_purchase_id UUID NOT NULL,
  line              SMALLINT NOT NULL,
  company_id        UUID NOT NULL,
  product_id        UUID NOT NULL,
  quantity          BIGINT NOT NULL,
  cost              BIGINT NOT NULL,
  PRIMARY KEY (input_purchase_id, line),
  CONSTRAINT input_purchase_items_quantity_check CHECK (quantity > 0),
  CONSTRAINT input_purchase_items_cost_check CHECK (cost >= 0),
  CONSTRAINT input_purchase_items_input_purchase_fkey FOREIGN KEY (company_id, input_purchase_id) REFERENCES finance.input_purchases (company_id, id) ON DELETE CASCADE
);

CREATE INDEX input_purchase_items_product_idx ON finance.input_purchase_items (company_id, product_id);

CREATE TABLE finance.freights (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  ticket_id      UUID,
  carrier_id     UUID NOT NULL,
  terms          TEXT NOT NULL,
  company_pays   BOOLEAN NOT NULL,
  informed_value BIGINT,
  created_at     TIMESTAMPTZ NOT NULL,
  deleted_at     TIMESTAMPTZ,
  CONSTRAINT freights_terms_check CHECK (terms IN ('cif', 'fob')),
  CONSTRAINT freights_informed_value_check CHECK (informed_value IS NULL OR (NOT company_pays AND informed_value >= 0)),
  CONSTRAINT freights_company_id_key UNIQUE (company_id, id)
);

CREATE INDEX freights_company_created_idx ON finance.freights (company_id, created_at DESC, id DESC);
CREATE INDEX freights_company_ticket_idx ON finance.freights (company_id, ticket_id);
CREATE INDEX freights_company_carrier_idx ON finance.freights (company_id, carrier_id);

CREATE TABLE finance.freight_payments (
  freight_id UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  method     TEXT NOT NULL,
  rate       BIGINT NOT NULL,
  measure    NUMERIC(12,3),
  value      BIGINT NOT NULL,
  due_on     DATE NOT NULL,
  CONSTRAINT freight_payments_method_check CHECK (method IN ('per_km', 'per_ton', 'per_hour', 'fixed')),
  CONSTRAINT freight_payments_measure_check CHECK ((method = 'fixed') = (measure IS NULL) AND (measure IS NULL OR measure > 0)),
  CONSTRAINT freight_payments_rate_check CHECK (rate > 0),
  CONSTRAINT freight_payments_value_check CHECK (value > 0),
  CONSTRAINT freight_payments_freight_fkey FOREIGN KEY (company_id, freight_id) REFERENCES finance.freights (company_id, id) ON DELETE CASCADE
);

CREATE TABLE finance.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
