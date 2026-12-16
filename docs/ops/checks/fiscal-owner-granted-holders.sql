-- Read-only. ADR 0050 D5 (QA [Security] F5, F6): run on production before the release that makes
-- tax_rule:create, tax_rule:update, tax_rule:delete and fiscal_profile:read owner-granted.
--   psql "$DATABASE_URL" -f docs/ops/checks/fiscal-owner-granted-holders.sql
-- Counts, per company, the restricted members and the active integration keys that already hold
-- these permissions (grants that stay after the release until the user decides to revoke them),
-- and, for F6, those holding product_tax:update and tax_profile:*. Ids and counts only: no names,
-- e-mails, phones or key names. The transaction is READ ONLY and ends with ROLLBACK.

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
                        'tax_profile:delete')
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
                       'tax_profile:delete')
GROUP BY k.company_id, p.permission
ORDER BY k.company_id, p.permission;

-- 3. Member ids holding the owner-granted set of this release (for the user's revocation decision).
SELECT m.company_id,
       m.id AS member_id,
       array_agg(mp.permission ORDER BY mp.permission) AS permissions
FROM party.members m
JOIN party.member_permissions mp ON mp.member_id = m.id
WHERE m.deleted_at IS NULL
  AND m.role = 'restricted'
  AND mp.permission IN ('tax_rule:create', 'tax_rule:update', 'tax_rule:delete', 'fiscal_profile:read')
GROUP BY m.company_id, m.id
ORDER BY m.company_id, m.id;

ROLLBACK;
