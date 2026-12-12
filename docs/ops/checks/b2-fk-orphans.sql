-- B2 foreign key check (ADR 0037 B2, migration 20261211120000_add_offsets_sale_company_fkey):
-- would finance.offsets (sale_id, company_id) -> finance.sales (id, company_id) validate today?
--
-- Read-only: one BEGIN READ ONLY transaction, closed by ROLLBACK. Prints only ids and counts.
--
-- Run:
--   psql -v ON_ERROR_STOP=1 -X -f docs/ops/checks/b2-fk-orphans.sql "$DATABASE_URL"
--
-- Output sections:
--   (1) counts: offsets whose sale_id points to no finance.sales row (orphans), offsets whose sale
--       belongs to another company (empresa divergente), offsets with sale_id NULL (skipped by the
--       FK, MATCH SIMPLE). The FK validates only when the first two are 0.
--   (2) the list of those offsets: offset id, its company id, its sale id, and the sale's company id.
--   (3) the constraints the FK relies on:
--       - offsets_sale_id_fkey: the single-column FK offsets (sale_id) -> sales (id) from
--         20261027180000_add_barter. While it exists and is validated, orphans cannot exist.
--       - sales_id_company_key: UNIQUE (id, company_id) on finance.sales, the referenced key of the
--         composite FK. Created by 20261201100000_add_sale_allocations (ADR 0037 B1), not present
--         on production ed520ad6; that migration must run before 20261211120000.
--       - offsets_sale_company_fkey: the composite FK itself, if B2 already ran.
--       Any other unique index or constraint on finance.sales over exactly (id, company_id) is also
--       listed: Postgres accepts any of them as the referenced key.

\set QUIET on
\pset footer off
\pset null '-'

BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '2s';

\echo == (1) offsets that would break the composite FK
SELECT count(*) FILTER (WHERE o.sale_id IS NOT NULL AND s.id IS NULL) AS orphan_offsets,
       count(*) FILTER (WHERE s.id IS NOT NULL AND s.company_id <> o.company_id) AS other_company_offsets,
       count(*) FILTER (WHERE o.sale_id IS NULL) AS offsets_without_sale,
       count(*) AS offsets_total
  FROM finance.offsets o
  LEFT JOIN finance.sales s ON s.id = o.sale_id;

\echo
\echo == (2) the offsets that would break it
SELECT CASE WHEN s.id IS NULL THEN 'orphan' ELSE 'other_company' END AS reason,
       o.id AS offset_id, o.company_id AS offset_company_id, o.sale_id,
       s.company_id AS sale_company_id, o.deleted_at IS NOT NULL AS removed
  FROM finance.offsets o
  LEFT JOIN finance.sales s ON s.id = o.sale_id
 WHERE o.sale_id IS NOT NULL
   AND (s.id IS NULL OR s.company_id <> o.company_id)
 ORDER BY reason, o.company_id, o.id;

\echo
\echo == (3) constraints and unique keys the FK relies on
SELECT c.conrelid::regclass AS table_name, c.conname AS name, c.contype AS kind,
       c.convalidated AS validated, pg_get_constraintdef(c.oid) AS definition
  FROM pg_constraint c
 WHERE (c.conrelid = 'finance.offsets'::regclass AND c.contype = 'f'
        AND c.confrelid = 'finance.sales'::regclass)
    OR (c.conrelid = 'finance.sales'::regclass AND c.contype IN ('u', 'p'))
 ORDER BY 1, 2;

SELECT EXISTS (
         SELECT 1 FROM pg_index i
          WHERE i.indrelid = 'finance.sales'::regclass AND i.indisunique AND i.indpred IS NULL
            AND i.indexprs IS NULL
            AND (SELECT array_agg(a.attname::text ORDER BY a.attname)
                   FROM unnest(i.indkey) k JOIN pg_attribute a
                     ON a.attrelid = i.indrelid AND a.attnum = k)
                = ARRAY['company_id', 'id']
       ) AS sales_has_unique_id_company,
       to_regclass('finance.sales_id_company_key') IS NOT NULL AS sales_id_company_key_exists;

ROLLBACK;
