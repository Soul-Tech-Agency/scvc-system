-- Residue outbound receivables: for the residue products (quirera, farelo), how many OUTBOUND
-- tickets per month went out, in which stock status, with how many kg, how many have a stock
-- movement, and how many have a receivable linked to them in any way the schema allows. Finance
-- creates sales and withdrawals only for grain, so a residue ticket has a receivable only when
-- someone made one by hand (or through a service statement or a shortfall charge). Nothing is
-- applied. No UPDATE is ever derived from this output; production data changes only through the
-- application's use cases.
--
-- How to run (psql 12 or later), with a read-only role that can read the inventory, weighing and
-- finance schemas. Do not run it during a deploy or a migration. Keep the password off the command
-- line: use ~/.pgpass (mode 0600), PGPASSWORD set in the environment, or a service entry
-- (service=<name> in ~/.pg_service.conf).
--   psql -X -v ON_ERROR_STOP=1 \
--     -v company_id=<uuid of the company in party.companies> \
--     [-v product_ids=<uuid>,<uuid>] \
--     -f docs/ops/checks/residue-outbound-receivables.sql "service=<name>"
--   Without product_ids: every product of the company, removed or not, whose category is not
--   grain and whose subcategory is cracked_corn or soybean_meal. With product_ids: exactly those
--   products of the company (comma separated uuids, no spaces; ids of another company are
--   ignored). A company_id or product_ids that is not uuids stops the script before anything is
--   read.
--
-- The output has no partner names and no documents: only ids, ticket codes, dates, quantities and
-- counts. It is still for the user's eyes only. Send it in the conversation, never into the
-- repository.
--
-- Read-only: one BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY (every section reads
-- the same snapshot), closed by ROLLBACK. No CREATE, no temp table, no write. The script sets, for
-- its transaction only, statement_timeout = '120s', lock_timeout = '2s', TimeZone = 'UTC' and
-- DateStyle = 'ISO, YMD'. Months and dates are Brasília (America/Sao_Paulo) from the second
-- weighing. kg is the ticket's final weight (an outbound ticket has no discounts). Every read is
-- filtered by company_id. The service statement and shortfall charge tables are read only when
-- they exist and the role may read them (checked in pg_catalog); otherwise those two ways are left
-- out and the output says so. The SQL text used for them is fixed in this file; no text from the
-- data or the variables goes into it.
--
-- Terms:
--   ticket of a residue product: an outbound ticket of the company, not removed, whose current
--     movement line is of one of the products or, with no movement, whose product code is linked
--     to one of them.
--   situação: lancado (posted or reversal requested), estornado (reverted), recusado (rejected),
--     aguardando (awaiting links), outro (requested or skipped).
--   com movimento: the ticket has a current stock movement.
--   receivable linked (live receivable titles of the company, any status), by any of:
--     conta_da_venda: the title of a finance sale of the ticket (sale.ticket_id, or sale.movement_id
--       = one of the ticket's movements); a sale neither canceled nor reverted with no title of its
--       own (priced by fixations, or still pending) is shown as "venda sem título próprio" but not
--       counted as a receivable;
--     conta_cita_o_ticket: a sale or manual receivable whose description contains the ticket's code
--       as a whole word (found by text: confirm each one; a blank code never matches). The code
--       goes into the pattern with every character that is not a letter or digit escaped;
--     conta_da_retirada: the title of a withdrawal of the ticket (ticket_id or movement);
--     conta_de_servico: the live title of a service statement with an item of the ticket (a
--       reversed statement's title is removed, so it does not count);
--     conta_de_cobranca_de_falta: the title of a shortfall charge of the ticket.
--   destino: the stock movement's counterparty, or else the partner linked to the ticket's
--     Customer participant (id only).
--   dono da linha: estoque próprio (owner NULL) or parceiro (owner id shown).
--
-- Sections, in order:
--   1  Execução e produtos considerados (ids, category and subcategory; no names).
--   2  Resumo por produto e mês, rows labelled mês / TOTAL do produto / TOTAL GERAL: tickets per
--      situação, kg, com movimento, com / sem conta a receber (count and kg), and in the same rows
--      how the receivables were found (por_venda, por_descricao, ...; computed once).
--   3  Tickets removidos na balança: count and kg of the removed outbound tickets of the products,
--      which sections 2 and 4 leave out.
--   4  Lista dos tickets: at most 500, oldest first, numbered; the last row says whether it was
--      cut.

\set QUIET on
\pset footer off
\pset pager off
\pset null ''

\if :{?company_id}
\else
\echo 'Informe -v company_id=<uuid da companhia>.'
\quit
\endif
\if :{?product_ids}
\else
\set product_ids ''
\endif

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '120s';
SET LOCAL lock_timeout = '2s';
SET LOCAL TimeZone = 'UTC';
SET LOCAL DateStyle = 'ISO, YMD';
SET LOCAL idle_in_transaction_session_timeout = '600s';

SELECT :'company_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND (:'product_ids' = ''
            OR :'product_ids' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}(,[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}){0,19}$') AS entrada_ok \gset

\if :entrada_ok
\else
\echo 'company_id precisa ser um uuid; product_ids, se informado, uuids separados por vírgula, sem espaços (até 20). Nada foi lido.'
ROLLBACK;
\quit
\endif

SELECT EXISTS (SELECT 1 FROM party.companies c WHERE c.id = :'company_id'::uuid) AS companhia_ok \gset
\if :companhia_ok
\else
\echo 'Companhia não encontrada. Nada mais foi lido.'
ROLLBACK;
\quit
\endif

SELECT coalesce((SELECT has_table_privilege(c1.oid, 'SELECT') AND has_table_privilege(c2.oid, 'SELECT')
                 FROM pg_catalog.pg_class c1, pg_catalog.pg_class c2
                 WHERE c1.oid = to_regclass('finance.service_statement_items')
                   AND c2.oid = to_regclass('finance.service_statements')), false) AS tem_extratos,
       coalesce((SELECT has_table_privilege(c1.oid, 'SELECT')
                 FROM pg_catalog.pg_class c1
                 WHERE c1.oid = to_regclass('finance.waiver_shortfall_charges')), false) AS tem_cobrancas_falta \gset

\if :tem_extratos
\set sql_servico 'EXISTS (SELECT 1 FROM finance.service_statement_items si JOIN finance.service_statements st ON st.id = si.statement_id AND st.company_id = si.company_id JOIN finance.titles x ON x.company_id = st.company_id AND x.origin = ''service_statement'' AND x.origin_id = st.id AND x.kind = ''receivable'' AND x.deleted_at IS NULL WHERE si.company_id = t.company_id AND si.ticket_id = t.id)'
\else
\set sql_servico 'NULL::boolean'
\endif
\if :tem_cobrancas_falta
\set sql_falta 'EXISTS (SELECT 1 FROM finance.waiver_shortfall_charges wc JOIN finance.titles x ON x.id = wc.title_id AND x.company_id = wc.company_id AND x.kind = ''receivable'' AND x.deleted_at IS NULL WHERE wc.company_id = t.company_id AND wc.ticket_id = t.id)'
\else
\set sql_falta 'NULL::boolean'
\endif

\echo
\echo '=== 1. Execução e produtos considerados ==='
SELECT now()::timestamp(0) AS executado_em_utc,
       current_database() AS banco,
       CASE WHEN :'product_ids' = '' THEN 'padrão: não grão, quirera de milho ou farelo de soja'
            ELSE 'informados em product_ids' END AS escolha_dos_produtos,
       CASE WHEN :'tem_extratos' THEN 'lidos' ELSE 'NÃO lidos (tabela ausente ou sem permissão)' END AS extratos_de_servico,
       CASE WHEN :'tem_cobrancas_falta' THEN 'lidas' ELSE 'NÃO lidas (tabela ausente ou sem permissão)' END AS cobrancas_de_falta;

SELECT pr.id AS produto_id,
       pr.category AS categoria,
       CASE pr.subcategory WHEN 'cracked_corn' THEN 'quirera de milho'
                           WHEN 'soybean_meal' THEN 'farelo de soja'
                           ELSE pr.subcategory END AS subcategoria,
       pr.unit AS unidade,
       pr.deleted_at IS NOT NULL AS removido
FROM inventory.products pr
WHERE pr.company_id = :'company_id'::uuid
  AND CASE WHEN :'product_ids' = ''
           THEN pr.category <> 'grain' AND pr.subcategory IN ('cracked_corn', 'soybean_meal')
           ELSE pr.id = ANY (string_to_array(:'product_ids', ',')::uuid[]) END
ORDER BY pr.subcategory, pr.id;

\echo
\echo '=== 2. Resumo por produto e mês (tickets de SAÍDA) e como as contas a receber foram achadas ==='
WITH products AS (
  SELECT pr.id, pr.subcategory
  FROM inventory.products pr
  WHERE pr.company_id = :'company_id'::uuid
    AND CASE WHEN :'product_ids' = ''
             THEN pr.category <> 'grain' AND pr.subcategory IN ('cracked_corn', 'soybean_meal')
             ELSE pr.id = ANY (string_to_array(:'product_ids', ',')::uuid[]) END
),
tk AS (
  SELECT t.id,
         t.company_id,
         t.scale_code,
         t.second_weighing_at,
         t.final_weight_grams,
         k.stock_status,
         k.stock_movement_id,
         coalesce(ml.product_id, pa.product_id) AS product_id,
         ml.movement_id IS NOT NULL AS tem_linha,
         ml.owner_id,
         coalesce(m.counterparty_id, cu.partner_id) AS destino_id
  FROM weighing.tickets t
  LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  LEFT JOIN weighing.ticket_products tpr ON tpr.ticket_id = t.id
  LEFT JOIN weighing.product_aliases pa ON pa.id = tpr.alias_id AND pa.company_id = t.company_id
  LEFT JOIN inventory.movement_lines ml
    ON ml.movement_id = k.stock_movement_id
   AND ml.company_id = t.company_id
   AND ml.line = 1
  LEFT JOIN inventory.movements m ON m.id = k.stock_movement_id AND m.company_id = t.company_id
  LEFT JOIN LATERAL (
    SELECT a.partner_id
    FROM weighing.ticket_participants tp
    JOIN weighing.participant_aliases a ON a.id = tp.alias_id AND a.company_id = t.company_id
    WHERE tp.ticket_id = t.id
      AND tp.partner_type = 'customer'
    LIMIT 1
  ) cu ON true
  WHERE t.company_id = :'company_id'::uuid
    AND t.direction = 'outbound'
    AND t.deleted_at IS NULL
),
tickets AS (
  SELECT tk.*
  FROM tk
  WHERE tk.product_id IN (SELECT id FROM products)
),
links AS (
  SELECT t.*,
         EXISTS (SELECT 1 FROM finance.sales s
                 WHERE s.company_id = t.company_id
                   AND s.status NOT IN ('canceled', 'reverted')
                   AND (s.ticket_id = t.id
                        OR s.movement_id IN (SELECT mv.id FROM inventory.movements mv
                                             WHERE mv.company_id = t.company_id
                                               AND mv.origin = 'ticket'
                                               AND mv.origin_id = t.id))) AS venda,
         EXISTS (SELECT 1 FROM finance.sales s
                 JOIN finance.titles x
                   ON x.company_id = s.company_id
                  AND x.origin = 'sale'
                  AND x.origin_id = s.id
                  AND x.kind = 'receivable'
                  AND x.deleted_at IS NULL
                 WHERE s.company_id = t.company_id
                   AND (s.ticket_id = t.id
                        OR s.movement_id IN (SELECT mv.id FROM inventory.movements mv
                                             WHERE mv.company_id = t.company_id
                                               AND mv.origin = 'ticket'
                                               AND mv.origin_id = t.id))) AS conta_da_venda,
         EXISTS (SELECT 1 FROM finance.titles x
                 WHERE x.company_id = t.company_id
                   AND x.kind = 'receivable'
                   AND x.deleted_at IS NULL
                   AND x.origin IN ('sale', 'manual')
                   AND btrim(t.scale_code) <> ''
                   AND position(t.scale_code IN x.description) > 0
                   AND x.description ~ ('(^|[^[:alnum:]])'
                                        || regexp_replace(t.scale_code, '([^[:alnum:]])', E'\\\\\\1', 'g')
                                        || '($|[^[:alnum:]])')) AS conta_cita_o_ticket,
         EXISTS (SELECT 1 FROM finance.withdrawals w
                 JOIN finance.titles x
                   ON x.company_id = w.company_id
                  AND x.origin = 'withdrawal'
                  AND x.origin_id = w.id
                  AND x.kind = 'receivable'
                  AND x.deleted_at IS NULL
                 WHERE w.company_id = t.company_id
                   AND (w.ticket_id = t.id
                        OR w.movement_id IN (SELECT mv.id FROM inventory.movements mv
                                             WHERE mv.company_id = t.company_id
                                               AND mv.origin = 'ticket'
                                               AND mv.origin_id = t.id))) AS conta_da_retirada,
         :sql_servico AS conta_de_servico,
         :sql_falta AS conta_de_cobranca_de_falta
  FROM tickets t
),
classified AS (
  SELECT l.*,
         (l.conta_da_venda OR l.conta_cita_o_ticket OR l.conta_da_retirada
          OR coalesce(l.conta_de_servico, false) OR coalesce(l.conta_de_cobranca_de_falta, false)) AS com_conta,
         CASE WHEN l.stock_status IN ('posted', 'reversal_requested') THEN 'lancado'
              WHEN l.stock_status = 'reverted' THEN 'estornado'
              WHEN l.stock_status = 'rejected' THEN 'recusado'
              WHEN l.stock_status = 'awaiting_links' THEN 'aguardando'
              ELSE 'outro' END AS situacao,
         to_char(l.second_weighing_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM') AS mes
  FROM links l
)
SELECT CASE WHEN GROUPING(c.product_id) = 1 THEN 'TOTAL GERAL'
            WHEN GROUPING(c.mes) = 1 THEN 'TOTAL do produto'
            ELSE 'mês' END AS linha,
       c.product_id AS produto_id,
       CASE WHEN GROUPING(c.mes) = 1 THEN NULL ELSE coalesce(c.mes, '(sem 2ª pesagem)') END AS mes,
       count(*) FILTER (WHERE c.situacao = 'lancado') AS lancados,
       count(*) FILTER (WHERE c.situacao = 'estornado') AS estornados,
       count(*) FILTER (WHERE c.situacao = 'recusado') AS recusados,
       count(*) FILTER (WHERE c.situacao = 'aguardando') AS aguardando_vinculo,
       count(*) FILTER (WHERE c.situacao = 'outro') AS outros,
       count(*) AS tickets,
       (sum(c.final_weight_grams) / 1000.0)::numeric(16, 3) AS kg,
       count(*) FILTER (WHERE c.stock_movement_id IS NOT NULL) AS com_movimento,
       count(*) FILTER (WHERE c.com_conta) AS com_conta_a_receber,
       (coalesce(sum(c.final_weight_grams) FILTER (WHERE c.com_conta), 0) / 1000.0)::numeric(16, 3) AS kg_com_conta,
       count(*) FILTER (WHERE NOT c.com_conta) AS sem_conta_a_receber,
       (coalesce(sum(c.final_weight_grams) FILTER (WHERE NOT c.com_conta), 0) / 1000.0)::numeric(16, 3) AS kg_sem_conta,
       count(*) FILTER (WHERE c.conta_da_venda) AS por_venda,
       count(*) FILTER (WHERE c.venda AND NOT c.conta_da_venda) AS venda_sem_titulo_proprio,
       count(*) FILTER (WHERE c.conta_cita_o_ticket) AS por_descricao,
       count(*) FILTER (WHERE c.conta_da_retirada) AS por_retirada,
       CASE WHEN :'tem_extratos' THEN count(*) FILTER (WHERE c.conta_de_servico) END AS por_extrato_de_servico,
       CASE WHEN :'tem_cobrancas_falta' THEN count(*) FILTER (WHERE c.conta_de_cobranca_de_falta) END AS por_cobranca_de_falta
FROM classified c
GROUP BY GROUPING SETS ((c.product_id, c.mes), (c.product_id), ())
ORDER BY GROUPING(c.product_id), c.product_id, GROUPING(c.mes), c.mes;
\echo 'por_*: em quantos tickets a conta a receber foi achada de cada forma (um ticket pode contar em mais de uma); venda_sem_titulo_proprio não conta como conta a receber. Vazio em por_extrato_de_servico ou por_cobranca_de_falta: não lido (seção 1).'

\echo
\echo '=== 3. Tickets de saída removidos na balança (não entram nas seções 2 e 4) ==='
WITH products AS (
  SELECT pr.id
  FROM inventory.products pr
  WHERE pr.company_id = :'company_id'::uuid
    AND CASE WHEN :'product_ids' = ''
             THEN pr.category <> 'grain' AND pr.subcategory IN ('cracked_corn', 'soybean_meal')
             ELSE pr.id = ANY (string_to_array(:'product_ids', ',')::uuid[]) END
)
SELECT count(*) AS removidos_na_balanca,
       (coalesce(sum(t.final_weight_grams), 0) / 1000.0)::numeric(16, 3) AS kg
FROM weighing.tickets t
LEFT JOIN weighing.ticket_products tpr ON tpr.ticket_id = t.id
LEFT JOIN weighing.product_aliases pa ON pa.id = tpr.alias_id AND pa.company_id = t.company_id
WHERE t.company_id = :'company_id'::uuid
  AND t.direction = 'outbound'
  AND t.deleted_at IS NOT NULL
  AND (pa.product_id IN (SELECT id FROM products)
       OR EXISTS (SELECT 1 FROM inventory.movements m
                  JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
                  WHERE m.company_id = t.company_id
                    AND m.origin = 'ticket'
                    AND m.origin_id = t.id
                    AND l.product_id IN (SELECT id FROM products)));

\echo
\echo '=== 4. Lista dos tickets (no máximo 500, mais antigos primeiro; a última linha diz se foi cortada) ==='
WITH products AS (
  SELECT pr.id, pr.subcategory
  FROM inventory.products pr
  WHERE pr.company_id = :'company_id'::uuid
    AND CASE WHEN :'product_ids' = ''
             THEN pr.category <> 'grain' AND pr.subcategory IN ('cracked_corn', 'soybean_meal')
             ELSE pr.id = ANY (string_to_array(:'product_ids', ',')::uuid[]) END
),
tk AS (
  SELECT t.id,
         t.company_id,
         t.scale_code,
         t.second_weighing_at,
         t.final_weight_grams,
         k.stock_status,
         k.stock_movement_id,
         coalesce(ml.product_id, pa.product_id) AS product_id,
         ml.movement_id IS NOT NULL AS tem_linha,
         ml.owner_id,
         coalesce(m.counterparty_id, cu.partner_id) AS destino_id
  FROM weighing.tickets t
  LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  LEFT JOIN weighing.ticket_products tpr ON tpr.ticket_id = t.id
  LEFT JOIN weighing.product_aliases pa ON pa.id = tpr.alias_id AND pa.company_id = t.company_id
  LEFT JOIN inventory.movement_lines ml
    ON ml.movement_id = k.stock_movement_id
   AND ml.company_id = t.company_id
   AND ml.line = 1
  LEFT JOIN inventory.movements m ON m.id = k.stock_movement_id AND m.company_id = t.company_id
  LEFT JOIN LATERAL (
    SELECT a.partner_id
    FROM weighing.ticket_participants tp
    JOIN weighing.participant_aliases a ON a.id = tp.alias_id AND a.company_id = t.company_id
    WHERE tp.ticket_id = t.id
      AND tp.partner_type = 'customer'
    LIMIT 1
  ) cu ON true
  WHERE t.company_id = :'company_id'::uuid
    AND t.direction = 'outbound'
    AND t.deleted_at IS NULL
),
tickets AS (
  SELECT tk.*
  FROM tk
  WHERE tk.product_id IN (SELECT id FROM products)
),
links AS (
  SELECT t.*,
         EXISTS (SELECT 1 FROM finance.sales s
                 WHERE s.company_id = t.company_id
                   AND s.status NOT IN ('canceled', 'reverted')
                   AND (s.ticket_id = t.id
                        OR s.movement_id IN (SELECT mv.id FROM inventory.movements mv
                                             WHERE mv.company_id = t.company_id
                                               AND mv.origin = 'ticket'
                                               AND mv.origin_id = t.id))) AS venda,
         EXISTS (SELECT 1 FROM finance.sales s
                 JOIN finance.titles x
                   ON x.company_id = s.company_id
                  AND x.origin = 'sale'
                  AND x.origin_id = s.id
                  AND x.kind = 'receivable'
                  AND x.deleted_at IS NULL
                 WHERE s.company_id = t.company_id
                   AND (s.ticket_id = t.id
                        OR s.movement_id IN (SELECT mv.id FROM inventory.movements mv
                                             WHERE mv.company_id = t.company_id
                                               AND mv.origin = 'ticket'
                                               AND mv.origin_id = t.id))) AS conta_da_venda,
         EXISTS (SELECT 1 FROM finance.titles x
                 WHERE x.company_id = t.company_id
                   AND x.kind = 'receivable'
                   AND x.deleted_at IS NULL
                   AND x.origin IN ('sale', 'manual')
                   AND btrim(t.scale_code) <> ''
                   AND position(t.scale_code IN x.description) > 0
                   AND x.description ~ ('(^|[^[:alnum:]])'
                                        || regexp_replace(t.scale_code, '([^[:alnum:]])', E'\\\\\\1', 'g')
                                        || '($|[^[:alnum:]])')) AS conta_cita_o_ticket,
         EXISTS (SELECT 1 FROM finance.withdrawals w
                 JOIN finance.titles x
                   ON x.company_id = w.company_id
                  AND x.origin = 'withdrawal'
                  AND x.origin_id = w.id
                  AND x.kind = 'receivable'
                  AND x.deleted_at IS NULL
                 WHERE w.company_id = t.company_id
                   AND (w.ticket_id = t.id
                        OR w.movement_id IN (SELECT mv.id FROM inventory.movements mv
                                             WHERE mv.company_id = t.company_id
                                               AND mv.origin = 'ticket'
                                               AND mv.origin_id = t.id))) AS conta_da_retirada,
         :sql_servico AS conta_de_servico,
         :sql_falta AS conta_de_cobranca_de_falta
  FROM tickets t
),
classified AS (
  SELECT l.*,
         (l.conta_da_venda OR l.conta_cita_o_ticket OR l.conta_da_retirada
          OR coalesce(l.conta_de_servico, false) OR coalesce(l.conta_de_cobranca_de_falta, false)) AS com_conta,
         CASE WHEN l.stock_status IN ('posted', 'reversal_requested') THEN 'lancado'
              WHEN l.stock_status = 'reverted' THEN 'estornado'
              WHEN l.stock_status = 'rejected' THEN 'recusado'
              WHEN l.stock_status = 'awaiting_links' THEN 'aguardando'
              ELSE 'outro' END AS situacao,
         to_char(l.second_weighing_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM') AS mes
  FROM links l
),
ranked AS (
  SELECT c.*,
         row_number() OVER (ORDER BY c.second_weighing_at, c.id) AS rn,
         count(*) OVER () AS total
  FROM classified c
)
SELECT r.rn AS n,
       r.scale_code AS ticket,
       (r.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::date AS data_brasilia,
       (r.final_weight_grams / 1000.0)::numeric(14, 3) AS kg,
       r.situacao,
       r.product_id AS produto_id,
       r.destino_id AS destino_parceiro_id,
       CASE WHEN NOT r.tem_linha THEN 'sem movimento'
            WHEN r.owner_id IS NULL THEN 'estoque próprio'
            ELSE 'parceiro' END AS dono_da_linha,
       r.owner_id AS dono_parceiro_id,
       CASE WHEN r.com_conta THEN 'com conta a receber' ELSE 'sem conta a receber' END AS conta,
       concat_ws(', ',
                 CASE WHEN r.conta_da_venda THEN 'venda' END,
                 CASE WHEN r.venda AND NOT r.conta_da_venda THEN 'venda sem título próprio' END,
                 CASE WHEN r.conta_cita_o_ticket THEN 'descrição cita o ticket' END,
                 CASE WHEN r.conta_da_retirada THEN 'retirada' END,
                 CASE WHEN r.conta_de_servico THEN 'extrato de serviço' END,
                 CASE WHEN r.conta_de_cobranca_de_falta THEN 'cobrança de falta' END) AS como,
       r.id AS ticket_id
FROM ranked r
WHERE r.rn <= 500
UNION ALL
SELECT NULL,
       CASE WHEN coalesce(max(r.total), 0) > 500
            THEN 'Lista cortada: mostrados 500 de ' || max(r.total) || ' tickets.'
            ELSE 'Lista completa: ' || coalesce(max(r.total), 0) || ' ticket(s).' END,
       NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL
FROM ranked r
ORDER BY 1 NULLS LAST;

ROLLBACK;
