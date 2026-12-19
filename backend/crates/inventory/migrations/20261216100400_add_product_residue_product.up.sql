-- ADR 0046 D7.1 with R2.4 and R3.3 (#127), migration M-I4, slice G1: the residue product of a
-- grain and the residue mark. Both columns are new, NULL or false on every existing row; the
-- foreign key is added NOT VALID and then validated.
SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.products
  ADD COLUMN residue_product_id UUID,
  ADD COLUMN is_residue BOOLEAN NOT NULL DEFAULT false,
  ADD CONSTRAINT products_residue_product_check
    CHECK (residue_product_id IS NULL OR residue_product_id <> id),
  ADD CONSTRAINT products_residue_product_fkey FOREIGN KEY (company_id, residue_product_id)
    REFERENCES inventory.products (company_id, id) NOT VALID;

ALTER TABLE inventory.products VALIDATE CONSTRAINT products_residue_product_fkey;
