-- PERSONAL DATA. Read-only. ADR 0050 D5.2 (user decisions 22 and 23 (b), 2026-12-16).
--
-- RUN ONLY ON THE USER'S OWN MACHINE. Agents never run it and never read its output.
-- - Connect with a READ-ONLY database role.
-- - Print to the terminal only: no -o, no \o, no redirect (>), no pipe to a file.
-- - Keep the connection string out of the shell history (e.g. read it from a protected file or a
--   variable set without echo; with bash, start the command with a space when HISTCONTROL ignores it).
-- - NEVER paste, upload or attach its output anywhere shared: no chat, PR, issue, delivery record,
--   ticket, log or agent session. It lists member and key names.
--
--   psql "$DATABASE_URL" -f docs/ops/checks/fiscal-owner-granted-holders-names.sql
--
-- Lists, per company not removed, each restricted member (not removed, user not removed) holding any
-- of the nine permissions that become owner-granted, with the member id (tells homonyms apart), the
-- user's name and those permissions, so the user decides each case on the members screen.
-- Then (user decision 25 (a)) lists each active integration key that will lose any of them in the
-- release's migration: company, key name, key prefix (the key's public id, the part before the dot;
-- never the secret, its hash or its last four characters), whether it looks like the scale
-- program's key (it holds ticket:create) or another integration, and the exact permissions removed.
-- The user gives the release its ok after reading it.
-- The transaction is READ ONLY and ends with ROLLBACK.

\set ON_ERROR_STOP on

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';

SELECT c.name AS company,
       m.company_id,
       m.id AS member_id,
       u.name AS member_name,
       array_agg(mp.permission ORDER BY mp.permission) AS permissions
FROM party.members m
JOIN party.users u ON u.id = m.user_id
JOIN party.companies c ON c.id = m.company_id
JOIN party.member_permissions mp ON mp.member_id = m.id
WHERE m.deleted_at IS NULL
  AND c.deleted_at IS NULL
  AND u.deleted_at IS NULL
  AND m.role = 'restricted'
  AND mp.permission IN ('tax_rule:create', 'tax_rule:update', 'tax_rule:delete', 'fiscal_profile:read',
                        'product_tax:update', 'tax_profile:create', 'tax_profile:update',
                        'tax_profile:delete', 'partner_tax_profile:update')
GROUP BY c.name, m.company_id, m.id, u.name
ORDER BY c.name, u.name, m.id;

-- Keys: active integration keys that will lose permissions (no secret, hash or last four).
SELECT c.name AS company,
       k.company_id,
       k.name AS key_name,
       k.id AS key_prefix,
       CASE WHEN 'ticket:create' = ANY (k.permissions)
            THEN 'programa da balança (provável)'
            ELSE 'outra integração' END AS kind,
       ARRAY(SELECT p FROM unnest(k.permissions) AS p
             WHERE p IN ('tax_rule:create', 'tax_rule:update', 'tax_rule:delete', 'fiscal_profile:read',
                         'product_tax:update', 'tax_profile:create', 'tax_profile:update',
                         'tax_profile:delete', 'partner_tax_profile:update')
             ORDER BY p) AS permissions_removed
FROM auth.integration_keys k
JOIN party.companies c ON c.id = k.company_id
WHERE k.revoked_at IS NULL
  AND k.permissions && ARRAY['tax_rule:create', 'tax_rule:update', 'tax_rule:delete', 'fiscal_profile:read',
                             'product_tax:update', 'tax_profile:create', 'tax_profile:update',
                             'tax_profile:delete', 'partner_tax_profile:update']::text[]
ORDER BY c.name, k.name, k.id;

ROLLBACK;
