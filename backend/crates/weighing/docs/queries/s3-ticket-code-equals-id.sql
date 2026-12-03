\pset pager off
-- S-3 (ADR 0008, Delta 1, Revision 2): is the scale's ticket code (Codigo, scale_code) just its
-- Id (external_id)? If every ticket has code_equals_id, a ticket deleted and redone at the scale
-- never keeps its code, and export I is not needed; the redo pairing then relies on the plate.
--
-- What it gives, for the scale in :scale_id: the company and scale names (confirm them first),
-- the tickets in the system (removed ones included), how many have scale_code = external_id,
-- and how many scale_code values repeat among them. Only counts: no names, plates or weights.
--
-- Read only: one READ ONLY transaction, rolled back at the end; no writes, no DDL, no temporary
-- tables. It gives up after 60 s, or after 5 s waiting for a lock. Do not run it during a deploy
-- or a migration.
--
-- How to run:
--   psql "$DATABASE_URL" -X -P pager=off -v ON_ERROR_STOP=1 \
--     -v scale_id='00000000-0000-0000-0000-000000000000' \
--     -f s3-ticket-code-equals-id.sql
--
-- Schema: production lineage build/first-round @ 58ac321b.

BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';
SET LOCAL idle_in_transaction_session_timeout = '120s';
SET LOCAL TimeZone = 'America/Sao_Paulo';

SELECT sc.company_id,
       co.name AS company_name,
       sc.name AS scale_name,
       count(t.id) AS tickets,
       count(t.id) FILTER (WHERE btrim(t.scale_code) = btrim(t.external_id)) AS code_equals_id,
       count(t.id) - count(DISTINCT t.scale_code) AS repeated_codes
FROM weighing.scales sc
LEFT JOIN party.companies co ON co.id = sc.company_id
LEFT JOIN weighing.tickets t ON t.scale_id = sc.id
WHERE sc.id = :'scale_id'::uuid
GROUP BY sc.company_id, co.name, sc.name;

ROLLBACK;
