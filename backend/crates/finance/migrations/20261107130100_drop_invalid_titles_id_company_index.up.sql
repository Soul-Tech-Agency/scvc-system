-- no-transaction
-- ADR 0020 D4-3 L2: removes an invalid leftover of an interrupted build before 20261107130200.
DROP INDEX CONCURRENTLY IF EXISTS finance.titles_id_company_key;
