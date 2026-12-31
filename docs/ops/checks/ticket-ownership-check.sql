-- Ticket ownership check: for one weighing ticket, whose stock left (or entered) — the company's
-- own stock, a partner's balance, or the balance of the linked company (the Fazenda stored at the
-- Cerealista, through party.company_links) — and where the receivable for it sits. Written for
-- a seed ticket (outbound seed to a customer, billed by a manual receivable), usable for any ticket.
-- Nothing is applied. No UPDATE is ever derived from this output; production data changes only
-- through the application's use cases.
--
-- How to run (psql 12 or later), with a read-only role that can read the party, inventory,
-- weighing and finance schemas. Do not run it during a deploy or a migration. Keep the password
-- off the command line: use ~/.pgpass (mode 0600), PGPASSWORD set in the environment, or a service
-- entry (service=<name> in ~/.pg_service.conf).
--   psql -X -v ON_ERROR_STOP=1 \
--     -v company_id=<uuid of the company in party.companies> \
--     -v ticket_code=<code of the ticket at the scale>   (or -v ticket_id=<uuid of the ticket>) \
--     [-v valor_rs=<amount to look for, e.g. 2061,00>] \
--     -f docs/ops/checks/ticket-ownership-check.sql "service=<name>"
--   ticket_code is weighing.tickets.scale_code. When it matches more than one ticket of the
--   company (two scales, or a removed ticket), the script lists them and stops: run it again with
--   ticket_id. A company_id or ticket_id that is not a uuid, a ticket_code with characters other
--   than letters, digits and . _ / -, or a valor_rs that is not an amount stops the script before
--   anything is read.
--
-- The output lists ids, names, amounts and descriptions: it is for the user's eyes only.
-- Documents are compared, never shown.
-- Run it on the user's own machine, never on the agent server, and write the output straight
-- to a file with mode 0600 (umask 077; see README-2026-12-15.md). Never into the repository.
-- Paste into the conversation only the sections and columns the README names for this check:
-- ticket ids, scale codes and figures, never people's or companies' names.
--
-- Read-only: one BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY, closed by ROLLBACK.
-- No CREATE, no temp table, no write. The script sets, for its transaction only,
-- statement_timeout = '60s', lock_timeout = '2s', TimeZone = 'UTC' and DateStyle = 'ISO, YMD'.
-- Ticket times are shown in Brasília time (America/Sao_Paulo), as the screens show them; other
-- dates are their UTC date. Quantities in kg and sacas (60 kg); amounts in reais (centavos / 100).
-- Every read is filtered by company_id, or by the companies linked to it in party.company_links
-- (section 6 only, to find the same customer's receivables in the linked company). A linked
-- company is read only when both companies have a common active owner (the same user, not removed,
-- role owner, not removed, in party.members of both, the linked company not removed); a link
-- without one is not read, and section 6 says so ("companhia ligada sem dono em comum: não lida").
--
-- Terms:
--   linked company: a company on the other side of a party.company_links row with this company
--     (the Fazenda, for the Cerealista).
--   the linked company's partner record: a partner of this company that stands for the linked
--     company: the partner of the company_links row, or the same document (digits only).
--   the same customer in the linked company: a partner of the linked company with the same
--     document (digits only) as the ticket's customer here.
--
-- Sections, in order:
--   1  O ticket: scale, code, direction, weights, date, stock status, product.
--   2  Participantes: each role the scale sent, the code, the partner linked to it (or "estoque
--      próprio"), and whether that partner is the linked company's record.
--   3  Lançamento no estoque: every movement of the ticket (and its reversals), line by line, with
--      the owner of the stock that moved: own stock, a partner, or the linked company.
--   4  Companhia ligada: the company_links rows, the linked company's partner records here, and
--      their balances of the ticket's product.
--   5  Financeiro gerado pelo ticket: finance sales and withdrawals of the ticket or its movement
--      (finance only creates them for grain; for seed none is expected).
--   6  Contas a receber do cliente: receivables of the ticket's customer in this company and of the
--      same customer in each linked company with a common active owner, marked when the amount equals valor_rs or the
--      description mentions the ticket's code.
--   7  Resposta (informativa): whose stock left, from section 3, in one line.

\set QUIET on
\pset footer off
\pset pager off
\pset null ''

\if :{?company_id}
\else
\echo 'Informe -v company_id=<uuid da companhia>.'
\quit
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
\set valor_rs ''
\endif

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '2s';
SET LOCAL TimeZone = 'UTC';
SET LOCAL DateStyle = 'ISO, YMD';
SET LOCAL idle_in_transaction_session_timeout = '600s';

SELECT :'company_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND (:'ticket_id' = ''
            OR :'ticket_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$')
       AND (:'ticket_code' = '' OR :'ticket_code' ~ '^[0-9A-Za-z._/-]{1,40}$')
       AND (:'ticket_id' <> '' OR :'ticket_code' <> '')
       AND (:'valor_rs' = '' OR :'valor_rs' ~ '^[0-9]{1,12}([.,][0-9]{1,2})?$') AS entrada_ok \gset

\if :entrada_ok
\else
\echo 'Informe company_id (uuid) e ticket_id (uuid) ou ticket_code (letras, dígitos, . _ / -); valor_rs, se informado, como 2061,00. Nada foi lido.'
ROLLBACK;
\quit
\endif

SELECT CASE WHEN :'valor_rs' = '' THEN ''
            ELSE ((replace(:'valor_rs', ',', '.')::numeric * 100)::bigint)::text END AS valor_centavos \gset

SELECT count(*) AS achados,
       coalesce(min(t.id::text), '') AS tid
FROM weighing.tickets t
WHERE t.company_id = :'company_id'::uuid
  AND (t.id = nullif(:'ticket_id', '')::uuid OR (:'ticket_id' = '' AND t.scale_code = :'ticket_code')) \gset

SELECT :achados = 1 AS ticket_ok, :achados > 1 AS varios \gset

\if :varios
\echo 'Mais de um ticket com este código nesta companhia. Rode de novo com -v ticket_id=<id>:'
SELECT t.id AS ticket_id, s.name AS balanca, t.scale_code AS codigo,
       t.direction AS direcao,
       (t.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::timestamp(0) AS segunda_pesagem_brasilia,
       t.deleted_at IS NOT NULL AS removido
FROM weighing.tickets t
JOIN weighing.scales s ON s.id = t.scale_id AND s.company_id = t.company_id
WHERE t.company_id = :'company_id'::uuid
  AND t.scale_code = :'ticket_code'
ORDER BY t.second_weighing_at, t.id;
ROLLBACK;
\quit
\endif
\if :ticket_ok
\else
\echo 'Ticket não encontrado nesta companhia. Nada mais foi lido.'
ROLLBACK;
\quit
\endif

\echo
\echo '=== 1. O ticket ==='
SELECT t.id AS ticket_id,
       c.name AS companhia,
       s.name AS balanca,
       t.scale_code AS codigo,
       CASE t.direction WHEN 'inbound' THEN 'Entrada' ELSE 'Saída' END AS direcao,
       (t.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::timestamp(0) AS segunda_pesagem_brasilia,
       t.net_weight_kg AS liquido_kg,
       (t.final_weight_grams / 1000.0)::numeric(14, 3) AS final_kg,
       (t.final_weight_grams / 60000.0)::numeric(14, 2) AS final_sc,
       t.third_party AS pesagem_avulsa,
       t.deleted_at IS NOT NULL AS removido,
       k.stock_status AS situacao_no_estoque,
       k.stock_rejection AS recusa,
       pa.external_id AS codigo_produto,
       coalesce(tp.name, pa.name) AS produto_na_balanca,
       pr.name AS produto,
       pr.category AS categoria,
       pa.no_stock AS produto_sem_estoque,
       h.name AS safra_escolhida
FROM weighing.tickets t
JOIN party.companies c ON c.id = t.company_id
JOIN weighing.scales s ON s.id = t.scale_id AND s.company_id = t.company_id
LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
LEFT JOIN weighing.ticket_products tp ON tp.ticket_id = t.id
LEFT JOIN weighing.product_aliases pa ON pa.id = tp.alias_id AND pa.company_id = t.company_id
LEFT JOIN inventory.products pr ON pr.id = pa.product_id AND pr.company_id = t.company_id
LEFT JOIN inventory.harvests h ON h.id = k.harvest_id AND h.company_id = t.company_id
WHERE t.id = :'tid'::uuid
  AND t.company_id = :'company_id'::uuid;

\echo
\echo '=== 2. Participantes (quem a balança informou em cada papel) ==='
WITH linked_records AS (
  SELECT l.partner_id AS id
  FROM party.company_links l
  WHERE l.grain_merchant_company_id = :'company_id'::uuid OR l.farm_company_id = :'company_id'::uuid
  UNION
  SELECT p.id
  FROM party.company_links l
  JOIN party.companies o
    ON o.id = CASE WHEN l.farm_company_id = :'company_id'::uuid
                   THEN l.grain_merchant_company_id ELSE l.farm_company_id END
  JOIN party.partners p
    ON p.company_id = :'company_id'::uuid
   AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = regexp_replace(o.document, '\D', '', 'g')
  WHERE l.grain_merchant_company_id = :'company_id'::uuid OR l.farm_company_id = :'company_id'::uuid
)
SELECT CASE tp.partner_type WHEN 'producer' THEN 'Produtor (dono do estoque)'
                            WHEN 'customer' THEN 'Cliente (destino/comprador)'
                            WHEN 'carrier' THEN 'Transportadora'
                            WHEN 'grain_merchant' THEN 'Cerealista'
                            WHEN 'driver' THEN 'Motorista'
                            ELSE tp.partner_type END AS papel,
       a.external_id AS codigo,
       coalesce(tp.name, a.name) AS nome_na_balanca,
       CASE WHEN a.own_stock THEN 'estoque próprio da companhia'
            WHEN a.partner_id IS NULL THEN '(código sem vínculo)'
            ELSE p.name END AS vinculado_a,
       a.partner_id AS parceiro_id,
       coalesce(a.partner_id IN (SELECT id FROM linked_records), false) AS e_a_companhia_ligada
FROM weighing.ticket_participants tp
JOIN weighing.tickets t ON t.id = tp.ticket_id AND t.company_id = :'company_id'::uuid
JOIN weighing.participant_aliases a ON a.id = tp.alias_id AND a.company_id = t.company_id
LEFT JOIN party.partners p ON p.id = a.partner_id AND p.company_id = t.company_id
WHERE tp.ticket_id = :'tid'::uuid
ORDER BY tp.partner_type;

\echo
\echo '=== 3. Lançamento no estoque (movimentos do ticket e seus estornos; dono = de quem saiu/entrou) ==='
WITH linked_records AS (
  SELECT l.partner_id AS id
  FROM party.company_links l
  WHERE l.grain_merchant_company_id = :'company_id'::uuid OR l.farm_company_id = :'company_id'::uuid
  UNION
  SELECT p.id
  FROM party.company_links l
  JOIN party.companies o
    ON o.id = CASE WHEN l.farm_company_id = :'company_id'::uuid
                   THEN l.grain_merchant_company_id ELSE l.farm_company_id END
  JOIN party.partners p
    ON p.company_id = :'company_id'::uuid
   AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = regexp_replace(o.document, '\D', '', 'g')
  WHERE l.grain_merchant_company_id = :'company_id'::uuid OR l.farm_company_id = :'company_id'::uuid
),
ticket_movements AS (
  SELECT m.*
  FROM inventory.movements m
  WHERE m.company_id = :'company_id'::uuid
    AND m.origin = 'ticket'
    AND m.origin_id = :'tid'::uuid
  UNION ALL
  SELECT r.*
  FROM inventory.movements r
  JOIN inventory.movements m
    ON m.id = r.origin_id
   AND m.company_id = r.company_id
   AND m.origin = 'ticket'
   AND m.origin_id = :'tid'::uuid
  WHERE r.company_id = :'company_id'::uuid
    AND r.origin = 'reversal'
)
SELECT m.id AS movimento_id,
       CASE m.kind WHEN 'entry' THEN 'Entrada' WHEN 'exit' THEN 'Saída' WHEN 'reversal' THEN 'Estorno'
                   ELSE m.kind END AS tipo,
       (m.occurred_at AT TIME ZONE 'America/Sao_Paulo')::timestamp(0) AS ocorreu_brasilia,
       m.id = (SELECT k.stock_movement_id FROM weighing.ticket_stock k WHERE k.ticket_id = :'tid'::uuid) AS movimento_atual_do_ticket,
       l.line AS linha,
       pr.name AS produto,
       pr.category AS categoria,
       CASE WHEN l.owner_id IS NULL THEN 'ESTOQUE PRÓPRIO da companhia'
            WHEN l.owner_id IN (SELECT id FROM linked_records) THEN 'COMPANHIA LIGADA (' || coalesce(o.name, '?') || ')'
            ELSE 'PARCEIRO: ' || coalesce(o.name, '(não encontrado)') END AS dono,
       l.owner_id AS dono_id,
       coalesce(h.name, CASE WHEN l.harvest_id IS NULL THEN 'sem safra' END) AS safra,
       (l.quantity / 1000.0)::numeric(14, 3) AS kg,
       (l.quantity / 60000.0)::numeric(14, 2) AS sc,
       cp.name AS contraparte_da_saida
FROM ticket_movements m
JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
LEFT JOIN inventory.products pr ON pr.id = l.product_id AND pr.company_id = l.company_id
LEFT JOIN party.partners o ON o.id = l.owner_id AND o.company_id = l.company_id
LEFT JOIN party.partners cp ON cp.id = m.counterparty_id AND cp.company_id = m.company_id
LEFT JOIN inventory.harvests h ON h.id = l.harvest_id AND h.company_id = l.company_id
ORDER BY m.occurred_at, m.created_at, m.id, l.line;

\echo
\echo '=== 4. Companhia ligada (party.company_links) e o saldo dela neste produto aqui ==='
SELECT CASE WHEN l.grain_merchant_company_id = :'company_id'::uuid THEN 'esta companhia é a cerealista'
            ELSE 'esta companhia é a fazenda' END AS lado,
       o.name AS companhia_ligada,
       o.id AS companhia_ligada_id,
       p.name AS cadastro_dela_aqui,
       p.id AS cadastro_id,
       CASE WHEN p.id = l.partner_id THEN 'parceiro do vínculo' ELSE 'mesmo documento' END AS achado_por,
       p.deleted_at IS NOT NULL AS removido,
       (SELECT (sum(b.quantity) / 60000.0)::numeric(14, 2)
        FROM inventory.stock_balances b
        JOIN weighing.ticket_products tp ON tp.ticket_id = :'tid'::uuid
        JOIN weighing.product_aliases pa ON pa.id = tp.alias_id AND pa.company_id = :'company_id'::uuid
        WHERE b.company_id = :'company_id'::uuid
          AND b.owner_id = p.id
          AND b.product_id = pa.product_id) AS saldo_dela_no_produto_sc
FROM party.company_links l
JOIN party.companies o
  ON o.id = CASE WHEN l.farm_company_id = :'company_id'::uuid
                 THEN l.grain_merchant_company_id ELSE l.farm_company_id END
LEFT JOIN party.partners p
  ON p.company_id = :'company_id'::uuid
 AND (p.id = l.partner_id
      OR regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = regexp_replace(o.document, '\D', '', 'g'))
WHERE l.grain_merchant_company_id = :'company_id'::uuid OR l.farm_company_id = :'company_id'::uuid
ORDER BY o.name, p.name, p.id;

\echo
\echo '=== 5. Financeiro gerado pelo ticket (vendas e retiradas; só existem para grão) ==='
WITH ticket_movements AS (
  SELECT m.id
  FROM inventory.movements m
  WHERE m.company_id = :'company_id'::uuid
    AND m.origin = 'ticket'
    AND m.origin_id = :'tid'::uuid
)
SELECT 'venda' AS tipo, s.id, s.status AS situacao, p.name AS parceiro,
       (s.quantity / 60000.0)::numeric(14, 2) AS sc, s.sold_on AS data
FROM finance.sales s
LEFT JOIN party.partners p ON p.id = s.buyer_id AND p.company_id = s.company_id
WHERE s.company_id = :'company_id'::uuid
  AND (s.ticket_id = :'tid'::uuid OR s.movement_id IN (SELECT id FROM ticket_movements))
UNION ALL
SELECT 'retirada', w.id, w.status, p.name, (w.quantity / 60000.0)::numeric(14, 2), w.withdrawn_on
FROM finance.withdrawals w
LEFT JOIN party.partners p ON p.id = w.producer_id AND p.company_id = w.company_id
WHERE w.company_id = :'company_id'::uuid
  AND (w.ticket_id = :'tid'::uuid OR w.movement_id IN (SELECT id FROM ticket_movements))
ORDER BY 1, 6, 2;

\echo
\echo '=== 6. Contas a receber do cliente do ticket, nesta companhia e na companhia ligada ==='
SELECT count(*) AS ligadas_sem_dono_em_comum
FROM party.company_links l
WHERE (l.grain_merchant_company_id = :'company_id'::uuid OR l.farm_company_id = :'company_id'::uuid)
  AND NOT EXISTS (SELECT 1
                  FROM party.members a
                  JOIN party.users u ON u.id = a.user_id AND u.deleted_at IS NULL
                  JOIN party.members b
                    ON b.user_id = a.user_id
                   AND b.company_id = CASE WHEN l.farm_company_id = :'company_id'::uuid
                                           THEN l.grain_merchant_company_id ELSE l.farm_company_id END
                   AND b.role = 'owner'
                   AND b.deleted_at IS NULL
                  JOIN party.companies o ON o.id = b.company_id AND o.deleted_at IS NULL
                  WHERE a.company_id = :'company_id'::uuid
                    AND a.role = 'owner'
                    AND a.deleted_at IS NULL) \gset
SELECT :ligadas_sem_dono_em_comum > 0 AS tem_ligada_sem_dono \gset
\if :tem_ligada_sem_dono
\echo 'companhia ligada sem dono em comum: não lida. Vínculos não lidos:' :ligadas_sem_dono_em_comum
\endif
WITH customer AS (
  SELECT a.partner_id AS id,
         regexp_replace(coalesce(p.document, ''), '\D', '', 'g') AS doc
  FROM weighing.ticket_participants tp
  JOIN weighing.tickets t ON t.id = tp.ticket_id AND t.company_id = :'company_id'::uuid
  JOIN weighing.participant_aliases a ON a.id = tp.alias_id AND a.company_id = t.company_id
  JOIN party.partners p ON p.id = a.partner_id AND p.company_id = t.company_id
  WHERE tp.ticket_id = :'tid'::uuid
    AND tp.partner_type = 'customer'
),
linked_companies AS (
  SELECT x.id
  FROM (SELECT CASE WHEN l.farm_company_id = :'company_id'::uuid
                    THEN l.grain_merchant_company_id ELSE l.farm_company_id END AS id
        FROM party.company_links l
        WHERE l.grain_merchant_company_id = :'company_id'::uuid
           OR l.farm_company_id = :'company_id'::uuid) x
  WHERE EXISTS (SELECT 1
                FROM party.members a
                JOIN party.users u ON u.id = a.user_id AND u.deleted_at IS NULL
                JOIN party.members b
                  ON b.user_id = a.user_id
                 AND b.company_id = x.id
                 AND b.role = 'owner'
                 AND b.deleted_at IS NULL
                JOIN party.companies o ON o.id = x.id AND o.deleted_at IS NULL
                WHERE a.company_id = :'company_id'::uuid
                  AND a.role = 'owner'
                  AND a.deleted_at IS NULL)
),
partners AS (
  SELECT c.id AS partner_id, :'company_id'::uuid AS company_id FROM customer c
  UNION
  SELECT p.id, p.company_id
  FROM customer c
  JOIN party.partners p
    ON p.company_id IN (SELECT id FROM linked_companies)
   AND c.doc <> ''
   AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = c.doc
),
ticket AS (
  SELECT t.scale_code, t.second_weighing_at FROM weighing.tickets t
  WHERE t.id = :'tid'::uuid AND t.company_id = :'company_id'::uuid
)
SELECT co.name AS companhia,
       co.id = :'company_id'::uuid AS e_esta_companhia,
       x.id AS titulo_id,
       x.origin AS origem,
       pa.name AS parceiro,
       (sum(i.amount) / 100.0)::numeric(16, 2) AS valor_rs,
       (sum(i.amount - i.settled) / 100.0)::numeric(16, 2) AS em_aberto_rs,
       min(i.due_on) AS primeiro_vencimento,
       x.description AS descricao,
       x.created_at::date AS criado_em,
       x.fiscal_invoice_id IS NOT NULL AS tem_nf,
       (:'valor_centavos' <> '' AND sum(i.amount)::text = :'valor_centavos') AS valor_igual,
       position(lower((SELECT scale_code FROM ticket)) IN lower(x.description)) > 0 AS cita_o_ticket
FROM partners pt
JOIN finance.titles x
  ON x.partner_id = pt.partner_id
 AND x.company_id = pt.company_id
 AND x.kind = 'receivable'
 AND x.deleted_at IS NULL
JOIN finance.installments i
  ON i.title_id = x.id
 AND (i.company_id IS NULL OR i.company_id = x.company_id)
JOIN party.companies co ON co.id = x.company_id
LEFT JOIN party.partners pa ON pa.id = x.partner_id AND pa.company_id = x.company_id
GROUP BY co.name, co.id, x.id, x.origin, pa.name, x.description, x.created_at, x.fiscal_invoice_id
ORDER BY valor_igual DESC, cita_o_ticket DESC,
         abs(extract(epoch FROM x.created_at - (SELECT second_weighing_at FROM ticket))), x.id
LIMIT 40;
\echo 'Ordem: valor igual a valor_rs, depois descrição que cita o código do ticket, depois a data mais próxima do ticket (no máximo 40).'

\echo
\echo '=== 7. Resposta (informativa) ==='
WITH linked_records AS (
  SELECT l.partner_id AS id
  FROM party.company_links l
  WHERE l.grain_merchant_company_id = :'company_id'::uuid OR l.farm_company_id = :'company_id'::uuid
  UNION
  SELECT p.id
  FROM party.company_links l
  JOIN party.companies o
    ON o.id = CASE WHEN l.farm_company_id = :'company_id'::uuid
                   THEN l.grain_merchant_company_id ELSE l.farm_company_id END
  JOIN party.partners p
    ON p.company_id = :'company_id'::uuid
   AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = regexp_replace(o.document, '\D', '', 'g')
  WHERE l.grain_merchant_company_id = :'company_id'::uuid OR l.farm_company_id = :'company_id'::uuid
),
current_line AS (
  SELECT l.owner_id, o.name
  FROM weighing.ticket_stock k
  JOIN weighing.tickets t ON t.id = k.ticket_id AND t.company_id = :'company_id'::uuid
  JOIN inventory.movement_lines l ON l.movement_id = k.stock_movement_id AND l.company_id = t.company_id
  LEFT JOIN party.partners o ON o.id = l.owner_id AND o.company_id = l.company_id
  WHERE k.ticket_id = :'tid'::uuid
    AND k.stock_status IN ('posted', 'reversal_requested')
)
SELECT CASE WHEN NOT EXISTS (SELECT 1 FROM current_line)
            THEN 'O ticket não está lançado no estoque agora (veja a situação na seção 1): o estoque não diz de quem era.'
            WHEN (SELECT count(*) FROM current_line) > 1
            THEN 'O movimento do ticket tem mais de uma linha: veja a seção 3.'
            WHEN (SELECT owner_id FROM current_line) IS NULL
            THEN 'Saiu/entrou no ESTOQUE PRÓPRIO desta companhia.'
            WHEN (SELECT owner_id FROM current_line) IN (SELECT id FROM linked_records)
            THEN 'Saiu/entrou no saldo da COMPANHIA LIGADA (' || (SELECT name FROM current_line) || ') guardado nesta companhia.'
            ELSE 'Saiu/entrou no saldo do parceiro ' || coalesce((SELECT name FROM current_line), '(não encontrado)') || '.'
       END AS de_quem_era;

ROLLBACK;
