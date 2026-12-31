SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM fiscal.invoices WHERE recorded_month IS NOT NULL) THEN
    RAISE EXCEPTION 'fiscal.invoices has late notes; reverting would lose their remark';
  END IF;
END $$;

ALTER TABLE fiscal.invoices DROP COLUMN recorded_month, DROP COLUMN late_remark;
