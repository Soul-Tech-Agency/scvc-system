-- S0 of #140 "Não cobrar" (docs/product/features/waive-charges.md, AC-31 report part, W-1, W-6):
-- every open item between the Cerealista and the Fazenda, per direction and shape, and whether
-- quirera is charged in money (titles) or in grain (negative balances of a quirera product).
--
-- How to run (psql 12 or later), with a read-only role that can read the party, finance and
-- inventory schemas. Do not run it during a deploy or a migration. Keep the password off the
-- command line: use ~/.pgpass (mode 0600), PGPASSWORD set in the environment, or a service entry
-- (service=<name> in ~/.pg_service.conf); the connection string below then carries no password.
-- The two company ids are required; the two term lists are optional:
--   psql -X -v ON_ERROR_STOP=1 \
--     -v cerealista_id=<uuid of the Cerealista in party.companies> \
--     -v fazenda_id=<uuid of the Fazenda in party.companies> \
--     -v termos_fazenda='Fazenda,Faz.,<nome curto da fazenda>' \
--     -v termos_cerealista='Cerealista,<nome curto da cerealista>' \
--     -v frases_pagou_fazenda='<frases extras que dizem que a Fazenda pagou, separadas por vírgula>' \
--     -v frases_pagou_cerealista='<frases extras que dizem que a Cerealista pagou>' \
--     -f docs/ops/checks/waive-s0-intercompany.sql "service=<name>"
--   termos_fazenda is searched (case-insensitive, as a plain substring) in the descriptions of the
--   Cerealista's expenses, termos_cerealista in the Fazenda's; each one left out or empty means the
--   other company's name. They only feed shapes (c) and (c2) and the "candidate" partner list.
--   Accents are not ignored: pass short terms the way they are written in the descriptions (with
--   or without accents, both forms when in doubt), comma separated. Do not use a city name as a
--   term, even when a company is named after its town: bank statement descriptions often carry the
--   city ("PIX ... <cidade>"), and every one of them would match.
--   Payer phrases (shape (c2)): for each term T of the other company, "pago pela T", "pago pelo T",
--   "pago por T", "paga pela T", "paga pelo T" and "paga por T" (case-insensitive, accents as
--   written), plus the frases_pagou_* lists, each searched in the records of the company that did
--   not pay (frases_pagou_fazenda in the Cerealista's, frases_pagou_cerealista in the Fazenda's).
--
-- The output lists ids, dates, amounts, descriptions and the names of the two companies' partner
-- records: it is for the user's eyes only. Send it in the conversation, never into the repository.
--
-- Read-only: one BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY (every section reads
-- the same snapshot), closed by ROLLBACK. No CREATE, no temp table, no write. The script sets, for
-- its transaction only, statement_timeout = '120s', lock_timeout = '2s', TimeZone = 'UTC' and
-- DateStyle = 'ISO, YMD'. Dates are ISO; created_at is read as its UTC date; "vencido" compares
-- the due date with today in Brasília, as the titles list does. Amounts are in reais (centavos / 100).
--
-- Terms:
--   live title: finance.titles with deleted_at NULL. Its amount and settled are the sums of its
--     installments; open = amount - settled. An open item has open > 0.
--   the other company's partner record: a partner (removed or not) of one company that stands for
--     the other, by any of: the same document (digits only) as the other company; the partner of
--     the party.company_links row between the two (in the Cerealista); the same name as the other
--     company (case and outer spaces ignored).
--   direction: "A X deve à Y". A receivable of Y, or a payable of X, toward the other one; for
--     shape (c), the company that paid is Y; for shape (c2), the description says Y paid.
--
-- Shapes:
--   (a) "Acerto entre companhias" (#78): live titles of origin intercompany_receivable or
--       intercompany_payable whose finance.intercompany_payments row has the other company on its
--       other side. Each payment has one title in each company, listed apart (column par = the
--       payment id). Each company settles its own title, so the two open amounts may differ.
--   (b) manual receivables and payables naming the other company's partner record.
--   (c) an expense in the company that paid, with no title between the companies: live payables
--       (not inter-company, not naming the other company's partner record, with no live
--       settlement of kind 'intercompany': one paid through #78 is shape (a)) and live manual
--       outgoing lançamentos whose description contains one of the terms and no payer phrase.
--       Found by text only: the user confirms each one. Valor is what was spent; there is nothing
--       open to waive (W-1 (c)).
--   (c2) the same payables (manual or not) and manual outgoing lançamentos whose description
--       contains a payer phrase of the other company ("pago pela Cerealista" in a Fazenda payable):
--       the other company paid, so the direction is the opposite of (c): the company where it is
--       recorded owes the other, and a payable's open amount is shown. Marked "direção pela
--       descrição — conferir".
--   (d) for information: generated titles (purchase, sale, withdrawal, ...) naming the other
--       company's partner record, still open. Trades, not bills paid for the other company.
--
-- Sections, in order:
--   1  Execução: run time, database, last migration per schema read, the two companies.
--   2  Cadastros da outra companhia: the partner records found and why; then the candidates whose
--      name contains a term (not counted in any total).
--   3  Itens em aberto entre as companhias: the totals first (nivel 1: count, valor, em aberto per
--      direction, shape and the company where the title is recorded, zero included), then the
--      items (nivel 2). No total adds the two companies together: a receivable of one and a
--      payable of the other may be the same debt (in shape (a) they always are).
--   4  W-6 quirera em dinheiro: receivables of either company whose description or category
--      contains "quirera", any status: totals per company and status, then the items.
--   5  W-6 quirera em grão: products of either company that are quirera (subcategory cracked_corn,
--      or a name containing "quirera"), with their partners' negative balances: totals per product,
--      then each negative balance (owner = party partner id; no names).

\set QUIET on
\pset footer off
\pset pager off
\pset null ''

\if :{?cerealista_id}
\else
\echo 'Informe -v cerealista_id=<uuid da Cerealista>.'
\quit
\endif
\if :{?fazenda_id}
\else
\echo 'Informe -v fazenda_id=<uuid da Fazenda>.'
\quit
\endif
\if :{?termos_fazenda}
\else
\set termos_fazenda ''
\endif
\if :{?termos_cerealista}
\else
\set termos_cerealista ''
\endif
\if :{?frases_pagou_fazenda}
\else
\set frases_pagou_fazenda ''
\endif
\if :{?frases_pagou_cerealista}
\else
\set frases_pagou_cerealista ''
\endif

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '120s';
SET LOCAL lock_timeout = '2s';
SET LOCAL TimeZone = 'UTC';
SET LOCAL DateStyle = 'ISO, YMD';
SET LOCAL idle_in_transaction_session_timeout = '600s';

SELECT count(*) = 2 AND :'cerealista_id'::uuid <> :'fazenda_id'::uuid AS companies_ok
FROM party.companies
WHERE id IN (:'cerealista_id'::uuid, :'fazenda_id'::uuid) \gset

\if :companies_ok
\else
\echo 'As duas companhias precisam existir em party.companies e ser diferentes. Nada foi lido.'
ROLLBACK;
\quit
\endif

\echo
\echo '=== 1. Execução ==='
SELECT now() AS executado_em_utc,
       current_database() AS banco,
       (SELECT max(version) FROM party._sqlx_migrations) AS migracao_party,
       (SELECT max(version) FROM finance._sqlx_migrations) AS migracao_finance,
       (SELECT max(version) FROM inventory._sqlx_migrations) AS migracao_inventory;

SELECT CASE WHEN c.id = :'cerealista_id'::uuid THEN 'Cerealista' ELSE 'Fazenda' END AS papel,
       c.id,
       c.name AS nome,
       c.kind AS tipo,
       c.deleted_at IS NOT NULL AS removida
FROM party.companies c
WHERE c.id IN (:'cerealista_id'::uuid, :'fazenda_id'::uuid)
ORDER BY 1;

\echo
\echo '=== 2. Cadastros da outra companhia (parceiros que representam a outra empresa) ==='
WITH sides AS (
  SELECT s.company_id, s.other_id, s.papel, s.outro_papel, o.name AS other_name,
         regexp_replace(o.document, '\D', '', 'g') AS other_doc
  FROM (VALUES (:'cerealista_id'::uuid, :'fazenda_id'::uuid, 'Cerealista', 'Fazenda'),
               (:'fazenda_id'::uuid, :'cerealista_id'::uuid, 'Fazenda', 'Cerealista'))
       AS s(company_id, other_id, papel, outro_papel)
  JOIN party.companies o ON o.id = s.other_id
),
matched AS (
  SELECT s.papel, s.outro_papel, p.id, p.name, p.deleted_at,
         concat_ws(', ',
           CASE WHEN s.other_doc <> ''
                 AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = s.other_doc
                THEN 'mesmo documento' END,
           CASE WHEN EXISTS (SELECT 1 FROM party.company_links l
                             WHERE l.partner_id = p.id
                               AND l.grain_merchant_company_id = p.company_id
                               AND l.farm_company_id = s.other_id)
                THEN 'vínculo entre companhias' END,
           CASE WHEN lower(btrim(p.name)) = lower(btrim(s.other_name)) THEN 'mesmo nome' END) AS motivo
  FROM sides s
  JOIN party.partners p ON p.company_id = s.company_id
)
SELECT papel AS cadastrado_na,
       outro_papel AS representa,
       id AS parceiro_id,
       name AS nome_no_cadastro,
       motivo,
       deleted_at IS NOT NULL AS removido
FROM matched
WHERE motivo <> ''
ORDER BY papel, name, id;

\echo
\echo '--- 2b. Candidatos pelo nome (contêm um dos termos; NÃO entram nos totais; conferir) ---'
WITH sides AS (
  SELECT s.company_id, s.other_id, s.papel, s.outro_papel, o.name AS other_name,
         regexp_replace(o.document, '\D', '', 'g') AS other_doc, s.termos
  FROM (VALUES (:'cerealista_id'::uuid, :'fazenda_id'::uuid, 'Cerealista', 'Fazenda', :'termos_fazenda'),
               (:'fazenda_id'::uuid, :'cerealista_id'::uuid, 'Fazenda', 'Cerealista', :'termos_cerealista'))
       AS s(company_id, other_id, papel, outro_papel, termos)
  JOIN party.companies o ON o.id = s.other_id
),
terms AS (
  SELECT s.company_id, lower(btrim(t)) AS term
  FROM sides s
  CROSS JOIN LATERAL unnest(CASE WHEN btrim(s.termos) = '' THEN ARRAY[s.other_name]
                                 ELSE string_to_array(s.termos, ',') END) AS t
  WHERE btrim(t) <> ''
)
SELECT s.papel AS cadastrado_na,
       s.outro_papel AS talvez_represente,
       p.id AS parceiro_id,
       p.name AS nome_no_cadastro,
       p.deleted_at IS NOT NULL AS removido
FROM sides s
JOIN party.partners p ON p.company_id = s.company_id
WHERE EXISTS (SELECT 1 FROM terms tm
              WHERE tm.company_id = s.company_id AND position(tm.term IN lower(p.name)) > 0)
  AND NOT (s.other_doc <> '' AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = s.other_doc)
  AND NOT EXISTS (SELECT 1 FROM party.company_links l
                  WHERE l.partner_id = p.id
                    AND l.grain_merchant_company_id = p.company_id
                    AND l.farm_company_id = s.other_id)
  AND lower(btrim(p.name)) <> lower(btrim(s.other_name))
ORDER BY s.papel, p.name, p.id;

\echo
\echo '=== 3. Itens em aberto entre as companhias (nivel 1 = total por direção, forma e empresa onde está lançado; nivel 2 = item) ==='
\echo 'Não some os dois lados: a conta a receber de uma empresa e a conta a pagar da outra podem ser a mesma dívida (na forma (a), sempre são; coluna par).'
WITH sides AS (
  SELECT s.company_id, s.other_id, s.papel, s.outro_papel, o.name AS other_name,
         regexp_replace(o.document, '\D', '', 'g') AS other_doc, s.termos, s.frases_pagou
  FROM (VALUES (:'cerealista_id'::uuid, :'fazenda_id'::uuid, 'Cerealista', 'Fazenda',
                :'termos_fazenda', :'frases_pagou_fazenda'),
               (:'fazenda_id'::uuid, :'cerealista_id'::uuid, 'Fazenda', 'Cerealista',
                :'termos_cerealista', :'frases_pagou_cerealista'))
       AS s(company_id, other_id, papel, outro_papel, termos, frases_pagou)
  JOIN party.companies o ON o.id = s.other_id
),
terms AS (
  SELECT s.company_id, lower(btrim(t)) AS term
  FROM sides s
  CROSS JOIN LATERAL unnest(CASE WHEN btrim(s.termos) = '' THEN ARRAY[s.other_name]
                                 ELSE string_to_array(s.termos, ',') END) AS t
  WHERE btrim(t) <> ''
),
payer_phrases AS (
  SELECT tm.company_id, pf.prefixo || ' ' || tm.term AS phrase
  FROM terms tm
  CROSS JOIN (VALUES ('pago pela'), ('pago pelo'), ('pago por'),
                     ('paga pela'), ('paga pelo'), ('paga por')) AS pf(prefixo)
  UNION
  SELECT s.company_id, lower(btrim(f))
  FROM sides s
  CROSS JOIN LATERAL unnest(string_to_array(s.frases_pagou, ',')) AS f
  WHERE btrim(f) <> ''
),
other_partners AS (
  SELECT p.company_id, p.id, p.name
  FROM sides s
  JOIN party.partners p ON p.company_id = s.company_id
  WHERE (s.other_doc <> '' AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = s.other_doc)
     OR EXISTS (SELECT 1 FROM party.company_links l
                WHERE l.partner_id = p.id
                  AND l.grain_merchant_company_id = p.company_id
                  AND l.farm_company_id = s.other_id)
     OR lower(btrim(p.name)) = lower(btrim(s.other_name))
),
title_sums AS (
  SELECT t.id, t.company_id,
         sum(i.amount)::bigint AS amount,
         sum(i.settled)::bigint AS settled,
         min(i.due_on) FILTER (WHERE i.settled < i.amount) AS next_due_on
  FROM sides s
  JOIN finance.titles t ON t.company_id = s.company_id AND t.deleted_at IS NULL
  JOIN finance.installments i
    ON i.title_id = t.id
   AND (i.company_id IS NULL OR i.company_id = t.company_id)
  GROUP BY t.id, t.company_id
),
titles AS (
  SELECT s.papel, s.outro_papel, s.company_id, s.other_id, t.id, t.kind, t.origin, t.origin_id,
         t.partner_id, t.description, t.created_at, ts.amount, ts.settled, ts.next_due_on,
         CASE WHEN t.kind = 'receivable' THEN 'A ' || s.outro_papel || ' deve à ' || s.papel
              ELSE 'A ' || s.papel || ' deve à ' || s.outro_papel END AS direcao,
         CASE WHEN t.kind = 'receivable' THEN 'A receber' ELSE 'A pagar' END AS tipo,
         CASE WHEN ts.settled = 0 THEN 'Em aberto'
              WHEN ts.settled < ts.amount THEN 'Parcialmente pago'
              ELSE 'Quitado' END
           || CASE WHEN ts.settled < ts.amount
                    AND ts.next_due_on < (now() AT TIME ZONE 'America/Sao_Paulo')::date
                   THEN ', vencido' ELSE '' END AS situacao
  FROM sides s
  JOIN finance.titles t ON t.company_id = s.company_id AND t.deleted_at IS NULL
  JOIN title_sums ts ON ts.id = t.id AND ts.company_id = t.company_id
),
expenses AS (
  SELECT t.papel, t.outro_papel, t.company_id, 'Despesa (conta a pagar)' AS tipo, t.id, t.origin,
         t.created_at::date AS data, t.next_due_on, t.amount, t.amount - t.settled AS open_amount,
         t.situacao, t.description
  FROM titles t
  WHERE t.kind = 'payable'
    AND t.origin NOT IN ('intercompany_receivable', 'intercompany_payable')
    AND NOT EXISTS (SELECT 1 FROM other_partners op
                    WHERE op.id = t.partner_id AND op.company_id = t.company_id)
    AND NOT EXISTS (SELECT 1 FROM finance.settlements st
                    WHERE st.title_id = t.id
                      AND st.company_id = t.company_id
                      AND st.kind = 'intercompany'
                      AND st.deleted_at IS NULL)

  UNION ALL
  SELECT s.papel, s.outro_papel, s.company_id, 'Despesa (lançamento de saída)', x.id, x.origin,
         x.occurred_on, NULL::date, x.amount, NULL::bigint, 'Lançado', x.description
  FROM sides s
  JOIN finance.transactions x
    ON x.company_id = s.company_id
   AND x.deleted_at IS NULL
   AND x.origin = 'manual'
   AND x.direction = 'out'
),
flagged AS (
  SELECT e.*,
         EXISTS (SELECT 1 FROM terms tm
                 WHERE tm.company_id = e.company_id
                   AND position(tm.term IN lower(e.description)) > 0) AS names_other,
         EXISTS (SELECT 1 FROM payer_phrases pp
                 WHERE pp.company_id = e.company_id
                   AND position(pp.phrase IN lower(e.description)) > 0) AS paid_by_other
  FROM expenses e
),
items AS (
  SELECT t.direcao, '(a) Acerto entre companhias' AS forma, t.papel AS lancado_na, t.tipo,
         t.id, t.origin AS origem, t.created_at::date AS data, t.next_due_on AS vencimento,
         t.amount AS valor, t.amount - t.settled AS em_aberto, t.situacao, t.description AS descricao,
         NULL::text AS cadastro, ip.id AS par
  FROM titles t
  JOIN finance.intercompany_payments ip
    ON ip.id = t.origin_id
   AND ((t.origin = 'intercompany_receivable' AND ip.receivable_title_id = t.id
         AND ip.account_company_id = t.company_id AND ip.expense_company_id = t.other_id)
     OR (t.origin = 'intercompany_payable' AND ip.payable_title_id = t.id
         AND ip.expense_company_id = t.company_id AND ip.account_company_id = t.other_id))
  WHERE t.origin IN ('intercompany_receivable', 'intercompany_payable')
    AND t.settled < t.amount

  UNION ALL
  SELECT t.direcao,
         CASE WHEN t.origin = 'manual' THEN '(b) Conta manual com o cadastro da outra companhia'
              ELSE '(d) Conta de operação com o cadastro da outra companhia (informativo)' END,
         t.papel, t.tipo, t.id, t.origin, t.created_at::date, t.next_due_on,
         t.amount, t.amount - t.settled, t.situacao, t.description, op.name, NULL::uuid
  FROM titles t
  JOIN other_partners op ON op.id = t.partner_id AND op.company_id = t.company_id
  WHERE t.origin NOT IN ('intercompany_receivable', 'intercompany_payable')
    AND t.settled < t.amount

  UNION ALL
  SELECT 'A ' || e.outro_papel || ' deve à ' || e.papel, '(c) Despesa sem conta entre as companhias (pelo texto; conferir)',
         e.papel, e.tipo, e.id, e.origin, e.data, e.next_due_on,
         e.amount, NULL::bigint, e.situacao, e.description, NULL::text, NULL::uuid
  FROM flagged e
  WHERE e.names_other AND NOT e.paid_by_other

  UNION ALL
  SELECT 'A ' || e.papel || ' deve à ' || e.outro_papel, '(c2) Paga pela outra companhia (direção pela descrição — conferir)',
         e.papel, e.tipo, e.id, e.origin, e.data, e.next_due_on,
         e.amount, e.open_amount, e.situacao, e.description, NULL::text, NULL::uuid
  FROM flagged e
  WHERE e.paid_by_other
),
frame AS (
  SELECT 'A ' || d.devedor || ' deve à ' || d.credor AS direcao, f.forma, l.lancado_na
  FROM (VALUES ('Cerealista', 'Fazenda'), ('Fazenda', 'Cerealista')) AS d(devedor, credor)
  CROSS JOIN (VALUES ('(a) Acerto entre companhias'),
                     ('(b) Conta manual com o cadastro da outra companhia'),
                     ('(c) Despesa sem conta entre as companhias (pelo texto; conferir)'),
                     ('(c2) Paga pela outra companhia (direção pela descrição — conferir)'),
                     ('(d) Conta de operação com o cadastro da outra companhia (informativo)')) AS f(forma)
  CROSS JOIN (VALUES ('Cerealista'), ('Fazenda')) AS l(lancado_na)
  WHERE (f.forma NOT LIKE '(c)%' OR l.lancado_na = d.credor)
    AND (f.forma NOT LIKE '(c2)%' OR l.lancado_na = d.devedor)
),
framed AS (
  SELECT fr.direcao, fr.forma, fr.lancado_na, i.tipo, i.id, i.origem, i.data, i.vencimento,
         i.valor, i.em_aberto, i.situacao, i.descricao, i.cadastro, i.par
  FROM frame fr
  LEFT JOIN items i ON i.direcao = fr.direcao AND i.forma = fr.forma AND i.lancado_na = fr.lancado_na
)
SELECT CASE WHEN GROUPING(id) = 1 THEN 1 ELSE 2 END AS nivel,
       direcao,
       forma,
       lancado_na,
       count(id) AS itens,
       tipo,
       id,
       origem,
       data,
       vencimento,
       (coalesce(sum(valor), 0) / 100.0)::numeric(16, 2) AS valor_rs,
       CASE WHEN forma NOT LIKE '(c)%' THEN (coalesce(sum(em_aberto), 0) / 100.0)::numeric(16, 2) END AS em_aberto_rs,
       situacao,
       descricao,
       cadastro,
       par
FROM framed
GROUP BY GROUPING SETS (
  (direcao, forma, lancado_na),
  (direcao, forma, lancado_na, tipo, id, origem, data, vencimento, situacao, descricao, cadastro, par)
)
HAVING NOT (GROUPING(id) = 0 AND id IS NULL)
ORDER BY nivel, direcao, forma, lancado_na, data, id;

\echo
\echo '=== 4. W-6: quirera cobrada em dinheiro (contas a receber com "quirera" na descrição ou na categoria) ==='
WITH sides AS (
  SELECT s.company_id, s.papel
  FROM (VALUES (:'cerealista_id'::uuid, 'Cerealista'), (:'fazenda_id'::uuid, 'Fazenda')) AS s(company_id, papel)
),
quirera AS (
  SELECT s.papel, t.id, t.origin, t.created_at::date AS data, t.description, c.name AS categoria,
         sum(i.amount)::bigint AS amount, sum(i.settled)::bigint AS settled,
         min(i.due_on) FILTER (WHERE i.settled < i.amount) AS next_due_on
  FROM sides s
  JOIN finance.titles t
    ON t.company_id = s.company_id
   AND t.deleted_at IS NULL
   AND t.kind = 'receivable'
  JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
  JOIN finance.installments i
    ON i.title_id = t.id
   AND (i.company_id IS NULL OR i.company_id = t.company_id)
  WHERE position('quirera' IN lower(t.description)) > 0
     OR position('quirera' IN lower(c.name)) > 0
  GROUP BY s.papel, t.id, t.origin, t.created_at, t.description, c.name
),
labeled AS (
  SELECT q.*,
         CASE WHEN q.settled = 0 THEN 'Em aberto'
              WHEN q.settled < q.amount THEN 'Parcialmente pago'
              ELSE 'Quitado' END AS situacao
  FROM quirera q
)
SELECT papel AS empresa,
       situacao,
       count(*) AS contas,
       (sum(amount) / 100.0)::numeric(16, 2) AS valor_rs,
       (sum(amount - settled) / 100.0)::numeric(16, 2) AS em_aberto_rs
FROM labeled
GROUP BY papel, situacao
ORDER BY papel, situacao;

\echo
\echo '--- 4b. Itens ---'
WITH sides AS (
  SELECT s.company_id, s.papel
  FROM (VALUES (:'cerealista_id'::uuid, 'Cerealista'), (:'fazenda_id'::uuid, 'Fazenda')) AS s(company_id, papel)
)
SELECT s.papel AS empresa,
       t.id,
       t.origin AS origem,
       t.created_at::date AS data,
       min(i.due_on) FILTER (WHERE i.settled < i.amount) AS vencimento,
       (sum(i.amount) / 100.0)::numeric(16, 2) AS valor_rs,
       (sum(i.amount - i.settled) / 100.0)::numeric(16, 2) AS em_aberto_rs,
       CASE WHEN sum(i.settled) = 0 THEN 'Em aberto'
            WHEN sum(i.settled) < sum(i.amount) THEN 'Parcialmente pago'
            ELSE 'Quitado' END AS situacao,
       t.description AS descricao,
       c.name AS categoria
FROM sides s
JOIN finance.titles t
  ON t.company_id = s.company_id
 AND t.deleted_at IS NULL
 AND t.kind = 'receivable'
JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
JOIN finance.installments i
  ON i.title_id = t.id
 AND (i.company_id IS NULL OR i.company_id = t.company_id)
WHERE position('quirera' IN lower(t.description)) > 0
   OR position('quirera' IN lower(c.name)) > 0
GROUP BY s.papel, t.id, t.origin, t.created_at, t.description, c.name
ORDER BY s.papel, t.created_at, t.id;

\echo
\echo '=== 5. W-6: quirera em grão (produtos de quirera e saldos negativos de parceiros) ==='
WITH sides AS (
  SELECT s.company_id, s.papel
  FROM (VALUES (:'cerealista_id'::uuid, 'Cerealista'), (:'fazenda_id'::uuid, 'Fazenda')) AS s(company_id, papel)
)
SELECT s.papel AS empresa,
       p.id AS produto_id,
       p.name AS produto,
       p.category AS categoria,
       p.subcategory AS subcategoria,
       p.deleted_at IS NOT NULL AS removido,
       count(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL AND b.quantity < 0) AS saldos_negativos,
       (coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL AND b.quantity < 0), 0) / 1000.0)::numeric(16, 3) AS negativo_kg,
       (coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL AND b.quantity < 0), 0) / 60000.0)::numeric(16, 2) AS negativo_sc
FROM sides s
JOIN inventory.products p ON p.company_id = s.company_id
LEFT JOIN inventory.stock_balances b ON b.product_id = p.id AND b.company_id = p.company_id
WHERE p.subcategory = 'cracked_corn'
   OR position('quirera' IN lower(p.name)) > 0
GROUP BY s.papel, p.id, p.name, p.category, p.subcategory, p.deleted_at
ORDER BY s.papel, p.name, p.id;

\echo
\echo '--- 5b. Saldos negativos (dono = id do parceiro) ---'
WITH sides AS (
  SELECT s.company_id, s.papel
  FROM (VALUES (:'cerealista_id'::uuid, 'Cerealista'), (:'fazenda_id'::uuid, 'Fazenda')) AS s(company_id, papel)
)
SELECT s.papel AS empresa,
       p.name AS produto,
       h.name AS safra,
       b.owner_id AS dono_parceiro_id,
       (b.quantity / 1000.0)::numeric(16, 3) AS saldo_kg,
       (b.quantity / 60000.0)::numeric(16, 2) AS saldo_sc
FROM sides s
JOIN inventory.products p ON p.company_id = s.company_id
JOIN inventory.stock_balances b ON b.product_id = p.id AND b.company_id = p.company_id
LEFT JOIN inventory.harvests h ON h.id = b.harvest_id AND h.company_id = b.company_id
WHERE (p.subcategory = 'cracked_corn' OR position('quirera' IN lower(p.name)) > 0)
  AND b.owner_id IS NOT NULL
  AND b.quantity < 0
ORDER BY s.papel, p.name, h.name, b.quantity, b.owner_id;

ROLLBACK;
