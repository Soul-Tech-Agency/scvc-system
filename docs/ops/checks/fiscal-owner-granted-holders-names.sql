-- PERSONAL DATA. Read-only. ADR 0050 D5.2 (user decisions 22 and 23 (b), 2026-12-16).
--
-- RUN ONLY ON THE USER'S OWN MACHINE. NEVER paste, upload or attach its output anywhere shared:
-- no chat, PR, issue, delivery record, ticket, log or agent session. It lists names and e-mails.
-- Agents never run it and never read its output.
--
--   psql "$DATABASE_URL" -f docs/ops/checks/fiscal-owner-granted-holders-names.sql
--
-- Lists, per company, each restricted member (not removed) holding any of the nine permissions that
-- become owner-granted, with the user's name and e-mail and those permissions, so the user decides
-- each case on the members screen. The transaction is READ ONLY and ends with ROLLBACK.

\set ON_ERROR_STOP on

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';

SELECT c.name AS company,
       m.company_id,
       u.name AS member_name,
       u.email AS member_email,
       array_agg(mp.permission ORDER BY mp.permission) AS permissions
FROM party.members m
JOIN party.users u ON u.id = m.user_id
JOIN party.companies c ON c.id = m.company_id
JOIN party.member_permissions mp ON mp.member_id = m.id
WHERE m.deleted_at IS NULL
  AND m.role = 'restricted'
  AND mp.permission IN ('tax_rule:create', 'tax_rule:update', 'tax_rule:delete', 'fiscal_profile:read',
                        'product_tax:update', 'tax_profile:create', 'tax_profile:update',
                        'tax_profile:delete', 'partner_tax_profile:update')
GROUP BY c.name, m.company_id, u.name, u.email
ORDER BY c.name, u.name;

ROLLBACK;
