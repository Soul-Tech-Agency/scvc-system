-- no-transaction
-- ADR 0020 D3-1 / D4-3: CONCURRENTLY must be the only statement, so no lock_timeout here.
-- Recovery: an interrupted build leaves the index invalid and IF NOT EXISTS then skips it;
-- drop it with DROP INDEX CONCURRENTLY finance.titles_id_company_key and run this again
-- (20261107130100 does that drop on the first run; 20261107130300 refuses an invalid index).
CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS titles_id_company_key ON finance.titles (id, company_id);
