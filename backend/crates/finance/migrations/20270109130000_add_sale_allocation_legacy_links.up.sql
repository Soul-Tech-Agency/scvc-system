-- ADR 0037 R2 8.1, step 5a (#121, slice 1-0d1): the insert-only link from a whole allocation to the
-- `sale` receivable or commission that was already its money. Only adds; the table starts empty,
-- no row changes and nothing writes it yet.
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.sale_allocation_legacy_links (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  allocation_id UUID NOT NULL,
  sale_id       UUID NOT NULL,
  title_id      UUID,
  commission_id UUID,
  created_at    TIMESTAMPTZ NOT NULL,
  CONSTRAINT sale_allocation_legacy_links_allocation_fkey FOREIGN KEY (allocation_id, sale_id)
    REFERENCES finance.sale_allocations (id, sale_id),
  CONSTRAINT sale_allocation_legacy_links_sale_fkey FOREIGN KEY (sale_id, company_id)
    REFERENCES finance.sales (id, company_id),
  CONSTRAINT sale_allocation_legacy_links_title_fkey FOREIGN KEY (title_id, company_id)
    REFERENCES finance.titles (id, company_id),
  CONSTRAINT sale_allocation_legacy_links_commission_fkey FOREIGN KEY (commission_id)
    REFERENCES finance.commissions (id),
  CONSTRAINT sale_allocation_legacy_links_one_check
    CHECK ((title_id IS NULL) <> (commission_id IS NULL))
);

CREATE UNIQUE INDEX sale_allocation_legacy_links_title_key
  ON finance.sale_allocation_legacy_links (title_id) WHERE title_id IS NOT NULL;
CREATE UNIQUE INDEX sale_allocation_legacy_links_commission_key
  ON finance.sale_allocation_legacy_links (commission_id) WHERE commission_id IS NOT NULL;
CREATE INDEX sale_allocation_legacy_links_allocation_idx
  ON finance.sale_allocation_legacy_links (allocation_id);

CREATE TRIGGER sale_allocation_legacy_links_insert_only
  BEFORE UPDATE OR DELETE ON finance.sale_allocation_legacy_links
  FOR EACH ROW EXECUTE FUNCTION finance.guard_commission_reversal();
CREATE TRIGGER sale_allocation_legacy_links_guard_truncate
  BEFORE TRUNCATE ON finance.sale_allocation_legacy_links
  FOR EACH STATEMENT EXECUTE FUNCTION finance.guard_commission_reversal();

CREATE FUNCTION finance.check_sale_allocation_legacy_link()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
BEGIN
  IF NEW.title_id IS NOT NULL
     AND NOT EXISTS (SELECT 1 FROM finance.titles t
                      WHERE t.id = NEW.title_id AND t.company_id = NEW.company_id
                        AND t.origin = 'sale' AND t.origin_id = NEW.sale_id) THEN
    RAISE EXCEPTION 'finance.%: the title % is not of the sale %', TG_TABLE_NAME, NEW.title_id,
      NEW.sale_id
      USING ERRCODE = 'foreign_key_violation';
  END IF;
  IF NEW.commission_id IS NOT NULL
     AND NOT EXISTS (SELECT 1 FROM finance.commissions c
                      WHERE c.id = NEW.commission_id AND c.company_id = NEW.company_id
                        AND c.origin = 'sale' AND c.origin_id = NEW.sale_id) THEN
    RAISE EXCEPTION 'finance.%: the commission % is not of the sale %', TG_TABLE_NAME,
      NEW.commission_id, NEW.sale_id
      USING ERRCODE = 'foreign_key_violation';
  END IF;
  RETURN NEW;
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.check_sale_allocation_legacy_link() FROM PUBLIC;

CREATE TRIGGER sale_allocation_legacy_links_of_the_sale
  BEFORE INSERT ON finance.sale_allocation_legacy_links
  FOR EACH ROW EXECUTE FUNCTION finance.check_sale_allocation_legacy_link();
