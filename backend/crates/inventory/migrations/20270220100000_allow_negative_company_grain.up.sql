-- EST-10, approved by the user on 2026-12-30: the company's own stock may go below zero, for grain,
-- and for the residue of the cleaning only once a ticket that recorded it is undone. The check only
-- gets wider and no row changes; the trigger keeps refusing every other product, which a check
-- cannot tell apart.
SET LOCAL lock_timeout = '5s';

LOCK TABLE inventory.stock_balances IN ACCESS EXCLUSIVE MODE;

CREATE FUNCTION inventory.refuse_negative_company_stock() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP = 'UPDATE' AND OLD.owner_id IS NULL AND OLD.company_id = NEW.company_id
     AND OLD.product_id = NEW.product_id AND OLD.quantity <= NEW.quantity THEN
    RETURN NEW;
  END IF;
  IF EXISTS (
       SELECT 1 FROM inventory.products
       WHERE company_id = NEW.company_id AND id = NEW.product_id AND category = 'grain')
     OR EXISTS (
       SELECT 1 FROM inventory.movement_lines l
       JOIN inventory.movements entry ON entry.id = l.movement_id AND entry.origin = 'ticket_residue'
       JOIN inventory.movements undone ON undone.origin = 'reversal' AND undone.origin_id = entry.id
       WHERE l.company_id = NEW.company_id AND l.product_id = NEW.product_id
         AND l.owner_id IS NULL) THEN
    RETURN NEW;
  END IF;
  RAISE EXCEPTION 'the company''s own stock of this product cannot go below zero'
    USING ERRCODE = 'check_violation', CONSTRAINT = 'stock_balances_company_negative_check';
END
$$;

CREATE TRIGGER stock_balances_company_negative_check
  BEFORE INSERT OR UPDATE ON inventory.stock_balances
  FOR EACH ROW WHEN (NEW.owner_id IS NULL AND NEW.quantity < 0)
  EXECUTE FUNCTION inventory.refuse_negative_company_stock();

ALTER TABLE inventory.stock_balances
  DROP CONSTRAINT stock_balances_quantity_check,
  ADD CONSTRAINT stock_balances_quantity_check CHECK (quantity >= 0 OR value = 0) NOT VALID;
