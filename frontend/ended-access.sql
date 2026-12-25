SELECT c.name AS empresa, u.name AS pessoa, max(e.terminated_on) AS ultimo_dia
FROM staff.employees e
JOIN party.companies c ON c.id = e.company_id AND c.deleted_at IS NULL
JOIN party.members m ON m.company_id = e.company_id AND m.user_id = e.user_id AND m.deleted_at IS NULL AND m.role <> 'owner'
JOIN party.users u ON u.id = e.user_id
WHERE e.deleted_at IS NULL
  AND e.terminated_on < (now() AT TIME ZONE 'America/Sao_Paulo')::date
  AND (m.created_at AT TIME ZONE 'America/Sao_Paulo')::date <= e.terminated_on
  AND NOT EXISTS (SELECT 1 FROM staff.employees o WHERE o.company_id = e.company_id AND o.user_id = e.user_id AND o.id <> e.id AND o.deleted_at IS NULL
    AND (o.terminated_on IS NULL OR o.terminated_on >= (now() AT TIME ZONE 'America/Sao_Paulo')::date))
GROUP BY 1, 2 ORDER BY 1, 2;
