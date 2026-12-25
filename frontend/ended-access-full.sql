
BEGIN TRANSACTION READ ONLY;
SET LOCAL statement_timeout = '30s';

WITH hoje AS (
  SELECT (now() AT TIME ZONE 'America/Sao_Paulo')::date AS dia
),
desligados AS (
  SELECT
    e.company_id,
    e.user_id,
    e.partner_id,
    e.terminated_on,
    m.role = 'owner' AS dono,
    (m.created_at AT TIME ZONE 'America/Sao_Paulo')::date > e.terminated_on AS entrou_depois,
    EXISTS (
      SELECT 1 FROM staff.employees a
      WHERE a.company_id = e.company_id AND a.user_id = e.user_id AND a.id <> e.id
        AND a.deleted_at IS NULL AND (a.terminated_on IS NULL OR a.terminated_on >= hoje.dia)
    ) AS outro_cadastro_ativo
  FROM staff.employees e
  CROSS JOIN hoje
  JOIN party.companies c ON c.id = e.company_id AND c.deleted_at IS NULL
  JOIN party.members m
    ON m.company_id = e.company_id AND m.user_id = e.user_id AND m.deleted_at IS NULL
  WHERE e.deleted_at IS NULL AND e.terminated_on < hoje.dia
),
decisao AS (
  SELECT DISTINCT ON (company_id, user_id)
    *, NOT (dono OR entrou_depois OR outro_cadastro_ativo) AS perde
  FROM desligados
  ORDER BY company_id, user_id, (dono OR entrou_depois OR outro_cadastro_ativo), terminated_on DESC
),
linhas AS (
  SELECT
    0 AS ordem,
    'RESUMO' AS situacao,
    '' AS companhia,
    '' AS funcionario,
    '' AS conta_de_acesso,
    '' AS desligado_em,
    '' AS outro_cadastro_ativo,
    'Acessos que serão encerrados: ' || count(*) FILTER (WHERE perde)
      || '. Que continuam: ' || count(*) FILTER (WHERE NOT perde) || '.' AS motivo
  FROM decisao
  UNION ALL
  SELECT
    CASE WHEN d.perde THEN 1 ELSE 2 END,
    CASE WHEN d.perde THEN 'PERDE' ELSE 'FICA' END,
    c.name,
    coalesce(p.name, u.name, '(sem nome)'),
    coalesce(u.name, '(sem nome)'),
    to_char(d.terminated_on, 'DD/MM/YYYY'),
    CASE WHEN d.outro_cadastro_ativo THEN 'SIM' ELSE 'não' END,
    CASE
      WHEN d.perde THEN 'Foi desligado'
      WHEN d.dono THEN 'É dono da companhia'
      WHEN d.outro_cadastro_ativo THEN 'Voltou: a conta está em outro cadastro, da pessoa ou PJ'
      ELSE 'Virou membro depois do desligamento'
    END
  FROM decisao d
  JOIN party.companies c ON c.id = d.company_id
  LEFT JOIN party.partners p ON p.id = d.partner_id AND p.company_id = d.company_id
  LEFT JOIN party.users u ON u.id = d.user_id
)
SELECT situacao, companhia, funcionario, conta_de_acesso, desligado_em, outro_cadastro_ativo,
  motivo
FROM linhas
ORDER BY ordem, companhia, funcionario, conta_de_acesso;

ROLLBACK;
