SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.sale_allocation_legacy_links IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.sale_allocation_legacy_links) THEN
    RAISE EXCEPTION 'finance.sale_allocation_legacy_links has links: this migration does not go back';
  END IF;
END $$;

DROP TABLE finance.sale_allocation_legacy_links;
DROP FUNCTION finance.check_sale_allocation_legacy_link();
