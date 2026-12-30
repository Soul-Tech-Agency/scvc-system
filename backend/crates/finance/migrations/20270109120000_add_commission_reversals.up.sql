-- ADR 0037 R2 12.2, 12.3 and 14.4 (#121), the reading half: a commission's reversal and the part of
-- it already paid to the broker, both insert-only; the commission status `reversed` and the title
-- origin `broker_debit`. Only adds and widens; no row changes and nothing writes them yet.
-- `commissions_origin_active_key` is the rule for one active commission per delivery;
-- `commissions_origin_key` stays until the release that writes the first reversal.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.titles, finance.commissions IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  target RECORD;
  def TEXT;
  live TEXT[];
BEGIN
  FOR target IN
    SELECT * FROM (VALUES
      ('titles', 'titles_origin_check', 'origin', 'broker_debit',
       ARRAY['manual', 'brokerage', 'sale_allocation']),
      ('commissions', 'commissions_status_check', 'status', 'reversed',
       ARRAY['pending', 'earned', 'canceled', 'reverted'])
    ) AS t (rel, name, col, added, known)
  LOOP
    SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
    WHERE conrelid = format('finance.%I', target.rel)::regclass AND contype = 'c'
      AND conname = target.name;
    SELECT array_agg(v[1] ORDER BY n) INTO live
    FROM regexp_matches(def, '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n);
    IF live IS NULL OR NOT live @> target.known THEN
      RAISE EXCEPTION '% is not in a known shape (values %): %', target.name, live, def;
    END IF;
    CONTINUE WHEN target.added = ANY (live);
    EXECUTE format('ALTER TABLE finance.%I RENAME CONSTRAINT %I TO %I',
      target.rel, target.name, target.name || '_old');
    EXECUTE format('ALTER TABLE finance.%I ADD CONSTRAINT %I CHECK (%I IN (%s)) NOT VALID',
      target.rel, target.name, target.col,
      (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
       FROM unnest(live || target.added::text) WITH ORDINALITY AS m (v, n)));
    EXECUTE format('ALTER TABLE finance.%I DROP CONSTRAINT %I', target.rel, target.name || '_old');
  END LOOP;
END $$;

CREATE UNIQUE INDEX commissions_origin_active_key ON finance.commissions (origin, origin_id)
  WHERE status NOT IN ('canceled', 'reversed') AND origin_id IS NOT NULL;

CREATE TABLE finance.commission_reversals (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  commission_id UUID NOT NULL,
  amount        BIGINT NOT NULL,
  reason_code   TEXT NOT NULL,
  reason        TEXT NOT NULL,
  reversed_on   DATE NOT NULL,
  created_by    UUID,
  created_at    TIMESTAMPTZ NOT NULL,
  CONSTRAINT commission_reversals_commission_fkey
    FOREIGN KEY (commission_id) REFERENCES finance.commissions (id),
  CONSTRAINT commission_reversals_commission_key UNIQUE (commission_id),
  CONSTRAINT commission_reversals_id_company_key UNIQUE (id, company_id),
  CONSTRAINT commission_reversals_amount_check CHECK (amount > 0),
  CONSTRAINT commission_reversals_reason_check CHECK (
    reason_code IN ('ticket_reversed', 'allocation_ended', 'sale_canceled', 'buyer_changed',
                    'refund', 'buyer_credit')
    AND length(reason) BETWEEN 1 AND 200)
);

CREATE TABLE finance.broker_debit_proposals (
  id                     UUID PRIMARY KEY,
  company_id             UUID NOT NULL,
  broker_id              UUID NOT NULL,
  brokerage_id           UUID NOT NULL,
  commission_id          UUID NOT NULL,
  commission_reversal_id UUID NOT NULL,
  amount                 BIGINT NOT NULL,
  created_at             TIMESTAMPTZ NOT NULL,
  CONSTRAINT broker_debit_proposals_reversal_fkey
    FOREIGN KEY (commission_reversal_id, company_id)
    REFERENCES finance.commission_reversals (id, company_id),
  CONSTRAINT broker_debit_proposals_commission_fkey
    FOREIGN KEY (commission_id) REFERENCES finance.commissions (id),
  CONSTRAINT broker_debit_proposals_brokerage_fkey
    FOREIGN KEY (brokerage_id) REFERENCES finance.brokerages (id),
  CONSTRAINT broker_debit_proposals_reversal_key UNIQUE (commission_reversal_id),
  CONSTRAINT broker_debit_proposals_id_company_key UNIQUE (id, company_id),
  CONSTRAINT broker_debit_proposals_amount_check CHECK (amount > 0)
);

CREATE FUNCTION finance.guard_commission_reversal()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
BEGIN
  IF TG_OP = 'DELETE' THEN
    IF OLD.company_id::text || ':' || txid_current()::text
       = coalesce(current_setting('finance.purging_company', true), '') THEN
      RETURN OLD;
    END IF;
  END IF;
  RAISE EXCEPTION 'finance.%: % is not allowed', TG_TABLE_NAME, TG_OP
    USING ERRCODE = 'restrict_violation';
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.guard_commission_reversal() FROM PUBLIC;

CREATE TRIGGER commission_reversals_insert_only
  BEFORE UPDATE OR DELETE ON finance.commission_reversals
  FOR EACH ROW EXECUTE FUNCTION finance.guard_commission_reversal();
CREATE TRIGGER commission_reversals_guard_truncate
  BEFORE TRUNCATE ON finance.commission_reversals
  FOR EACH STATEMENT EXECUTE FUNCTION finance.guard_commission_reversal();
CREATE TRIGGER broker_debit_proposals_insert_only
  BEFORE UPDATE OR DELETE ON finance.broker_debit_proposals
  FOR EACH ROW EXECUTE FUNCTION finance.guard_commission_reversal();
CREATE TRIGGER broker_debit_proposals_guard_truncate
  BEFORE TRUNCATE ON finance.broker_debit_proposals
  FOR EACH STATEMENT EXECUTE FUNCTION finance.guard_commission_reversal();

CREATE FUNCTION finance.check_commission_reversal_company()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM finance.commissions c
                  WHERE c.id = NEW.commission_id AND c.company_id = NEW.company_id) THEN
    RAISE EXCEPTION 'finance.%: the commission % is not of the company', TG_TABLE_NAME,
      NEW.commission_id
      USING ERRCODE = 'foreign_key_violation';
  END IF;
  RETURN NEW;
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.check_commission_reversal_company() FROM PUBLIC;

CREATE TRIGGER commission_reversals_company
  BEFORE INSERT ON finance.commission_reversals
  FOR EACH ROW EXECUTE FUNCTION finance.check_commission_reversal_company();

CREATE FUNCTION finance.check_broker_debit_proposal()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM finance.commission_reversals r
                 JOIN finance.commissions c ON c.id = r.commission_id
                 JOIN finance.brokerages b ON b.id = c.brokerage_id
                 WHERE r.id = NEW.commission_reversal_id AND r.company_id = NEW.company_id
                   AND c.id = NEW.commission_id AND c.company_id = NEW.company_id
                   AND b.id = NEW.brokerage_id AND b.company_id = NEW.company_id
                   AND b.broker_id = NEW.broker_id) THEN
    RAISE EXCEPTION 'finance.broker_debit_proposals: the reversal, commission, brokerage and broker of % don''t belong together in the company', NEW.id
      USING ERRCODE = 'foreign_key_violation';
  END IF;
  RETURN NEW;
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.check_broker_debit_proposal() FROM PUBLIC;

CREATE TRIGGER broker_debit_proposals_company
  BEFORE INSERT ON finance.broker_debit_proposals
  FOR EACH ROW EXECUTE FUNCTION finance.check_broker_debit_proposal();

CREATE FUNCTION finance.guard_reversed_commission()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
BEGIN
  IF TG_OP = 'UPDATE' THEN
    IF NEW IS NOT DISTINCT FROM OLD THEN
      RETURN NEW;
    END IF;
  ELSIF OLD.company_id::text || ':' || txid_current()::text
        = coalesce(current_setting('finance.purging_company', true), '') THEN
    RETURN OLD;
  END IF;
  RAISE EXCEPTION 'finance.commissions: % of the reversed commission % is not allowed', TG_OP, OLD.id
    USING ERRCODE = 'restrict_violation';
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.guard_reversed_commission() FROM PUBLIC;

CREATE TRIGGER commissions_reversed_one_way
  BEFORE UPDATE OR DELETE ON finance.commissions
  FOR EACH ROW WHEN (OLD.status = 'reversed') EXECUTE FUNCTION finance.guard_reversed_commission();

CREATE FUNCTION finance.check_commission_reversed()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM finance.commission_reversals r
                  WHERE r.commission_id = NEW.id AND r.company_id = NEW.company_id) THEN
    RAISE EXCEPTION 'finance.commissions: the reversed commission % has no reversal', NEW.id
      USING ERRCODE = 'check_violation';
  END IF;
  RETURN NULL;
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.check_commission_reversed() FROM PUBLIC;

CREATE CONSTRAINT TRIGGER commissions_reversed_has_reversal
  AFTER INSERT OR UPDATE OF status ON finance.commissions
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW WHEN (NEW.status = 'reversed') EXECUTE FUNCTION finance.check_commission_reversed();
