SET LOCAL lock_timeout = '5s';

LOCK TABLE inventory.stock_balances IN ACCESS EXCLUSIVE MODE;

CREATE FUNCTION inventory.stock_balances_quantity_guard() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM inventory.products p
    WHERE p.company_id = NEW.company_id AND p.id = NEW.product_id AND p.category = 'grain'
  ) THEN
    RAISE EXCEPTION 'stock balance below zero for a product outside grain'
      USING ERRCODE = 'check_violation',
            CONSTRAINT = 'stock_balances_quantity_check',
            SCHEMA = 'inventory',
            TABLE = 'stock_balances';
  END IF;
  RETURN NEW;
END
$$;

CREATE TRIGGER stock_balances_quantity_guard
BEFORE INSERT OR UPDATE ON inventory.stock_balances
FOR EACH ROW
WHEN (NEW.quantity < 0)
EXECUTE FUNCTION inventory.stock_balances_quantity_guard();

ALTER TABLE inventory.stock_balances DROP CONSTRAINT stock_balances_quantity_check;
