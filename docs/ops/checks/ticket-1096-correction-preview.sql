-- Ticket 1096 correction: read-only preview (DF-5, spec #127 inventory-reality, F4, Q-25).
-- Ticket 1096 (outbound, 180 kg of "Semente de Soja", 17/11/2026) was the Fazenda's leftover
-- planting seed sold to P3; the Cerealista only weighed and loaded it. It was posted as P3's own
-- withdrawal (P3 as the ticket's Producer, so as the stock's owner), and its receivable of
-- R$ 2.212,20 was typed by hand in the Cerealista. The user decided (2026-12-15): the receivable
-- is the Fazenda's (customer P3), the 180 kg leave the Fazenda's seed, P3's balance returns to its
-- value before the ticket, nothing is deleted.
-- This script reads the ticket, P3's balance, the Fazenda's seed in both places it can be (its
-- record's balance at the Cerealista, and its own stock in the Fazenda company), the receivable,
-- and what the Fazenda already has (P3's record, income categories, receivables), and prints the
-- steps of each option with their before and after. Nothing is applied. No UPDATE is ever derived
-- from this output; the fix runs only through the application's use cases, after the user's
-- "pode aplicar" (plan: docs/ops/fixes/ticket-1096-2026-12.md).
--
-- How to run (psql 12 or later), on the user's own machine (never on the agent server), as the
-- dedicated read-only role scvc_dryrun_1096, whose CREATE ROLE, minimum grants, read-only and log
-- settings and drop step are in docs/ops/fixes/ticket-1096-2026-12.md (Técnico, Prévia). Do not
-- run it during a deploy or a migration. Keep the password off the command line: ~/.pgpass
-- (mode 0600) or a service entry (service=<name>). Write the output straight to a 0600 file.
--   psql -X -v ON_ERROR_STOP=1 \
--     -v company_id=<uuid of the Cerealista in party.companies> \
--     -v farm_company_id=<uuid of the Fazenda in party.companies> \
--     -v ticket_code=1096   (or -v ticket_id=<uuid of the ticket>) \
--     [-v valor_rs=2212,20] [-v title_id=<uuid of the receivable, when several match>] \
--     -f docs/ops/checks/ticket-1096-correction-preview.sql "service=<name>"
--   A missing or invalid variable, a ticket code matching more than one ticket, or a ticket not of
--   this company stops the script with a message and exit code 3 before anything else is read.
--
-- The output lists ids, names, amounts and descriptions: it is for the user's eyes only. It stays
-- in a mode 0600 file on the user's machine, never in the repository or on the agent server.
-- Paste into the conversation only the sections and columns the plan names (ids, scale codes and
-- figures, never people's or companies' names). Partner documents (CPF/CNPJ) are compared, never
-- printed.
--
-- Read-only: one BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY (every section reads
-- the same snapshot), closed by ROLLBACK; a stop raises inside that transaction, so it ends rolled
-- back too. No CREATE, no temp table, no write. For its transaction only: statement_timeout 60s,
-- lock_timeout 2s, TimeZone UTC, DateStyle ISO. Ticket and movement times in Brasília time.
-- Quantities in kg (grams / 1000); amounts in R$ (cents / 100).
-- Every read of the Cerealista is filtered by company_id. The Fazenda (farm_company_id) is read
-- only when a party.company_links row joins the two companies (the Fazenda as farm, this company
-- as grain merchant) AND both have a common active owner (the same user, not removed in
-- party.users, role owner and not removed in party.members of both, the Fazenda not removed in
-- party.companies). Otherwise every Fazenda section prints "Fazenda não lida" and
-- nothing of it is read.
--
-- Terms:
--   P3: the owner of the ticket's current (or last) stock line, i.e. the partner the ticket took
--     the seed from; the receivable's partner in the Cerealista.
--   the Fazenda's record here: the partner of the company_links row, or a partner of this company
--     with the Fazenda's document (digits only).
--   P3 in the Fazenda: a partner of the Fazenda with P3's document (digits only).
--   Option A ("pesagem avulsa"): the ticket stops moving the Cerealista's stock (revert, then
--     correct it to pesagem avulsa); the Fazenda records the exit of its own seed and the
--     receivable. Option B: the ticket stays in the Cerealista's stock with the Fazenda's record as
--     Producer (revert, correct the Producer, repost); the receivable moves to the Fazenda.
--
-- Sections, in order:
--   1  Execução e o ticket.
--   2  Lançamento do ticket no estoque (movements and reversals, owner of each line).
--   3  Saldo de P3 neste produto: now, without this ticket, other movements.
--   4  Códigos da balança do ticket: the Fazenda's Producer codes and P3's Customer codes.
--   5  Semente da Fazenda: 5a its record's balance at the Cerealista; 5b its own stock.
--   6  A conta a receber na Cerealista (candidates, installments, settlements, documents).
--   7  Na Fazenda: P3's record, income categories, receivables already there.
--   8  Outros registros ligados ao ticket (freight, sale, withdrawal, service links).
--   9  Prévia: the steps of options A and B, each with before and after.
--   10 Verificações: ok / FALHA / decidir, and the recommended option.
--   11 Conferência depois de aplicar (run again after the fix).

\set ON_ERROR_STOP on
\set QUIET on
\pset footer off
\pset pager off
\pset null ''

\if :{?company_id}
\else
\set company_id ''
\endif
\if :{?farm_company_id}
\else
\set farm_company_id ''
\endif
\if :{?ticket_id}
\else
\set ticket_id ''
\endif
\if :{?ticket_code}
\else
\set ticket_code ''
\endif
\if :{?valor_rs}
\else
\set valor_rs '2212,20'
\endif
\if :{?title_id}
\else
\set title_id ''
\endif

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '2s';
SET LOCAL TimeZone = 'UTC';
SET LOCAL DateStyle = 'ISO, YMD';
SET LOCAL idle_in_transaction_session_timeout = '600s';

SELECT :'company_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND :'farm_company_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND lower(:'company_id') <> lower(:'farm_company_id')
       AND (:'ticket_id' = ''
            OR :'ticket_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$')
       AND (:'ticket_code' = '' OR :'ticket_code' ~ '^[0-9A-Za-z._/-]{1,40}$')
       AND (:'ticket_id' <> '' OR :'ticket_code' <> '')
       AND (:'title_id' = ''
            OR :'title_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$')
       AND :'valor_rs' ~ '^[0-9]{1,12}([.,][0-9]{1,2})?$' AS entrada_ok \gset

\if :entrada_ok
\else
\echo 'Informe company_id e farm_company_id (uuids diferentes), ticket_id (uuid) ou ticket_code (letras, dígitos, . _ / -), e, se quiser, valor_rs (como 2212,20) e title_id (uuid). Nada foi lido.'
DO $$ BEGIN RAISE EXCEPTION 'Prévia interrompida: veja a mensagem acima.'; END $$;
\endif

SELECT ((replace(:'valor_rs', ',', '.')::numeric * 100)::bigint)::text AS valor_centavos \gset

SELECT count(*) AS achados,
       coalesce(min(t.id::text), '') AS tid
FROM weighing.tickets t
WHERE t.company_id = :'company_id'::uuid
  AND (t.id = nullif(:'ticket_id', '')::uuid OR (:'ticket_id' = '' AND t.scale_code = :'ticket_code')) \gset

SELECT :achados = 1 AS ticket_ok, :achados > 1 AS varios \gset

\if :varios
\echo 'Mais de um ticket com este código nesta companhia. Rode de novo com -v ticket_id=<id>:'
SELECT t.id AS ticket_id, s.name AS balanca, t.scale_code AS codigo, t.direction AS direcao,
       (t.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::timestamp(0) AS segunda_pesagem_brasilia,
       t.deleted_at IS NOT NULL AS removido
FROM weighing.tickets t
JOIN weighing.scales s ON s.id = t.scale_id AND s.company_id = t.company_id
WHERE t.company_id = :'company_id'::uuid
  AND t.scale_code = :'ticket_code'
ORDER BY t.second_weighing_at, t.id;
DO $$ BEGIN RAISE EXCEPTION 'Prévia interrompida: veja a mensagem acima.'; END $$;
\endif
\if :ticket_ok
\else
\echo 'Ticket não encontrado nesta companhia. Nada mais foi lido.'
DO $$ BEGIN RAISE EXCEPTION 'Prévia interrompida: veja a mensagem acima.'; END $$;
\endif

SELECT EXISTS (SELECT 1 FROM party.companies c WHERE c.id = :'farm_company_id'::uuid) AS fazenda_existe,
       EXISTS (SELECT 1 FROM party.company_links l
               WHERE l.farm_company_id = :'farm_company_id'::uuid
                 AND l.grain_merchant_company_id = :'company_id'::uuid) AS fazenda_ligada,
       EXISTS (SELECT 1
               FROM party.members a
               JOIN party.users u ON u.id = a.user_id AND u.deleted_at IS NULL
               JOIN party.members b
                 ON b.user_id = a.user_id
                AND b.company_id = :'farm_company_id'::uuid
                AND b.role = 'owner'
                AND b.deleted_at IS NULL
               JOIN party.companies o ON o.id = b.company_id AND o.deleted_at IS NULL
               WHERE a.company_id = :'company_id'::uuid
                 AND a.role = 'owner'
                 AND a.deleted_at IS NULL) AS dono_em_comum \gset
SELECT :'fazenda_existe'::boolean AND :'fazenda_ligada'::boolean AND :'dono_em_comum'::boolean AS fazenda_ok \gset

-- The ticket's facts, used by every section: the current or last ticket stock line.
WITH last_line AS (
  SELECT l.owner_id, l.product_id, l.quantity, m.id AS movement_id
  FROM inventory.movements m
  JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
  WHERE m.company_id = :'company_id'::uuid
    AND m.origin = 'ticket'
    AND m.origin_id = :'tid'::uuid
  ORDER BY m.created_at DESC, m.id DESC, l.line
  LIMIT 1
)
SELECT coalesce((SELECT owner_id::text FROM last_line), '') AS p3_id,
       coalesce((SELECT product_id::text FROM last_line), pa.product_id::text, '') AS produto_id,
       coalesce((SELECT abs(quantity)::text FROM last_line), t.final_weight_grams::text, '0') AS qtd_g,
       t.scale_id::text AS balanca_id,
       coalesce(pr.subcategory, '') AS cultura
FROM weighing.tickets t
LEFT JOIN weighing.ticket_products tp ON tp.ticket_id = t.id
LEFT JOIN weighing.product_aliases pa ON pa.id = tp.alias_id AND pa.company_id = t.company_id
LEFT JOIN inventory.products pr
  ON pr.company_id = t.company_id
 AND pr.id = coalesce((SELECT product_id FROM last_line), pa.product_id)
WHERE t.id = :'tid'::uuid
  AND t.company_id = :'company_id'::uuid \gset

SELECT :'p3_id' <> '' AS tem_p3, :'produto_id' <> '' AS tem_produto \gset
\if :tem_p3
\else
\set p3_id '00000000-0000-0000-0000-000000000000'
\endif
\if :tem_produto
\else
\set produto_id '00000000-0000-0000-0000-000000000000'
\endif

-- The receivable in the Cerealista: the given title_id, or the single manual receivable of P3 (or
-- of the ticket's customer) with the given amount.
WITH customer AS (
  SELECT a.partner_id AS id
  FROM weighing.ticket_participants tp
  JOIN weighing.participant_aliases a ON a.id = tp.alias_id AND a.company_id = :'company_id'::uuid
  WHERE tp.ticket_id = :'tid'::uuid AND tp.partner_type = 'customer' AND a.partner_id IS NOT NULL
),
candidates AS (
  SELECT x.id
  FROM finance.titles x
  WHERE x.company_id = :'company_id'::uuid
    AND x.kind = 'receivable'
    AND x.deleted_at IS NULL
    AND (x.partner_id = :'p3_id'::uuid OR x.partner_id IN (SELECT id FROM customer))
    AND (SELECT sum(i.amount) FROM finance.installments i WHERE i.title_id = x.id)::text = :'valor_centavos'
)
SELECT CASE WHEN :'title_id' <> '' THEN
              coalesce((SELECT x.id::text FROM finance.titles x
                        WHERE x.id = nullif(:'title_id', '')::uuid
                          AND x.company_id = :'company_id'::uuid
                          AND x.kind = 'receivable'), '')
            WHEN (SELECT count(*) FROM candidates) = 1 THEN (SELECT id::text FROM candidates)
            ELSE '' END AS cid,
       (SELECT count(*) FROM candidates) AS candidatas \gset

SELECT :'cid' <> '' AS tem_conta \gset
\if :tem_conta
\else
\set cid '00000000-0000-0000-0000-000000000000'
\endif

\echo
\echo '=== 1. Execução e o ticket ==='
SELECT now()::timestamp(0) AS executado_em_utc,
       current_database() AS banco,
       c.name AS cerealista,
       f.name AS fazenda,
       CASE WHEN NOT :'fazenda_existe'::boolean THEN 'Fazenda não encontrada: não lida'
            WHEN NOT :'fazenda_ligada'::boolean THEN 'Fazenda não ligada a esta cerealista: não lida'
            WHEN NOT :'dono_em_comum'::boolean THEN 'Fazenda sem dono em comum: não lida'
            ELSE 'lida' END AS leitura_da_fazenda
FROM party.companies c
LEFT JOIN party.companies f ON f.id = :'farm_company_id'::uuid AND :'fazenda_ok'::boolean
WHERE c.id = :'company_id'::uuid;

SELECT t.id AS ticket_id,
       s.name AS balanca,
       t.scale_code AS codigo,
       CASE t.direction WHEN 'inbound' THEN 'Entrada' ELSE 'Saída' END AS direcao,
       (t.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::timestamp(0) AS segunda_pesagem_brasilia,
       (t.final_weight_grams / 1000.0)::numeric(14, 3) AS final_kg,
       t.third_party AS pesagem_avulsa,
       t.deleted_at IS NOT NULL AS removido,
       k.stock_status AS situacao_no_estoque,
       k.stock_rejection AS recusa,
       (k.negative_balance_grams / 1000.0)::numeric(14, 3) AS saldo_negativo_kg_registrado,
       coalesce(tp.name, pa.name) AS produto_na_balanca,
       pr.name AS produto,
       pr.category AS categoria,
       pr.subcategory AS cultura,
       (SELECT count(*) FROM weighing.ticket_corrections tc WHERE tc.ticket_id = t.id) AS correcoes
FROM weighing.tickets t
JOIN weighing.scales s ON s.id = t.scale_id AND s.company_id = t.company_id
LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
LEFT JOIN weighing.ticket_products tp ON tp.ticket_id = t.id
LEFT JOIN weighing.product_aliases pa ON pa.id = tp.alias_id AND pa.company_id = t.company_id
LEFT JOIN inventory.products pr ON pr.id = :'produto_id'::uuid AND pr.company_id = t.company_id
WHERE t.id = :'tid'::uuid
  AND t.company_id = :'company_id'::uuid;

\echo '--- Participantes ---'
SELECT CASE tp.partner_type WHEN 'producer' THEN 'Produtor (dono do estoque)'
                            WHEN 'customer' THEN 'Cliente (comprador)'
                            WHEN 'carrier' THEN 'Transportadora'
                            WHEN 'grain_merchant' THEN 'Cerealista'
                            WHEN 'driver' THEN 'Motorista'
                            ELSE tp.partner_type END AS papel,
       a.external_id AS codigo,
       coalesce(tp.name, a.name) AS nome_na_balanca,
       CASE WHEN a.own_stock THEN 'estoque próprio da companhia'
            WHEN a.partner_id IS NULL THEN '(código sem vínculo)'
            ELSE p.name END AS vinculado_a,
       a.partner_id = :'p3_id'::uuid AS e_p3
FROM weighing.ticket_participants tp
JOIN weighing.participant_aliases a ON a.id = tp.alias_id AND a.company_id = :'company_id'::uuid
LEFT JOIN party.partners p ON p.id = a.partner_id AND p.company_id = a.company_id
WHERE tp.ticket_id = :'tid'::uuid
ORDER BY tp.partner_type;

\echo
\echo '=== 2. Lançamento do ticket no estoque (movimentos e estornos) ==='
WITH ticket_movements AS (
  SELECT m.*
  FROM inventory.movements m
  WHERE m.company_id = :'company_id'::uuid AND m.origin = 'ticket' AND m.origin_id = :'tid'::uuid
  UNION ALL
  SELECT r.*
  FROM inventory.movements r
  JOIN inventory.movements m
    ON m.id = r.origin_id AND m.company_id = r.company_id
   AND m.origin = 'ticket' AND m.origin_id = :'tid'::uuid
  WHERE r.company_id = :'company_id'::uuid AND r.origin = 'reversal'
)
SELECT m.id AS movimento_id,
       CASE m.kind WHEN 'entry' THEN 'Entrada' WHEN 'exit' THEN 'Saída' WHEN 'reversal' THEN 'Estorno'
                   ELSE m.kind END AS tipo,
       (m.occurred_at AT TIME ZONE 'America/Sao_Paulo')::timestamp(0) AS ocorreu_brasilia,
       m.id = (SELECT k.stock_movement_id FROM weighing.ticket_stock k WHERE k.ticket_id = :'tid'::uuid) AS atual,
       CASE WHEN l.owner_id IS NULL THEN 'ESTOQUE PRÓPRIO da companhia'
            ELSE coalesce(o.name, '(não encontrado)') END AS dono,
       l.owner_id = :'p3_id'::uuid AS e_p3,
       pr.name AS produto,
       coalesce(h.name, 'sem safra') AS safra,
       (l.quantity / 1000.0)::numeric(14, 3) AS kg,
       (l.cost / 100.0)::numeric(16, 2) AS custo_rs,
       cp.name AS contraparte
FROM ticket_movements m
JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
LEFT JOIN inventory.products pr ON pr.id = l.product_id AND pr.company_id = l.company_id
LEFT JOIN party.partners o ON o.id = l.owner_id AND o.company_id = l.company_id
LEFT JOIN party.partners cp ON cp.id = m.counterparty_id AND cp.company_id = m.company_id
LEFT JOIN inventory.harvests h ON h.id = l.harvest_id AND h.company_id = l.company_id
ORDER BY m.occurred_at, m.created_at, m.id, l.line;

\echo
\echo '=== 3. Saldo de P3 neste produto (na Cerealista) ==='
WITH ticket_lines AS (
  SELECT l.quantity
  FROM inventory.movements m
  JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
  WHERE m.company_id = :'company_id'::uuid
    AND l.owner_id = :'p3_id'::uuid
    AND l.product_id = :'produto_id'::uuid
    AND ((m.origin = 'ticket' AND m.origin_id = :'tid'::uuid)
         OR (m.origin = 'reversal' AND m.origin_id IN (SELECT x.id FROM inventory.movements x
                                                       WHERE x.company_id = :'company_id'::uuid
                                                         AND x.origin = 'ticket'
                                                         AND x.origin_id = :'tid'::uuid)))
),
other_lines AS (
  SELECT count(*) AS n, coalesce(sum(l.quantity), 0) AS q
  FROM inventory.movements m
  JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
  WHERE m.company_id = :'company_id'::uuid
    AND l.owner_id = :'p3_id'::uuid
    AND l.product_id = :'produto_id'::uuid
    AND NOT ((m.origin = 'ticket' AND m.origin_id = :'tid'::uuid)
             OR (m.origin = 'reversal' AND m.origin_id IN (SELECT x.id FROM inventory.movements x
                                                           WHERE x.company_id = :'company_id'::uuid
                                                             AND x.origin = 'ticket'
                                                             AND x.origin_id = :'tid'::uuid)))
)
SELECT p.name AS parceiro,
       (coalesce((SELECT sum(b.quantity) FROM inventory.stock_balances b
                  WHERE b.company_id = :'company_id'::uuid AND b.owner_id = :'p3_id'::uuid
                    AND b.product_id = :'produto_id'::uuid), 0) / 1000.0)::numeric(14, 3) AS saldo_hoje_kg,
       (coalesce((SELECT sum(quantity) FROM ticket_lines), 0) / 1000.0)::numeric(14, 3) AS efeito_do_ticket_hoje_kg,
       ((coalesce((SELECT sum(b.quantity) FROM inventory.stock_balances b
                   WHERE b.company_id = :'company_id'::uuid AND b.owner_id = :'p3_id'::uuid
                     AND b.product_id = :'produto_id'::uuid), 0)
         - coalesce((SELECT sum(quantity) FROM ticket_lines), 0)) / 1000.0)::numeric(14, 3) AS saldo_sem_o_ticket_kg,
       (SELECT n FROM other_lines) AS outros_movimentos,
       ((SELECT q FROM other_lines) / 1000.0)::numeric(14, 3) AS outros_movimentos_kg
FROM party.partners p
WHERE p.id = :'p3_id'::uuid AND p.company_id = :'company_id'::uuid;

\echo
\echo '=== 4. Códigos da balança do ticket (a correção só escolhe códigos desta balança) ==='
WITH farm_records AS (
  SELECT l.partner_id AS id
  FROM party.company_links l
  WHERE l.farm_company_id = :'farm_company_id'::uuid AND l.grain_merchant_company_id = :'company_id'::uuid
    AND :'fazenda_ok'::boolean
  UNION
  SELECT p.id
  FROM party.partners p
  JOIN party.companies f ON f.id = :'farm_company_id'::uuid
  WHERE p.company_id = :'company_id'::uuid
    AND :'fazenda_ok'::boolean
    AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') <> ''
    AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = regexp_replace(f.document, '\D', '', 'g')
)
SELECT CASE WHEN a.partner_id IN (SELECT id FROM farm_records) THEN 'Fazenda' ELSE 'P3' END AS de_quem,
       CASE a.partner_type WHEN 'producer' THEN 'Produtor' WHEN 'customer' THEN 'Cliente' ELSE a.partner_type END AS papel,
       a.external_id AS codigo,
       a.name AS nome_na_balanca,
       p.name AS vinculado_a,
       p.deleted_at IS NOT NULL AS cadastro_removido,
       a.id AS alias_id
FROM weighing.participant_aliases a
JOIN party.partners p ON p.id = a.partner_id AND p.company_id = a.company_id
WHERE a.company_id = :'company_id'::uuid
  AND a.scale_id = :'balanca_id'::uuid
  AND NOT a.own_stock
  AND ((a.partner_id IN (SELECT id FROM farm_records) AND a.partner_type = 'producer')
       OR (a.partner_id = :'p3_id'::uuid AND a.partner_type = 'customer'))
ORDER BY 1, 2, a.external_id;

\echo
\echo '=== 5a. Semente da Fazenda guardada na Cerealista (saldo do cadastro da Fazenda aqui) ==='
WITH farm_records AS (
  SELECT l.partner_id AS id
  FROM party.company_links l
  WHERE l.farm_company_id = :'farm_company_id'::uuid AND l.grain_merchant_company_id = :'company_id'::uuid
    AND :'fazenda_ok'::boolean
  UNION
  SELECT p.id
  FROM party.partners p
  JOIN party.companies f ON f.id = :'farm_company_id'::uuid
  WHERE p.company_id = :'company_id'::uuid
    AND :'fazenda_ok'::boolean
    AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') <> ''
    AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = regexp_replace(f.document, '\D', '', 'g')
)
SELECT o.name AS cadastro_da_fazenda,
       o.deleted_at IS NOT NULL AS removido,
       pr.name AS produto,
       pr.id = :'produto_id'::uuid AS e_o_produto_do_ticket,
       (b.quantity / 1000.0)::numeric(14, 3) AS saldo_kg
FROM inventory.stock_balances b
JOIN inventory.products pr ON pr.id = b.product_id AND pr.company_id = b.company_id
JOIN party.partners o ON o.id = b.owner_id AND o.company_id = b.company_id
WHERE b.company_id = :'company_id'::uuid
  AND b.owner_id IN (SELECT id FROM farm_records)
  AND pr.category = 'seed'
  AND pr.subcategory = :'cultura'
  AND b.quantity <> 0
ORDER BY o.name, pr.name;
\echo 'Se não houver linhas: a Fazenda não tem semente desta cultura guardada na Cerealista.'

\echo
\echo '=== 5b. Semente no estoque próprio da Fazenda (na companhia da Fazenda) ==='
\if :fazenda_ok
SELECT pr.name AS produto,
       pr.id AS produto_id,
       pr.unit AS unidade,
       pr.deleted_at IS NOT NULL AS removido,
       (coalesce(b.quantity, 0) / 1000.0)::numeric(14, 3) AS saldo_kg,
       (coalesce(b.value, 0) / 100.0)::numeric(16, 2) AS valor_rs,
       CASE WHEN coalesce(b.quantity, 0) > 0
            THEN (b.value / 100.0 / (b.quantity / 1000.0))::numeric(14, 4) END AS custo_medio_rs_kg,
       (SELECT string_agg(x.origin || ' ' || x.kind || ': ' || x.n || ' (' || (x.q / 1000.0)::numeric(14, 3) || ' kg)', '; '
                          ORDER BY x.origin, x.kind)
        FROM (SELECT m.origin, m.kind, count(*) AS n, sum(l.quantity) AS q
              FROM inventory.movement_lines l
              JOIN inventory.movements m ON m.id = l.movement_id AND m.company_id = l.company_id
              WHERE l.company_id = pr.company_id AND l.product_id = pr.id AND l.owner_id IS NULL
              GROUP BY m.origin, m.kind) x) AS movimentos_por_origem
FROM inventory.products pr
LEFT JOIN inventory.stock_balances b
  ON b.company_id = pr.company_id AND b.product_id = pr.id AND b.owner_id IS NULL AND b.harvest_id IS NULL
WHERE pr.company_id = :'farm_company_id'::uuid
  AND pr.category = 'seed'
  AND pr.subcategory = :'cultura'
ORDER BY pr.deleted_at NULLS FIRST, pr.name;
\echo 'Se não houver linhas: a Fazenda não tem produto de semente desta cultura cadastrado.'
\else
\echo 'Fazenda não lida (veja a seção 1).'
\endif

\echo
\echo '=== 6. A conta a receber na Cerealista ==='
\echo 'Candidatas (a receber, de P3 ou do cliente do ticket, com o valor informado, não removidas):' :candidatas
SELECT x.id AS titulo_id,
       x.id = :'cid'::uuid AS escolhida,
       x.origin AS origem,
       p.name AS parceiro,
       c.name AS categoria,
       x.description AS descricao,
       ((SELECT sum(i.amount) FROM finance.installments i WHERE i.title_id = x.id) / 100.0)::numeric(16, 2) AS valor_rs,
       ((SELECT sum(i.amount - i.settled) FROM finance.installments i WHERE i.title_id = x.id) / 100.0)::numeric(16, 2) AS em_aberto_rs,
       x.created_at::date AS criada_em,
       x.deleted_at IS NOT NULL AS removida
FROM finance.titles x
LEFT JOIN party.partners p ON p.id = x.partner_id AND p.company_id = x.company_id
LEFT JOIN finance.categories c ON c.id = x.category_id AND c.company_id = x.company_id
WHERE x.company_id = :'company_id'::uuid
  AND x.kind = 'receivable'
  AND (x.id = :'cid'::uuid
       OR (x.deleted_at IS NULL
           AND x.partner_id = :'p3_id'::uuid
           AND (SELECT sum(i.amount) FROM finance.installments i WHERE i.title_id = x.id)::text = :'valor_centavos'))
ORDER BY x.created_at, x.id;
\if :tem_conta
\else
\echo 'Nenhuma conta escolhida: zero ou mais de uma candidata. Rode de novo com -v title_id=<id>.'
\endif

\echo '--- Parcelas da conta escolhida ---'
SELECT i.number AS parcela, i.due_on AS vencimento, (i.amount / 100.0)::numeric(16, 2) AS valor_rs,
       (i.settled / 100.0)::numeric(16, 2) AS pago_rs
FROM finance.installments i
JOIN finance.titles x ON x.id = i.title_id AND x.company_id = :'company_id'::uuid
WHERE i.title_id = :'cid'::uuid
ORDER BY i.number;

\echo '--- O que está ligado à conta escolhida ---'
SELECT (SELECT count(*) FROM finance.settlements s
        WHERE s.company_id = :'company_id'::uuid AND s.title_id = :'cid'::uuid AND s.deleted_at IS NULL) AS baixas,
       (SELECT count(*) FROM finance.settlements s
        WHERE s.company_id = :'company_id'::uuid AND s.title_id = :'cid'::uuid AND s.deleted_at IS NOT NULL) AS baixas_estornadas,
       (SELECT count(*) FROM finance.document_links d
        WHERE d.company_id = :'company_id'::uuid AND d.title_id = :'cid'::uuid AND d.unlinked_at IS NULL) AS documentos_ligados,
       (SELECT count(*) FROM finance.fiscal_notes n
        WHERE n.company_id = :'company_id'::uuid AND n.title_id = :'cid'::uuid AND n.status = 'active') AS notas_fiscais,
       (SELECT x.fiscal_invoice_id IS NOT NULL FROM finance.titles x
        WHERE x.id = :'cid'::uuid AND x.company_id = :'company_id'::uuid) AS feita_de_nota,
       (SELECT count(*) FROM finance.shareholder_bill_marks s
        WHERE s.company_id = :'company_id'::uuid AND s.title_id = :'cid'::uuid AND s.unmarked_at IS NULL) AS marca_pago_pelo_socio;

\echo
\echo '=== 7. Na Fazenda: cadastro de P3, categorias de receita e contas a receber ==='
\if :fazenda_ok
SELECT p.id AS parceiro_id_na_fazenda,
       p.name AS nome,
       p.types AS tipos,
       p.deleted_at IS NOT NULL AS removido
FROM party.partners p
JOIN party.partners q ON q.id = :'p3_id'::uuid AND q.company_id = :'company_id'::uuid
WHERE p.company_id = :'farm_company_id'::uuid
  AND regexp_replace(coalesce(q.document, ''), '\D', '', 'g') <> ''
  AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = regexp_replace(q.document, '\D', '', 'g')
ORDER BY p.deleted_at NULLS FIRST, p.name;
\echo 'Se não houver linhas: P3 não está cadastrado na Fazenda com o mesmo documento (ou P3 não tem documento aqui).'
\echo '--- Categorias de receita da Fazenda ---'
SELECT c.name AS categoria, c.id AS categoria_id, c.system_key IS NOT NULL AS do_sistema
FROM finance.categories c
WHERE c.company_id = :'farm_company_id'::uuid AND c.kind = 'income' AND c.deleted_at IS NULL
ORDER BY c.name
LIMIT 40;
\echo '--- Contas a receber de P3 na Fazenda (para não lançar duas vezes) ---'
SELECT x.id AS titulo_id,
       x.origin AS origem,
       x.description AS descricao,
       ((SELECT sum(i.amount) FROM finance.installments i WHERE i.title_id = x.id) / 100.0)::numeric(16, 2) AS valor_rs,
       (SELECT sum(i.amount) FROM finance.installments i WHERE i.title_id = x.id)::text = :'valor_centavos' AS valor_igual,
       x.created_at::date AS criada_em
FROM finance.titles x
JOIN party.partners p ON p.id = x.partner_id AND p.company_id = x.company_id
JOIN party.partners q ON q.id = :'p3_id'::uuid AND q.company_id = :'company_id'::uuid
WHERE x.company_id = :'farm_company_id'::uuid
  AND x.kind = 'receivable'
  AND x.deleted_at IS NULL
  AND regexp_replace(coalesce(q.document, ''), '\D', '', 'g') <> ''
  AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = regexp_replace(q.document, '\D', '', 'g')
ORDER BY valor_igual DESC, x.created_at DESC, x.id
LIMIT 20;
\else
\echo 'Fazenda não lida (veja a seção 1).'
\endif

\echo
\echo '=== 8. Outros registros ligados ao ticket ==='
SELECT 'frete' AS tipo, count(*) AS quantos FROM finance.freights f
 WHERE f.company_id = :'company_id'::uuid AND f.ticket_id = :'tid'::uuid AND f.deleted_at IS NULL
UNION ALL
SELECT 'venda', count(*) FROM finance.sales s
 WHERE s.company_id = :'company_id'::uuid AND s.ticket_id = :'tid'::uuid
UNION ALL
SELECT 'retirada', count(*) FROM finance.withdrawals w
 WHERE w.company_id = :'company_id'::uuid AND w.ticket_id = :'tid'::uuid
UNION ALL
SELECT 'contrato de serviço', count(*) FROM finance.service_ticket_links s
 WHERE s.company_id = :'company_id'::uuid AND s.ticket_id = :'tid'::uuid
UNION ALL
SELECT 'fechamento de safra', count(*) FROM finance.harvest_closing_tickets h
 JOIN finance.harvest_closings c ON c.id = h.closing_id AND c.company_id = :'company_id'::uuid
 WHERE h.ticket_id = :'tid'::uuid;

-- Facts for sections 9 and 10.
WITH farm_records AS (
  SELECT l.partner_id AS id
  FROM party.company_links l
  WHERE l.farm_company_id = :'farm_company_id'::uuid AND l.grain_merchant_company_id = :'company_id'::uuid
    AND :'fazenda_ok'::boolean
  UNION
  SELECT p.id
  FROM party.partners p
  JOIN party.companies f ON f.id = :'farm_company_id'::uuid
  WHERE p.company_id = :'company_id'::uuid
    AND :'fazenda_ok'::boolean
    AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') <> ''
    AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = regexp_replace(f.document, '\D', '', 'g')
)
SELECT coalesce((SELECT sum(b.quantity) FROM inventory.stock_balances b
                 WHERE b.company_id = :'company_id'::uuid AND b.owner_id IN (SELECT id FROM farm_records)
                   AND b.product_id = :'produto_id'::uuid), 0) AS faz_aqui_g,
       (SELECT count(*) FROM weighing.participant_aliases a
        JOIN party.partners p ON p.id = a.partner_id AND p.company_id = a.company_id AND p.deleted_at IS NULL
        WHERE a.company_id = :'company_id'::uuid AND a.scale_id = :'balanca_id'::uuid
          AND a.partner_type = 'producer' AND NOT a.own_stock
          AND a.partner_id IN (SELECT id FROM farm_records)) AS faz_codigos,
       (SELECT count(*) FROM weighing.participant_aliases a
        WHERE a.company_id = :'company_id'::uuid AND a.scale_id = :'balanca_id'::uuid
          AND a.partner_type = 'customer' AND a.partner_id = :'p3_id'::uuid) AS p3_codigos_cliente,
       CASE WHEN :'fazenda_ok'::boolean THEN
         coalesce((SELECT max(b.quantity) FROM inventory.stock_balances b
                   JOIN inventory.products pr ON pr.id = b.product_id AND pr.company_id = b.company_id
                   WHERE b.company_id = :'farm_company_id'::uuid AND b.owner_id IS NULL AND b.harvest_id IS NULL
                     AND pr.category = 'seed' AND pr.subcategory = :'cultura' AND pr.deleted_at IS NULL), 0)
       ELSE 0 END AS faz_propria_g,
       CASE WHEN :'fazenda_ok'::boolean THEN
         (SELECT count(*) FROM party.partners p
          JOIN party.partners q ON q.id = :'p3_id'::uuid AND q.company_id = :'company_id'::uuid
          WHERE p.company_id = :'farm_company_id'::uuid AND p.deleted_at IS NULL
            AND regexp_replace(coalesce(q.document, ''), '\D', '', 'g') <> ''
            AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = regexp_replace(q.document, '\D', '', 'g'))
       ELSE 0 END AS p3_na_fazenda,
       coalesce((SELECT sum(b.quantity) FROM inventory.stock_balances b
                 WHERE b.company_id = :'company_id'::uuid AND b.owner_id = :'p3_id'::uuid
                   AND b.product_id = :'produto_id'::uuid), 0) AS p3_hoje_g,
       coalesce((SELECT k.stock_status FROM weighing.ticket_stock k WHERE k.ticket_id = :'tid'::uuid), '') AS situacao,
       coalesce((SELECT l.owner_id = :'p3_id'::uuid
                 FROM weighing.ticket_stock k
                 JOIN inventory.movement_lines l ON l.movement_id = k.stock_movement_id AND l.company_id = :'company_id'::uuid
                 WHERE k.ticket_id = :'tid'::uuid LIMIT 1), false) AS lancado_em_p3 \gset

\echo
\echo '=== 9. Prévia: o que cada opção muda (antes -> depois) ==='
\echo 'Opção A: pesagem avulsa na Cerealista; saída e conta a receber na Fazenda. Opção B: a Fazenda como dona da semente dentro da Cerealista; conta a receber na Fazenda.'
WITH f AS (
  SELECT :qtd_g::bigint AS q,
         :p3_hoje_g::bigint AS p3,
         :faz_aqui_g::bigint AS faz_aqui,
         :faz_propria_g::bigint AS faz_propria,
         :'valor_centavos'::bigint AS v
),
fmt AS (
  SELECT q, p3, faz_aqui, faz_propria, v FROM f
)
SELECT o.opcao, o.passo, o.empresa, o.operacao_no_sistema, o.antes, o.depois
FROM fmt,
LATERAL (VALUES
  ('A', '1', 'Fazenda', 'Cadastrar P3 (se a seção 7 não o achou)',
   'P3 não cadastrado ou já cadastrado', 'P3 cadastrado na Fazenda com o mesmo CPF/CNPJ'),
  ('A', '2 e 3', 'Fazenda', 'Nova conta a receber (manual), cliente P3',
   'nenhuma', 'R$ ' || translate(to_char(v / 100.0, 'FM999G999G990D00'), ',.', '.,') || ' em aberto, mesmos vencimentos da seção 6'),
  ('A', '4 e 5', 'Cerealista', 'Conta a receber manual de P3 (seção 6): Editar a descrição (motivo) e Remover, logo depois do passo da Fazenda; sem baixa',
   'R$ ' || translate(to_char(v / 100.0, 'FM999G999G990D00'), ',.', '.,') || ' em aberto',
   'removida (exclusão lógica, com auditoria), descrição "Removida: a venda é da Fazenda..."'),
  ('A', '6', 'Fazenda', 'Saída manual do estoque próprio de semente (contraparte P3, data do ticket)',
   translate(to_char(faz_propria / 1000.0, 'FM999G999G990D000'), ',.', '.,') || ' kg',
   translate(to_char((faz_propria - q) / 1000.0, 'FM999G999G990D000'), ',.', '.,') || ' kg'
   || CASE WHEN faz_propria < q THEN ' (RECUSADA: estoque próprio não fica negativo)' ELSE '' END),
  ('A', '7', 'Cerealista', 'Ticket: Desfazer lançamento (estorno da saída de P3)',
   'P3: ' || translate(to_char(p3 / 1000.0, 'FM999G999G990D000'), ',.', '.,') || ' kg',
   'P3: ' || translate(to_char((p3 + q) / 1000.0, 'FM999G999G990D000'), ',.', '.,') || ' kg'),
  ('A', '8', 'Cerealista', 'Ticket: Corrigir ticket -> pesagem avulsa, com motivo',
   'ticket no estoque (Estornado)', 'ticket fora do estoque (Ignorado), marca Corrigido'),
  ('B', '1', 'Cerealista', 'Ticket: Desfazer lançamento (estorno da saída de P3)',
   'P3: ' || translate(to_char(p3 / 1000.0, 'FM999G999G990D000'), ',.', '.,') || ' kg',
   'P3: ' || translate(to_char((p3 + q) / 1000.0, 'FM999G999G990D000'), ',.', '.,') || ' kg'),
  ('B', '2', 'Cerealista', 'Ticket: Corrigir ticket -> Produtor = código da Fazenda; Cliente = código de P3; motivo',
   'Produtor = código de P3', 'Produtor = Fazenda'
   || CASE WHEN :faz_codigos = 0 THEN ' (BLOQUEADO: a Fazenda não tem código de produtor nesta balança)' ELSE '' END),
  ('B', '3', 'Cerealista', 'Ticket: Relançar no estoque (saída do saldo da Fazenda aqui)',
   'Fazenda aqui: ' || translate(to_char(faz_aqui / 1000.0, 'FM999G999G990D000'), ',.', '.,') || ' kg',
   'Fazenda aqui: ' || translate(to_char((faz_aqui - q) / 1000.0, 'FM999G999G990D000'), ',.', '.,') || ' kg'
   || CASE WHEN faz_aqui < q THEN ' (NEGATIVO: a Fazenda ficaria devendo semente à Cerealista)' ELSE '' END),
  ('B', '4 a 6', 'Fazenda', 'Cadastrar P3 (se a seção 7 não o achou) e nova conta a receber (manual), cliente P3',
   'nenhuma', 'R$ ' || translate(to_char(v / 100.0, 'FM999G999G990D00'), ',.', '.,') || ' em aberto'),
  ('B', '7 e 8', 'Cerealista', 'Conta a receber manual de P3 (seção 6): Editar a descrição (motivo) e Remover, logo depois do passo da Fazenda; sem baixa',
   'R$ ' || translate(to_char(v / 100.0, 'FM999G999G990D00'), ',.', '.,') || ' em aberto',
   'removida (exclusão lógica, com auditoria), descrição "Removida: a venda é da Fazenda..."')
) AS o(opcao, passo, empresa, operacao_no_sistema, antes, depois)
ORDER BY o.opcao, o.passo;
\echo 'Nas duas opções: o saldo de P3 volta ao "saldo_sem_o_ticket_kg" da seção 3; o estoque próprio da Cerealista não muda; o financeiro não gera nada para semente.'

\echo
\echo '=== 10. Verificações ==='
SELECT v.item, v.resultado, v.detalhe
FROM (VALUES
  (1, 'Fazenda lida', CASE WHEN :'fazenda_ok'::boolean THEN 'ok' ELSE 'FALHA' END,
      'precisa do vínculo entre as empresas e de um dono em comum'),
  (2, 'Ticket é saída', CASE WHEN EXISTS (SELECT 1 FROM weighing.tickets t WHERE t.id = :'tid'::uuid
                                         AND t.direction = 'outbound' AND t.deleted_at IS NULL) THEN 'ok' ELSE 'FALHA' END,
      'saída, não removido'),
  (3, 'Ticket lançado no saldo de P3', CASE WHEN :'situacao' = 'posted' AND :'lancado_em_p3'::boolean THEN 'ok'
                                            WHEN :'situacao' IN ('reverted', 'skipped') THEN 'decidir'
                                            ELSE 'FALHA' END,
      'situação hoje: ' || :'situacao' || ' (estornado ou ignorado: a correção pode já ter começado; veja a seção 11)'),
  (4, 'Produto é semente', CASE WHEN EXISTS (SELECT 1 FROM inventory.products pr WHERE pr.id = :'produto_id'::uuid
                                            AND pr.company_id = :'company_id'::uuid AND pr.category = 'seed') THEN 'ok' ELSE 'FALHA' END,
      'o plano vale só para semente (o financeiro não gera retirada nem venda)'),
  (5, 'Conta a receber escolhida', CASE WHEN :'tem_conta'::boolean THEN 'ok' ELSE 'FALHA' END,
      'candidatas: ' || :candidatas),
  (6, 'Conta manual, sem baixa, sem documento, sem nota, sem marca de sócio',
      CASE WHEN EXISTS (SELECT 1 FROM finance.titles x WHERE x.id = :'cid'::uuid
                        AND x.company_id = :'company_id'::uuid AND x.deleted_at IS NOT NULL)
           THEN 'já fora'
           WHEN EXISTS (SELECT 1 FROM finance.settlements s WHERE s.company_id = :'company_id'::uuid
                        AND s.title_id = :'cid'::uuid AND s.deleted_at IS NULL)
           THEN 'FALHA: não remover'
           WHEN :'tem_conta'::boolean
            AND EXISTS (SELECT 1 FROM finance.titles x WHERE x.id = :'cid'::uuid AND x.company_id = :'company_id'::uuid
                        AND x.origin = 'manual' AND x.fiscal_invoice_id IS NULL AND x.deleted_at IS NULL)
            AND NOT EXISTS (SELECT 1 FROM finance.settlements s WHERE s.company_id = :'company_id'::uuid
                            AND s.title_id = :'cid'::uuid AND s.deleted_at IS NULL)
            AND NOT EXISTS (SELECT 1 FROM finance.document_links d WHERE d.company_id = :'company_id'::uuid
                            AND d.title_id = :'cid'::uuid AND d.unlinked_at IS NULL)
            AND NOT EXISTS (SELECT 1 FROM finance.fiscal_notes n WHERE n.company_id = :'company_id'::uuid
                            AND n.title_id = :'cid'::uuid AND n.status = 'active')
            AND NOT EXISTS (SELECT 1 FROM finance.shareholder_bill_marks s WHERE s.company_id = :'company_id'::uuid
                            AND s.title_id = :'cid'::uuid AND s.unmarked_at IS NULL)
           THEN 'ok' ELSE 'FALHA' END,
      'com baixa: NÃO REMOVER (a decisão de remover vale só sem baixa); documento, nota ou marca: parar e decidir antes'),
  (7, 'Nada mais ligado ao ticket', CASE WHEN EXISTS (SELECT 1 FROM finance.sales s WHERE s.company_id = :'company_id'::uuid AND s.ticket_id = :'tid'::uuid)
                                          OR EXISTS (SELECT 1 FROM finance.withdrawals w WHERE w.company_id = :'company_id'::uuid AND w.ticket_id = :'tid'::uuid)
                                          OR EXISTS (SELECT 1 FROM finance.service_ticket_links s WHERE s.company_id = :'company_id'::uuid AND s.ticket_id = :'tid'::uuid)
                                         THEN 'FALHA'
                                         WHEN EXISTS (SELECT 1 FROM finance.freights f WHERE f.company_id = :'company_id'::uuid AND f.ticket_id = :'tid'::uuid AND f.deleted_at IS NULL)
                                         THEN 'decidir' ELSE 'ok' END,
      'venda, retirada ou contrato de serviço: FALHA; frete: não muda com a correção'),
  (8, 'P3 na Fazenda', CASE WHEN :p3_na_fazenda = 1 THEN 'ok' WHEN :p3_na_fazenda = 0 THEN 'decidir' ELSE 'FALHA' END,
      '0: cadastrar P3 na Fazenda antes da conta; mais de 1: escolher qual'),
  (9, 'Opção A: semente própria da Fazenda cobre a saída', CASE WHEN :faz_propria_g >= :qtd_g THEN 'ok' ELSE 'decidir' END,
      'sem semente própria, a saída manual é recusada (estoque próprio nunca fica negativo)'),
  (10, 'Opção B: código de produtor da Fazenda nesta balança', CASE WHEN :faz_codigos > 0 THEN 'ok' ELSE 'decidir' END,
      'só a balança cria códigos'),
  (11, 'Opção B: semente da Fazenda guardada aqui cobre a saída', CASE WHEN :faz_aqui_g >= :qtd_g THEN 'ok' ELSE 'decidir' END,
      'abaixo disso o saldo da Fazenda na Cerealista fica negativo'),
  (12, 'Recomendação',
      CASE WHEN NOT :'fazenda_ok'::boolean THEN 'decidir'
           WHEN :faz_aqui_g >= :qtd_g AND :faz_propria_g >= :qtd_g THEN 'decidir'
           WHEN :faz_aqui_g >= :qtd_g AND :faz_codigos > 0 THEN 'Opção B'
           WHEN :faz_propria_g >= :qtd_g THEN 'Opção A'
           ELSE 'decidir' END,
      CASE WHEN NOT :'fazenda_ok'::boolean THEN 'a Fazenda não pôde ser lida'
           WHEN :faz_aqui_g >= :qtd_g AND :faz_propria_g >= :qtd_g THEN 'há semente nos dois lugares: diga onde ela estava fisicamente'
           WHEN :faz_aqui_g >= :qtd_g AND :faz_codigos > 0 THEN 'a semente da Fazenda estava guardada na Cerealista'
           WHEN :faz_aqui_g >= :qtd_g THEN 'semente guardada aqui, mas sem código da Fazenda na balança: Opção B bloqueada'
           WHEN :faz_propria_g >= :qtd_g THEN 'a semente estava no estoque próprio da Fazenda'
           ELSE 'a Fazenda não tem 180 kg de semente no sistema: caso C do plano' END)
) AS v(n, item, resultado, detalhe)
ORDER BY v.n;

\echo
\echo '=== 11. Conferência depois de aplicar ==='
SELECT (SELECT k.stock_status FROM weighing.ticket_stock k WHERE k.ticket_id = :'tid'::uuid) AS situacao_do_ticket,
       (SELECT t.third_party FROM weighing.tickets t WHERE t.id = :'tid'::uuid AND t.company_id = :'company_id'::uuid) AS pesagem_avulsa,
       (SELECT coalesce(o.name, 'estoque próprio')
        FROM weighing.ticket_stock k
        JOIN inventory.movement_lines l ON l.movement_id = k.stock_movement_id AND l.company_id = :'company_id'::uuid
        LEFT JOIN party.partners o ON o.id = l.owner_id AND o.company_id = l.company_id
        WHERE k.ticket_id = :'tid'::uuid LIMIT 1) AS dono_agora,
       (:p3_hoje_g / 1000.0)::numeric(14, 3) AS saldo_p3_kg,
       (SELECT x.deleted_at IS NOT NULL FROM finance.titles x
        WHERE x.id = :'cid'::uuid AND x.company_id = :'company_id'::uuid) AS conta_da_cerealista_fora,
       (SELECT x.description LIKE 'Removida: %' FROM finance.titles x
        WHERE x.id = :'cid'::uuid AND x.company_id = :'company_id'::uuid) AS motivo_na_descricao;
\if :fazenda_ok
SELECT CASE WHEN fora AND fazenda = 1 THEN 'ok: a conta saiu da Cerealista e está na Fazenda'
            WHEN fora AND fazenda = 0 THEN 'FALHA: a conta saiu da Cerealista e NÃO está na Fazenda'
            WHEN NOT fora AND fazenda = 1 THEN 'FALHA: a conta está nas duas empresas; termine a remoção na Cerealista'
            WHEN fazenda > 1 THEN 'FALHA: mais de uma conta igual na Fazenda'
            ELSE 'antes da aplicação: a conta está só na Cerealista' END AS as_duas_contas
FROM (SELECT coalesce((SELECT x.deleted_at IS NOT NULL FROM finance.titles x
                       WHERE x.id = :'cid'::uuid AND x.company_id = :'company_id'::uuid), false) AS fora,
             (SELECT count(*) FROM finance.titles x
              JOIN party.partners p ON p.id = x.partner_id AND p.company_id = x.company_id
              JOIN party.partners q ON q.id = :'p3_id'::uuid AND q.company_id = :'company_id'::uuid
              WHERE x.company_id = :'farm_company_id'::uuid
                AND x.kind = 'receivable'
                AND x.deleted_at IS NULL
                AND regexp_replace(coalesce(q.document, ''), '\D', '', 'g') <> ''
                AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = regexp_replace(q.document, '\D', '', 'g')
                AND (SELECT sum(i.amount) FROM finance.installments i WHERE i.title_id = x.id)::text = :'valor_centavos') AS fazenda) z;
\endif
\if :fazenda_ok
SELECT m.id AS saida_na_fazenda,
       (m.occurred_at AT TIME ZONE 'America/Sao_Paulo')::timestamp(0) AS ocorreu_brasilia,
       pr.name AS produto,
       (l.quantity / 1000.0)::numeric(14, 3) AS kg,
       cp.name AS contraparte,
       m.reason AS motivo,
       EXISTS (SELECT 1 FROM inventory.movements r WHERE r.company_id = m.company_id
               AND r.origin = 'reversal' AND r.origin_id = m.id) AS estornada
FROM inventory.movements m
JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
JOIN inventory.products pr ON pr.id = l.product_id AND pr.company_id = l.company_id
LEFT JOIN party.partners cp ON cp.id = m.counterparty_id AND cp.company_id = m.company_id
WHERE m.company_id = :'farm_company_id'::uuid
  AND m.kind = 'exit' AND m.origin = 'manual'
  AND pr.category = 'seed' AND pr.subcategory = :'cultura'
  AND l.owner_id IS NULL
  AND l.quantity = -(:qtd_g)::bigint
ORDER BY m.created_at DESC
LIMIT 5;
\echo 'Opção A: uma saída de 180 kg, contraparte P3, não estornada. As contas a receber de P3 na Fazenda estão na seção 7 (uma com valor_igual = t).'
\endif

ROLLBACK;
