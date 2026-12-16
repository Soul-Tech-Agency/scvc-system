-- ADR 0049 D16.2 (user decision D-43b, 2026-12-16): a unit per discount kind
-- and per scale discount code ("Leitura 18,5%"), always read as it is now.
-- Additive only: a nullable column with no default, so every existing row
-- reads NULL; its CHECK is added validated in the same ALTER (DBA U1): the
-- column is new and NULL everywhere, and the table is small.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.discount_aliases
  ADD COLUMN unit TEXT,
  ADD CONSTRAINT discount_aliases_unit_check
    CHECK (unit IS NULL OR (char_length(unit) BETWEEN 1 AND 10));
