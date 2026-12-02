SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.sale_allocations WHERE ended_at IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.sale_allocations has ended allocations: the history would be lost';
  END IF;
  IF EXISTS (SELECT 1 FROM finance.sale_allocations GROUP BY sale_id HAVING count(*) > 1) THEN
    RAISE EXCEPTION 'finance.sale_allocations has sales with more than one allocation';
  END IF;
  IF EXISTS (SELECT 1 FROM finance.sale_allocations a JOIN finance.sales s ON s.id = a.sale_id
             WHERE a.quantity <> s.quantity OR a.contract_id IS DISTINCT FROM s.contract_id) THEN
    RAISE EXCEPTION 'finance.sale_allocations has allocations that sales.contract_id does not hold';
  END IF;
END $$;

DROP TRIGGER IF EXISTS sale_allocations_within_sale ON finance.sale_allocations;
ALTER TABLE finance.offsets DROP COLUMN IF EXISTS allocation_id;
ALTER TABLE finance.sale_items DROP COLUMN IF EXISTS allocation_id;
DROP TABLE IF EXISTS finance.sale_allocations;

DO $$
DECLARE guard regprocedure := to_regprocedure('finance.check_allocations_within_source()');
BEGIN
  IF guard IS NOT NULL AND NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgfoid = guard) THEN
    DROP FUNCTION finance.check_allocations_within_source();
  END IF;
END $$;

DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_constraint fk
                 JOIN pg_constraint uk ON uk.conindid = fk.conindid AND uk.contype = 'u'
                 WHERE fk.contype = 'f' AND uk.conrelid = 'finance.sales'::regclass
                   AND uk.conname = 'sales_id_company_key') THEN
    ALTER TABLE finance.sales DROP CONSTRAINT IF EXISTS sales_id_company_key;
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint fk
                 JOIN pg_constraint uk ON uk.conindid = fk.conindid AND uk.contype = 'u'
                 WHERE fk.contype = 'f' AND uk.conrelid = 'finance.contracts'::regclass
                   AND uk.conname = 'contracts_id_company_key') THEN
    ALTER TABLE finance.contracts DROP CONSTRAINT IF EXISTS contracts_id_company_key;
  END IF;
END $$;
