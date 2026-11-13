-- ADR 0025 Delta 3a (#78 S1-A, DBA Alicerce T1-T6, Addendum 2): sharing links between two companies
-- and the accounts each one offers to the other. Additive; no backfill. The offer's target company is
-- computed from the link in the repository (one INSERT ... SELECT ... FOR SHARE OF l), never from input.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.accounts ADD CONSTRAINT accounts_id_company_key UNIQUE (id, company_id);

CREATE TABLE finance.sharing_links (
  id              UUID PRIMARY KEY,
  low_company_id  UUID NOT NULL,
  high_company_id UUID NOT NULL,
  created_by      UUID NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  removed_at      TIMESTAMPTZ,
  removed_by      UUID,
  CONSTRAINT sharing_links_pair    CHECK (low_company_id < high_company_id),
  CONSTRAINT sharing_links_removed CHECK ((removed_at IS NULL) = (removed_by IS NULL))
);
CREATE UNIQUE INDEX sharing_links_live_uq ON finance.sharing_links (low_company_id, high_company_id) WHERE removed_at IS NULL;
CREATE INDEX sharing_links_high_idx ON finance.sharing_links (high_company_id) WHERE removed_at IS NULL;

CREATE TABLE finance.account_offers (
  id                    UUID PRIMARY KEY,
  link_id               UUID NOT NULL REFERENCES finance.sharing_links (id) ON DELETE CASCADE,
  account_id            UUID NOT NULL,
  account_company_id    UUID NOT NULL,
  offered_to_company_id UUID NOT NULL,
  created_by            UUID NOT NULL,
  created_at            TIMESTAMPTZ NOT NULL,
  withdrawn_at          TIMESTAMPTZ,
  withdrawn_by          UUID,
  CONSTRAINT account_offers_account   FOREIGN KEY (account_id, account_company_id)
                                       REFERENCES finance.accounts (id, company_id),
  CONSTRAINT account_offers_other     CHECK (account_company_id <> offered_to_company_id),
  CONSTRAINT account_offers_withdrawn CHECK ((withdrawn_at IS NULL) = (withdrawn_by IS NULL))
);
CREATE UNIQUE INDEX account_offers_live_uq ON finance.account_offers (account_id, offered_to_company_id) WHERE withdrawn_at IS NULL;
CREATE INDEX account_offers_to_idx    ON finance.account_offers (offered_to_company_id) WHERE withdrawn_at IS NULL;
CREATE INDEX account_offers_link_idx  ON finance.account_offers (link_id);
CREATE INDEX account_offers_ever_idx  ON finance.account_offers (account_id, offered_to_company_id);
