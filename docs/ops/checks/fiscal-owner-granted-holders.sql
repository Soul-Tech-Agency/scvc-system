-- Read-only. ADR 0050 D5 (user decisions 22 and 23 (b), 2026-12-16): run on production before the
-- release that makes these nine permissions owner-granted and removes them from integration keys:
--   tax_rule:create, tax_rule:update, tax_rule:delete, fiscal_profile:read, product_tax:update,
--   tax_profile:create, tax_profile:update, tax_profile:delete, partner_tax_profile:update.
-- Sections 1 to 3 also list the three withheld-tax ones, owner-granted later by the same rule:
--   withholding_tax:create, withholding_tax:update, withholding_tax:delete.
-- Members and keys keep these three: no migration removes them, so section 4 leaves them out.
--   psql "$DATABASE_URL" -f docs/ops/checks/fiscal-owner-granted-holders.sql
-- Counts, per company, the restricted members (kept, decided by the user case by case) and the
-- active integration keys (losing the nine in the auth migration of D5.2) that hold them, and the
-- active keys that migration's guard would stop (left with no permission). Ids and counts only:
-- no names, e-mails, phones or key names. The transaction is READ ONLY and ends with ROLLBACK.
-- The names for the user's decision are in fiscal-owner-granted-holders-names.sql (user's machine only).

\set ON_ERROR_STOP on

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';

-- 1. Restricted members (not removed) holding each permission, per company.
SELECT m.company_id,
       mp.permission,
       count(DISTINCT m.id) AS members
FROM party.members m
JOIN party.member_permissions mp ON mp.member_id = m.id
WHERE m.deleted_at IS NULL
  AND m.role = 'restricted'
  AND mp.permission IN ('tax_rule:create', 'tax_rule:update', 'tax_rule:delete', 'fiscal_profile:read',
                        'product_tax:update', 'tax_profile:create', 'tax_profile:update',
                        'tax_profile:delete', 'partner_tax_profile:update', 'withholding_tax:create',
                        'withholding_tax:update', 'withholding_tax:delete')
GROUP BY m.company_id, mp.permission
ORDER BY m.company_id, mp.permission;

-- 2. Active (not revoked) integration keys holding each permission, per company, with their ids.
SELECT k.company_id,
       p.permission,
       count(*) AS active_keys,
       array_agg(k.id ORDER BY k.id) AS key_ids
FROM auth.integration_keys k
CROSS JOIN LATERAL unnest(k.permissions) AS p(permission)
WHERE k.revoked_at IS NULL
  AND p.permission IN ('tax_rule:create', 'tax_rule:update', 'tax_rule:delete', 'fiscal_profile:read',
                       'product_tax:update', 'tax_profile:create', 'tax_profile:update',
                       'tax_profile:delete', 'partner_tax_profile:update', 'withholding_tax:create',
                       'withholding_tax:update', 'withholding_tax:delete')
GROUP BY k.company_id, p.permission
ORDER BY k.company_id, p.permission;

-- 3. Member ids holding any of the twelve (for the user's case-by-case decision; names in the -names file).
SELECT m.company_id,
       m.id AS member_id,
       array_agg(mp.permission ORDER BY mp.permission) AS permissions
FROM party.members m
JOIN party.member_permissions mp ON mp.member_id = m.id
WHERE m.deleted_at IS NULL
  AND m.role = 'restricted'
  AND mp.permission IN ('tax_rule:create', 'tax_rule:update', 'tax_rule:delete', 'fiscal_profile:read',
                        'product_tax:update', 'tax_profile:create', 'tax_profile:update',
                        'tax_profile:delete', 'partner_tax_profile:update', 'withholding_tax:create',
                        'withholding_tax:update', 'withholding_tax:delete')
GROUP BY m.company_id, m.id
ORDER BY m.company_id, m.id;

-- 4. Active keys the D5.2 migration's guard would stop: every permission they hold is one of the nine.
--    Must be 0 before the release; otherwise the user decides each key (revoke or give it another permission).
SELECT k.company_id,
       count(*) AS keys_left_empty,
       array_agg(k.id ORDER BY k.id) AS key_ids
FROM auth.integration_keys k
WHERE k.revoked_at IS NULL
  AND k.permissions <@ ARRAY['tax_rule:create', 'tax_rule:update', 'tax_rule:delete', 'fiscal_profile:read',
                             'product_tax:update', 'tax_profile:create', 'tax_profile:update',
                             'tax_profile:delete', 'partner_tax_profile:update']::text[]
GROUP BY k.company_id
ORDER BY k.company_id;

ROLLBACK;
