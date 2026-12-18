SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.products
  DROP CONSTRAINT IF EXISTS products_residue_product_fkey,
  DROP CONSTRAINT IF EXISTS products_residue_product_check,
  DROP COLUMN IF EXISTS is_residue,
  DROP COLUMN IF EXISTS residue_product_id;
