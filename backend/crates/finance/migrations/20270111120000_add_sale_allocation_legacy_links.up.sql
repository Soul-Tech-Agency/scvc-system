-- ADR 0037 R2 8.1, step 5a (#121, slice 1-0d1): the insert-only link from a whole allocation to the
-- `sale` receivable or commission that was already its money. Only adds; the table starts empty and
-- no row changes. The guard stops the release when a sale and its allocations don't agree.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.sales, finance.sale_allocations, finance.titles, finance.commissions
  IN SHARE ROW EXCLUSIVE MODE;

DO $$
DECLARE
  found BIGINT;
BEGIN
  SELECT count(*) INTO found
  FROM finance.sales s
  LEFT JOIN finance.sale_allocations a
    ON a.sale_id = s.id AND a.ended_at IS NULL AND a.quantity = s.quantity
  WHERE a.contract_id IS DISTINCT FROM s.contract_id;
  IF found > 0 THEN
    RAISE EXCEPTION 'sale_allocation_legacy_links: % sales whose contract is not the one of their whole allocation', found;
  END IF;

  SELECT count(*) INTO found
  FROM finance.sales s
  JOIN finance.sale_allocations a
    ON a.sale_id = s.id AND a.ended_at IS NULL AND a.quantity = s.quantity
  WHERE EXISTS (SELECT 1 FROM finance.titles t
                 WHERE t.origin = 'sale' AND t.origin_id = s.id
                   AND t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL)
    AND EXISTS (SELECT 1 FROM finance.titles t
                 WHERE t.origin = 'sale_allocation' AND t.origin_id = a.id
                   AND t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL);
  IF found > 0 THEN
    RAISE EXCEPTION 'sale_allocation_legacy_links: % whole allocations with receivables under both origins', found;
  END IF;

  SELECT count(*) INTO found
  FROM finance.sales s
  JOIN finance.sale_allocations a
    ON a.sale_id = s.id AND a.ended_at IS NULL AND a.quantity = s.quantity
  WHERE EXISTS (SELECT 1 FROM finance.commissions c
                JOIN finance.brokerages b ON b.id = c.brokerage_id
                 WHERE c.origin = 'sale' AND c.origin_id = s.id AND b.contract_id = a.contract_id
                   AND c.status NOT IN ('canceled', 'reversed'))
    AND EXISTS (SELECT 1 FROM finance.commissions c
                 WHERE c.origin = 'sale_allocation' AND c.origin_id = a.id
                   AND c.status NOT IN ('canceled', 'reversed'));
  IF found > 0 THEN
    RAISE EXCEPTION 'sale_allocation_legacy_links: % whole allocations with commissions under both origins', found;
  END IF;
END $$;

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
CREATE TRIGGER sale_allocation_legacy_links_company
  BEFORE INSERT ON finance.sale_allocation_legacy_links
  FOR EACH ROW WHEN (NEW.commission_id IS NOT NULL)
  EXECUTE FUNCTION finance.check_commission_reversal_company();
