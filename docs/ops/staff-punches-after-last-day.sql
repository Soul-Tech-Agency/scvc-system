-- Read-only. Run on production before publishing, only with the user's yes:
--   psql -X "$DATABASE_URL" -f docs/ops/staff-punches-after-last-day.sql
-- Punches that still count after the last day of a dismissed employee, left from before the
-- dismissal and the punch checked each other. Above 0, each of those records refuses an edit with
-- the date of the punch until it is disregarded or the dismissal moves; nothing is changed here.
SELECT count(DISTINCT e.id) AS employees, count(*) AS punches
FROM staff.employees e
JOIN staff.time_punches p ON p.employee_id = e.id AND p.company_id = e.company_id
WHERE e.deleted_at IS NULL
  AND NOT p.disregarded
  AND p.punched_at >= (e.terminated_on + 1)::timestamp AT TIME ZONE 'America/Sao_Paulo';
