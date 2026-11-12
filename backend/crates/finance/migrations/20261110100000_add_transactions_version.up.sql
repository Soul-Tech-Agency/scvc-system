-- ADR 0022 Decision 4 (DBA review C1): the concurrency token of a lançamento, so a correction
-- (PATCH /transactions/{id}) or a remove made against a stale read answers 409 instead of
-- overwriting another write. Additive: a constant default is a catalog-only change on
-- PostgreSQL 11+, with no rewrite, no index and no backfill. The lock wait is bounded so the
-- ACCESS EXCLUSIVE request never queues every reader behind a long transaction; the deploy
-- retries on 55P03.
SET LOCAL lock_timeout = '3s';

ALTER TABLE finance.transactions ADD COLUMN version BIGINT NOT NULL DEFAULT 0;
