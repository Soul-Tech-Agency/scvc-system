-- Owner vs destination: read-only preview of moving outbound loads from a logistics partner to the
-- depositor who really owned the grain (ADR 0046 D10, spec inventory-reality DF-4, AC-4, AC-32 to AC-35).
-- The scale sent a buyer's code as the ticket's Producer, and that code is linked to the logistics
-- partner, so each exit came out of the logistics partner's balance instead of the depositor's.
-- This script lists those tickets, what each one carries in finance, the depositor's code on each
-- ticket's scale, and the balances per harvest before and after the fix. Nothing is applied. No
-- UPDATE is ever derived from this output; the fix runs only through the application's use cases
-- (revert, correct the Producer, repost), after the user's "pode aplicar".
--
-- How to run (psql 12 or later), with a read-only role that can read the party, inventory, weighing
-- and finance schemas. Do not run it during a deploy or a migration. Keep the password off the
-- command line: use ~/.pgpass (mode 0600), PGPASSWORD set in the environment, or a service entry
-- (service=<name> in ~/.pg_service.conf).
--   psql -X -v ON_ERROR_STOP=1 \
--     -v company_id=<uuid of the company in party.companies> \
--     -v depositor_id=<uuid of the depositor, the grain's owner, in party.partners> \
--     -v logistics_id=<uuid of the logistics partner whose balance went negative, in party.partners> \
--     -v product_id=<uuid of the product in inventory.products> \
--     -v codes=<the buyers' scale codes linked to the logistics partner as Producer, comma separated> \
--     [-v target_harvest_id=<uuid of the harvest every repost will name; omit for "the same harvest">] \
--     -f docs/ops/checks/owner-vs-destination-preview.sql "service=<name>"
--   A value that is not a uuid, an empty code list, or a partner or product of another company
--   stops the script before anything else is read.
--
-- The output lists ids, names, scale codes, dates, quantities and amounts: it is for the user's eyes
-- only. Send it in the conversation, never into the repository. Partner documents (CPF/CNPJ) and
-- invoice keys are never printed.
--
-- Read-only: one BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY (every section reads
-- the same snapshot), closed by ROLLBACK. No CREATE, no temp table, no write. The script sets, for
-- its transaction only, statement_timeout = '120s', lock_timeout = '2s', TimeZone = 'UTC' and
-- DateStyle = 'ISO, YMD'. Dates are Brasília dates (America/Sao_Paulo). Quantities in sacas
-- (grams / 60000) and kg. Amounts in R$. Every read is filtered by company_id.
--
-- Terms:
--   wrong codes: the given codes that are, in this company, Producer codes linked to the logistics
--     partner (not own stock). A given code found only in another role, or linked to someone else,
--     is listed in section 2 and ignored.
--   the tickets: outbound tickets of the product whose Producer participant is a wrong code.
--   simulated: a ticket that is Posted, not removed, and has no blocker; the "after" balances move
--     only these. The reversal returns each exit to the logistics partner in the harvest it left.
--     The repost is assumed to name target_harvest_id when given, otherwise the same harvest the
--     exit is in today ("sem safra" cannot be named in a repost: such tickets are warned).
--   blocker: a reason to stop for that ticket and ask the user before touching it (AC-35).
--
-- Sections, in order:
--   1  Execução: run time, database, company, depositor, logistics partner, product, harvests.
--   2  Códigos informados: each given code, where it was found, and whether it is used.
--   3  Códigos de produtor do depositante por balança (the correction picks one of them).
--   4  Tickets: one line per ticket, with harvest, current owner, finance links, the proposed owner,
--      the action, blockers, warnings and the depositor's running balance in that harvest.
--   5  Resumo dos tickets: counts and sacas per action and blocker.
--   6  Saldos por safra ANTES e DEPOIS, for both partners, with a TOTAL row.
--   7  O que fica no saldo do parceiro logístico depois: his other movements of the product and the
--      sales made to him of the product (cover for a negative balance) not canceled.
--   8  Outros códigos candidatos: Producer codes used only on outbound tickets of the product whose
--      partner never brought the product in or has a negative balance. Found by usage only: the user
--      confirms each one.

\set QUIET on
\pset footer off
\pset pager off
\pset null ''

\if :{?company_id}
\else
\echo 'Informe -v company_id=<uuid da companhia>.'
\quit
\endif
\if :{?depositor_id}
\else
\echo 'Informe -v depositor_id=<uuid do depositante>.'
\quit
\endif
\if :{?logistics_id}
\else
\echo 'Informe -v logistics_id=<uuid do parceiro logístico>.'
\quit
\endif
\if :{?product_id}
\else
\echo 'Informe -v product_id=<uuid do produto>.'
\quit
\endif
\if :{?codes}
\else
\echo 'Informe -v codes=<códigos da balança separados por vírgula>.'
\quit
\endif
\if :{?target_harvest_id}
\else
\set target_harvest_id ''
\endif

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '120s';
SET LOCAL lock_timeout = '2s';
SET LOCAL TimeZone = 'UTC';
SET LOCAL DateStyle = 'ISO, YMD';
SET LOCAL idle_in_transaction_session_timeout = '600s';

SELECT :'company_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND :'depositor_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND :'logistics_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND :'product_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND (:'target_harvest_id' = ''
            OR :'target_harvest_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$') AS ids_ok \gset

\if :ids_ok
\else
\echo 'company_id, depositor_id, logistics_id, product_id e target_harvest_id (quando informado) precisam ser uuids (xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx). Nada foi lido.'
ROLLBACK;
\quit
\endif

SELECT :'codes' !~ '[[:cntrl:]]'
       AND char_length(:'codes') <= 4000
       AND (SELECT count(DISTINCT btrim(c)) FROM unnest(string_to_array(:'codes', ',')) AS c
            WHERE btrim(c) <> '') BETWEEN 1 AND 200
       AND NOT EXISTS (SELECT 1 FROM unnest(string_to_array(:'codes', ',')) AS c
                       WHERE char_length(btrim(c)) > 200) AS codes_ok,
       lower(:'depositor_id') <> lower(:'logistics_id') AS partners_differ \gset

\if :codes_ok
\else
\echo 'codes precisa ter de 1 a 200 códigos separados por vírgula, cada um com até 200 caracteres. Nada foi lido.'
ROLLBACK;
\quit
\endif
\if :partners_differ
\else
\echo 'depositor_id e logistics_id precisam ser parceiros diferentes. Nada foi lido.'
ROLLBACK;
\quit
\endif

SELECT EXISTS (SELECT 1 FROM party.companies c WHERE c.id = :'company_id'::uuid) AS companhia_ok,
       EXISTS (SELECT 1 FROM party.partners p
               WHERE p.id = :'depositor_id'::uuid AND p.company_id = :'company_id'::uuid) AS depositante_ok,
       EXISTS (SELECT 1 FROM party.partners p
               WHERE p.id = :'logistics_id'::uuid AND p.company_id = :'company_id'::uuid) AS logistico_ok,
       EXISTS (SELECT 1 FROM inventory.products pr
               WHERE pr.id = :'product_id'::uuid AND pr.company_id = :'company_id'::uuid) AS produto_ok,
       (:'target_harvest_id' = ''
        OR EXISTS (SELECT 1 FROM inventory.harvests h
                   JOIN inventory.products pr ON pr.id = :'product_id'::uuid AND pr.company_id = h.company_id
                   WHERE h.id = nullif(:'target_harvest_id', '')::uuid
                     AND h.company_id = :'company_id'::uuid
                     AND h.crop = pr.subcategory
                     AND h.deleted_at IS NULL)) AS safra_ok \gset

\if :companhia_ok
\else
\echo 'Companhia não encontrada. Nada mais foi lido.'
ROLLBACK;
\quit
\endif
\if :depositante_ok
\else
\echo 'Depositante não encontrado nesta companhia. Nada mais foi lido.'
ROLLBACK;
\quit
\endif
\if :logistico_ok
\else
\echo 'Parceiro logístico não encontrado nesta companhia. Nada mais foi lido.'
ROLLBACK;
\quit
\endif
\if :produto_ok
\else
\echo 'Produto não encontrado nesta companhia. Nada mais foi lido.'
ROLLBACK;
\quit
\endif
\if :safra_ok
\else
\echo 'Safra de destino não encontrada nesta companhia, removida ou de outra cultura. Nada mais foi lido.'
ROLLBACK;
\quit
\endif

\echo
\echo '=== 1. Execução ==='
SELECT now()::timestamp(0) AS executado_em_utc,
       current_database() AS banco,
       c.name AS companhia,
       d.name AS depositante,
       d.deleted_at IS NOT NULL AS depositante_removido,
       l.name AS parceiro_logistico,
       l.deleted_at IS NOT NULL AS logistico_removido,
       pr.name AS produto,
       pr.category AS categoria,
       pr.subcategory AS cultura,
       coalesce((SELECT h.name FROM inventory.harvests h
                 WHERE h.id = nullif(:'target_harvest_id', '')::uuid AND h.company_id = c.id),
                'a mesma de cada saída') AS safra_do_relancamento
FROM party.companies c
JOIN party.partners d ON d.company_id = c.id AND d.id = :'depositor_id'::uuid
JOIN party.partners l ON l.company_id = c.id AND l.id = :'logistics_id'::uuid
JOIN inventory.products pr ON pr.company_id = c.id AND pr.id = :'product_id'::uuid
WHERE c.id = :'company_id'::uuid;

\echo '--- Safras da cultura do produto ---'
SELECT h.name AS safra,
       h.starts_on AS inicio,
       h.ends_on AS fim,
       h.deleted_at IS NOT NULL AS removida,
       EXISTS (SELECT 1 FROM finance.harvest_closings hc
               WHERE hc.company_id = h.company_id AND hc.harvest_id = h.id
                 AND hc.reopened_at IS NULL) AS fechamento_em_vigor,
       h.id AS safra_id
FROM inventory.harvests h
JOIN inventory.products pr ON pr.id = :'product_id'::uuid AND pr.company_id = h.company_id
WHERE h.company_id = :'company_id'::uuid
  AND h.crop = pr.subcategory
ORDER BY h.starts_on, h.id;

\echo
\echo '=== 2. Códigos informados ==='
WITH codes AS (
  SELECT DISTINCT btrim(c) AS code
  FROM unnest(string_to_array(:'codes', ',')) AS c
  WHERE btrim(c) <> ''
)
SELECT c.code AS codigo,
       s.name AS balanca,
       CASE a.partner_type WHEN 'producer' THEN 'Produtor (dono do estoque)'
                           WHEN 'customer' THEN 'Cliente (destino/comprador)'
                           WHEN 'carrier' THEN 'Transportadora'
                           WHEN 'grain_merchant' THEN 'Cerealista'
                           WHEN 'driver' THEN 'Motorista'
                           ELSE a.partner_type END AS papel,
       a.name AS nome_na_balanca,
       CASE WHEN a.id IS NULL THEN NULL
            WHEN a.own_stock THEN 'estoque próprio da companhia'
            WHEN a.partner_id IS NULL THEN '(sem vínculo)'
            ELSE p.name END AS vinculado_a,
       CASE WHEN a.id IS NULL THEN 'não encontrado nesta companhia: ignorado'
            WHEN a.partner_type = 'producer' AND NOT a.own_stock
                 AND a.partner_id = :'logistics_id'::uuid THEN 'usado: produtor ligado ao parceiro logístico'
            ELSE 'ignorado: não é produtor ligado ao parceiro logístico' END AS uso,
       (SELECT count(*) FROM weighing.ticket_participants tp
        JOIN weighing.tickets t ON t.id = tp.ticket_id AND t.company_id = :'company_id'::uuid
        WHERE tp.alias_id = a.id AND t.direction = 'inbound' AND t.deleted_at IS NULL) AS tickets_de_entrada,
       (SELECT count(*) FROM weighing.ticket_participants tp
        JOIN weighing.tickets t ON t.id = tp.ticket_id AND t.company_id = :'company_id'::uuid
        WHERE tp.alias_id = a.id AND t.direction = 'outbound' AND t.deleted_at IS NULL) AS tickets_de_saida
FROM codes c
LEFT JOIN weighing.participant_aliases a
  ON a.company_id = :'company_id'::uuid AND a.external_id = c.code
LEFT JOIN weighing.scales s ON s.id = a.scale_id AND s.company_id = :'company_id'::uuid
LEFT JOIN party.partners p ON p.id = a.partner_id AND p.company_id = :'company_id'::uuid
ORDER BY c.code, s.name, a.partner_type;
\echo 'Um código usado como produtor numa entrada não é só destino: confira antes de corrigir os tickets dele.'

\echo
\echo '=== 3. Códigos de produtor do depositante por balança ==='
SELECT s.name AS balanca,
       a.external_id AS codigo,
       a.name AS nome_na_balanca,
       s.deleted_at IS NOT NULL AS balanca_removida,
       a.id AS alias_id
FROM weighing.participant_aliases a
JOIN weighing.scales s ON s.id = a.scale_id AND s.company_id = a.company_id
WHERE a.company_id = :'company_id'::uuid
  AND a.partner_type = 'producer'
  AND NOT a.own_stock
  AND a.partner_id = :'depositor_id'::uuid
ORDER BY s.name, a.external_id;
\echo 'A correção do ticket escolhe um código de produtor da MESMA balança do ticket. Sem código do depositante numa balança, os tickets dela ficam bloqueados (seção 4).'

\echo
\echo '=== 4. Tickets de saída com um código errado como produtor ==='
WITH codes AS (
  SELECT DISTINCT btrim(c) AS code
  FROM unnest(string_to_array(:'codes', ',')) AS c
  WHERE btrim(c) <> ''
),
wrong_aliases AS (
  SELECT a.id, a.external_id
  FROM weighing.participant_aliases a
  JOIN codes c ON c.code = a.external_id
  WHERE a.company_id = :'company_id'::uuid
    AND a.partner_type = 'producer'
    AND NOT a.own_stock
    AND a.partner_id = :'logistics_id'::uuid
),
tk AS (
  SELECT t.id, t.scale_id, t.scale_code, t.second_weighing_at, t.deleted_at, t.final_weight_grams,
         wa.external_id AS codigo, k.stock_status, k.stock_movement_id, k.harvest_id AS safra_fixada
  FROM weighing.tickets t
  JOIN weighing.ticket_participants tp ON tp.ticket_id = t.id AND tp.partner_type = 'producer'
  JOIN wrong_aliases wa ON wa.id = tp.alias_id
  LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  LEFT JOIN weighing.ticket_products tpr ON tpr.ticket_id = t.id
  LEFT JOIN weighing.product_aliases pa ON pa.id = tpr.alias_id AND pa.company_id = t.company_id
  WHERE t.company_id = :'company_id'::uuid
    AND t.direction = 'outbound'
    AND (pa.product_id = :'product_id'::uuid
         OR EXISTS (SELECT 1 FROM inventory.movements m
                    JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
                    WHERE m.company_id = t.company_id
                      AND m.origin = 'ticket'
                      AND m.origin_id = t.id
                      AND l.product_id = :'product_id'::uuid))
),
rows AS (
  SELECT tk.*,
         l.owner_id,
         l.harvest_id,
         -l.quantity AS qty,
         w.id AS withdrawal_id,
         w.status AS retirada,
         w.waived_quantity,
         w.partner_contract_id IS NOT NULL AS retirada_em_contrato,
         wc.value AS taxa,
         ti.id AS title_id,
         (SELECT sum(i.amount) FROM finance.installments i WHERE i.title_id = ti.id) AS titulo_valor,
         (SELECT sum(i.settled) FROM finance.installments i WHERE i.title_id = ti.id) AS titulo_pago,
         EXISTS (SELECT 1 FROM finance.settlements st
                 WHERE st.company_id = :'company_id'::uuid AND st.title_id = ti.id
                   AND st.deleted_at IS NULL) AS titulo_com_baixa,
         (SELECT count(*) FROM finance.sales sa
          WHERE sa.company_id = :'company_id'::uuid AND sa.ticket_id = tk.id
            AND sa.status NOT IN ('canceled')) AS vendas,
         EXISTS (SELECT 1 FROM finance.fiscal_notes fn
                 WHERE fn.company_id = :'company_id'::uuid AND fn.status = 'active'
                   AND (fn.title_id = ti.id
                        OR (fn.operation = 'sale'
                            AND fn.operation_id IN (SELECT sa.id FROM finance.sales sa
                                                    WHERE sa.company_id = :'company_id'::uuid
                                                      AND sa.ticket_id = tk.id))))
         OR EXISTS (SELECT 1 FROM finance.document_links dl
                    WHERE dl.company_id = :'company_id'::uuid AND dl.target = 'title'
                      AND dl.title_id = ti.id AND dl.doc_type = 'nota_fiscal'
                      AND dl.unlinked_at IS NULL) AS nota_fiscal,
         EXISTS (SELECT 1 FROM finance.freights f
                 WHERE f.company_id = :'company_id'::uuid AND f.ticket_id = tk.id
                   AND f.deleted_at IS NULL) AS frete,
         EXISTS (SELECT 1 FROM finance.harvest_closings hc
                 WHERE hc.company_id = :'company_id'::uuid AND hc.harvest_id = l.harvest_id
                   AND hc.reopened_at IS NULL) AS safra_fechada,
         (SELECT string_agg(da.external_id, ', ' ORDER BY da.external_id)
          FROM weighing.participant_aliases da
          WHERE da.company_id = :'company_id'::uuid AND da.scale_id = tk.scale_id
            AND da.partner_type = 'producer' AND NOT da.own_stock
            AND da.partner_id = :'depositor_id'::uuid) AS codigo_depositante,
         (SELECT cu.name FROM weighing.ticket_participants cu
          WHERE cu.ticket_id = tk.id AND cu.partner_type = 'customer') AS destino_na_balanca,
         (SELECT ca.name FROM weighing.ticket_participants ca
          WHERE ca.ticket_id = tk.id AND ca.partner_type = 'carrier') AS transportadora_na_balanca
  FROM tk
  LEFT JOIN inventory.movement_lines l
    ON l.movement_id = tk.stock_movement_id
   AND l.company_id = :'company_id'::uuid
   AND l.line = 1
  LEFT JOIN finance.withdrawals w
    ON w.company_id = :'company_id'::uuid AND w.movement_id = tk.stock_movement_id
  LEFT JOIN finance.withdrawal_charges wc ON wc.withdrawal_id = w.id
  LEFT JOIN finance.titles ti
    ON ti.company_id = :'company_id'::uuid AND ti.origin = 'withdrawal' AND ti.origin_id = w.id
   AND ti.deleted_at IS NULL
),
judged AS (
  SELECT r.*,
         CASE WHEN r.deleted_at IS NOT NULL THEN 'nada: ticket removido'
              WHEN r.stock_status = 'posted' THEN 'estornar, corrigir o produtor, relançar'
              WHEN r.stock_status IN ('rejected', 'reverted') THEN 'corrigir o produtor, relançar'
              WHEN r.stock_status = 'awaiting_links' THEN 'corrigir o produtor (vai ao estoque sozinho se o produto estiver vinculado)'
              WHEN r.stock_status IN ('requested', 'reversal_requested') THEN 'esperar o estoque responder e rodar a prévia de novo'
              WHEN r.stock_status = 'skipped' THEN 'nada: não entra no estoque'
              ELSE 'ver com o usuário' END AS acao,
         nullif(concat_ws('; ',
           CASE WHEN r.deleted_at IS NULL AND r.stock_status NOT IN ('skipped', 'requested', 'reversal_requested')
                     AND r.codigo_depositante IS NULL
                THEN 'o depositante não tem código de produtor nesta balança' END,
           CASE WHEN r.deleted_at IS NOT NULL AND r.stock_status = 'posted'
                THEN 'ticket removido ainda lançado no estoque' END,
           CASE WHEN r.stock_status = 'posted' AND r.owner_id IS DISTINCT FROM :'logistics_id'::uuid
                THEN 'a saída não está no saldo do parceiro logístico' END,
           CASE WHEN r.titulo_com_baixa OR coalesce(r.titulo_pago, 0) > 0
                THEN 'a taxa da retirada já tem pagamento: o estorno não a cancela (fica Estornada para acerto manual)' END,
           CASE WHEN r.nota_fiscal THEN 'nota fiscal ligada à cobrança ou venda do ticket' END,
           CASE WHEN r.vendas > 0 THEN 'venda ligada ao ticket' END,
           CASE WHEN r.retirada = 'reverted' THEN 'retirada já marcada Estornada' END), '') AS bloqueio,
         nullif(concat_ws('; ',
           CASE WHEN r.safra_fechada THEN 'a safra do lançamento tem fechamento em vigor' END,
           CASE WHEN r.retirada_em_contrato THEN 'retirada ligada a um contrato do parceiro' END,
           CASE WHEN r.frete THEN 'frete ligado ao ticket (não muda)' END,
           CASE WHEN r.codigo_depositante LIKE '%,%' THEN 'o depositante tem mais de um código nesta balança' END,
           CASE WHEN r.safra_fixada IS NOT NULL AND r.safra_fixada IS DISTINCT FROM r.harvest_id
                THEN 'o ticket tem uma safra escolhida diferente da do lançamento' END,
           CASE WHEN :'target_harvest_id' = '' AND r.stock_status = 'posted' AND r.stock_movement_id IS NOT NULL
                     AND r.harvest_id IS NULL
                THEN '"sem safra" não se escolhe ao relançar: o estoque escolhe a safra pela regra; o DEPOIS supõe sem safra' END,
           CASE WHEN :'target_harvest_id' <> ''
                     AND EXISTS (SELECT 1 FROM finance.harvest_closings hc
                                 WHERE hc.company_id = :'company_id'::uuid
                                   AND hc.harvest_id = nullif(:'target_harvest_id', '')::uuid
                                   AND hc.reopened_at IS NULL)
                THEN 'a safra de destino tem fechamento em vigor' END), '') AS avisos
  FROM rows r
),
sim AS (
  SELECT j.*,
         (j.stock_status = 'posted' AND j.deleted_at IS NULL AND j.bloqueio IS NULL
          AND j.owner_id = :'logistics_id'::uuid) AS simulado,
         CASE WHEN :'target_harvest_id' = '' THEN j.harvest_id
              ELSE nullif(:'target_harvest_id', '')::uuid END AS safra_destino
  FROM judged j
),
dep_before AS (
  SELECT b.harvest_id, b.quantity
  FROM inventory.stock_balances b
  WHERE b.company_id = :'company_id'::uuid
    AND b.product_id = :'product_id'::uuid
    AND b.owner_id = :'depositor_id'::uuid
),
running AS (
  SELECT s.id,
         coalesce((SELECT d.quantity FROM dep_before d WHERE d.harvest_id IS NOT DISTINCT FROM s.safra_destino), 0)
         - sum(s.qty) OVER (PARTITION BY s.safra_destino ORDER BY s.second_weighing_at, s.id
                            ROWS UNBOUNDED PRECEDING) AS saldo_depois
  FROM sim s
  WHERE s.simulado
)
SELECT (s.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::date AS data_brasilia,
       s.scale_code AS ticket,
       sc.name AS balanca,
       s.codigo AS codigo_produtor_hoje,
       s.destino_na_balanca,
       s.transportadora_na_balanca,
       (coalesce(s.qty, s.final_weight_grams) / 60000.0)::numeric(16, 2) AS peso_sc,
       (coalesce(s.qty, s.final_weight_grams) / 1000.0)::numeric(16, 3) AS peso_kg,
       s.stock_status AS situacao,
       CASE WHEN s.stock_movement_id IS NULL THEN 'não lançado'
            WHEN s.harvest_id IS NULL THEN 'sem safra'
            ELSE coalesce(h.name, '(safra não encontrada)') END AS safra_lancada,
       CASE WHEN s.stock_movement_id IS NULL THEN 'não lançado'
            WHEN s.owner_id IS NULL THEN 'estoque próprio'
            ELSE o.name END AS dono_hoje,
       CASE s.retirada WHEN 'pending' THEN 'Pendente' WHEN 'priced' THEN 'Valorizada'
                       WHEN 'canceled' THEN 'Cancelada' WHEN 'reverted' THEN 'Estornada'
                       ELSE '(sem retirada)' END AS retirada_hoje,
       (s.waived_quantity / 60000.0)::numeric(16, 2) AS isento_sc,
       (s.taxa / 100.0)::numeric(16, 2) AS taxa_rs,
       (s.titulo_valor / 100.0)::numeric(16, 2) AS cobranca_rs,
       (s.titulo_pago / 100.0)::numeric(16, 2) AS cobranca_paga_rs,
       s.nota_fiscal,
       dp.name AS dono_proposto,
       s.codigo_depositante AS codigo_do_depositante_na_balanca,
       CASE WHEN NOT s.simulado THEN NULL
            WHEN :'target_harvest_id' <> '' THEN ht.name
            WHEN s.harvest_id IS NULL THEN 'sem safra (a mesma; o estoque escolhe)'
            ELSE coalesce(h.name, '(safra não encontrada)') || ' (a mesma)' END AS safra_proposta,
       s.acao,
       s.bloqueio,
       s.avisos,
       s.simulado,
       (r.saldo_depois / 60000.0)::numeric(16, 2) AS saldo_depositante_na_safra_depois_sc,
       CASE WHEN r.saldo_depois < 0 THEN 'NEGATIVO' END AS alerta_saldo,
       s.id AS ticket_id
FROM sim s
JOIN weighing.scales sc ON sc.id = s.scale_id AND sc.company_id = :'company_id'::uuid
JOIN party.partners dp ON dp.id = :'depositor_id'::uuid AND dp.company_id = :'company_id'::uuid
LEFT JOIN running r ON r.id = s.id
LEFT JOIN inventory.harvests h ON h.id = s.harvest_id AND h.company_id = :'company_id'::uuid
LEFT JOIN inventory.harvests ht ON ht.id = s.safra_destino AND ht.company_id = :'company_id'::uuid
LEFT JOIN party.partners o ON o.id = s.owner_id AND o.company_id = :'company_id'::uuid
ORDER BY s.second_weighing_at, s.id
LIMIT 1000;
\echo 'saldo_depositante_na_safra_depois_sc: o saldo do depositante nessa safra depois deste ticket e dos anteriores da lista, partindo do saldo de hoje. NEGATIVO não impede a correção (o saldo de um parceiro pode ficar negativo): é uma dívida de grão a conferir com a planilha.'

\echo
\echo '=== 5. Resumo dos tickets ==='
WITH codes AS (
  SELECT DISTINCT btrim(c) AS code
  FROM unnest(string_to_array(:'codes', ',')) AS c
  WHERE btrim(c) <> ''
),
wrong_aliases AS (
  SELECT a.id
  FROM weighing.participant_aliases a
  JOIN codes c ON c.code = a.external_id
  WHERE a.company_id = :'company_id'::uuid
    AND a.partner_type = 'producer'
    AND NOT a.own_stock
    AND a.partner_id = :'logistics_id'::uuid
),
tk AS (
  SELECT t.id, t.scale_id, t.deleted_at, t.final_weight_grams, k.stock_status, k.stock_movement_id
  FROM weighing.tickets t
  JOIN weighing.ticket_participants tp ON tp.ticket_id = t.id AND tp.partner_type = 'producer'
  JOIN wrong_aliases wa ON wa.id = tp.alias_id
  LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  LEFT JOIN weighing.ticket_products tpr ON tpr.ticket_id = t.id
  LEFT JOIN weighing.product_aliases pa ON pa.id = tpr.alias_id AND pa.company_id = t.company_id
  WHERE t.company_id = :'company_id'::uuid
    AND t.direction = 'outbound'
    AND (pa.product_id = :'product_id'::uuid
         OR EXISTS (SELECT 1 FROM inventory.movements m
                    JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
                    WHERE m.company_id = t.company_id
                      AND m.origin = 'ticket'
                      AND m.origin_id = t.id
                      AND l.product_id = :'product_id'::uuid))
),
rows AS (
  SELECT tk.*,
         -l.quantity AS qty,
         l.owner_id,
         w.status AS retirada,
         ti.id AS title_id,
         EXISTS (SELECT 1 FROM weighing.participant_aliases da
                 WHERE da.company_id = :'company_id'::uuid AND da.scale_id = tk.scale_id
                   AND da.partner_type = 'producer' AND NOT da.own_stock
                   AND da.partner_id = :'depositor_id'::uuid) AS tem_codigo
  FROM tk
  LEFT JOIN inventory.movement_lines l
    ON l.movement_id = tk.stock_movement_id AND l.company_id = :'company_id'::uuid AND l.line = 1
  LEFT JOIN finance.withdrawals w
    ON w.company_id = :'company_id'::uuid AND w.movement_id = tk.stock_movement_id
  LEFT JOIN finance.titles ti
    ON ti.company_id = :'company_id'::uuid AND ti.origin = 'withdrawal' AND ti.origin_id = w.id
   AND ti.deleted_at IS NULL
),
judged AS (
  SELECT r.*,
         (r.deleted_at IS NULL AND r.stock_status NOT IN ('skipped', 'requested', 'reversal_requested')
          AND NOT r.tem_codigo) AS b_codigo,
         (r.deleted_at IS NOT NULL AND r.stock_status = 'posted') AS b_removido,
         (r.stock_status = 'posted' AND r.owner_id IS DISTINCT FROM :'logistics_id'::uuid) AS b_dono,
         (EXISTS (SELECT 1 FROM finance.settlements st
                  WHERE st.company_id = :'company_id'::uuid AND st.title_id = r.title_id AND st.deleted_at IS NULL)
          OR coalesce((SELECT sum(i.settled) FROM finance.installments i WHERE i.title_id = r.title_id), 0) > 0) AS b_pago,
         (EXISTS (SELECT 1 FROM finance.fiscal_notes fn
                  WHERE fn.company_id = :'company_id'::uuid AND fn.status = 'active'
                    AND (fn.title_id = r.title_id
                         OR (fn.operation = 'sale'
                             AND fn.operation_id IN (SELECT sa.id FROM finance.sales sa
                                                     WHERE sa.company_id = :'company_id'::uuid
                                                       AND sa.ticket_id = r.id))))
          OR EXISTS (SELECT 1 FROM finance.document_links dl
                     WHERE dl.company_id = :'company_id'::uuid AND dl.target = 'title'
                       AND dl.title_id = r.title_id AND dl.doc_type = 'nota_fiscal'
                       AND dl.unlinked_at IS NULL)) AS b_nf,
         EXISTS (SELECT 1 FROM finance.sales sa
                 WHERE sa.company_id = :'company_id'::uuid AND sa.ticket_id = r.id
                   AND sa.status <> 'canceled') AS b_venda,
         (r.retirada = 'reverted') AS b_estornada
  FROM rows r
),
classified AS (
  SELECT j.*,
         CASE WHEN j.deleted_at IS NOT NULL AND NOT j.b_removido THEN '9 nada: ticket removido'
              WHEN j.b_codigo OR j.b_removido OR j.b_dono OR j.b_pago OR j.b_nf OR j.b_venda OR j.b_estornada
                THEN '2 bloqueado: parar e mostrar ao usuário'
              WHEN j.stock_status = 'posted' THEN '1 simulado: estornar, corrigir, relançar'
              WHEN j.stock_status IN ('rejected', 'reverted', 'awaiting_links') THEN '3 fora do estoque hoje: só corrigir (e relançar)'
              WHEN j.stock_status IN ('requested', 'reversal_requested') THEN '4 esperando o estoque: rodar de novo'
              ELSE '9 nada: não entra no estoque' END AS grupo
  FROM judged j
)
SELECT grupo,
       count(*) AS tickets,
       (sum(coalesce(qty, final_weight_grams)) / 60000.0)::numeric(16, 2) AS sacas,
       count(*) FILTER (WHERE b_codigo) AS sem_codigo_do_depositante,
       count(*) FILTER (WHERE b_pago) AS taxa_com_pagamento,
       count(*) FILTER (WHERE b_nf) AS com_nota_fiscal,
       count(*) FILTER (WHERE b_venda) AS com_venda,
       count(*) FILTER (WHERE b_dono) AS dono_nao_e_o_logistico,
       count(*) FILTER (WHERE b_removido) AS removido_lancado,
       count(*) FILTER (WHERE b_estornada) AS retirada_estornada
FROM classified
GROUP BY ROLLUP (grupo)
ORDER BY grupo NULLS LAST;
\echo 'A linha sem grupo é o total. Só os tickets do grupo 1 entram no DEPOIS da seção 6. Os do grupo 3 tiram do depositante quando forem relançados (safra a escolher na hora): não estão no DEPOIS.'

\echo
\echo '=== 6. Saldos por safra ANTES e DEPOIS ==='
WITH codes AS (
  SELECT DISTINCT btrim(c) AS code
  FROM unnest(string_to_array(:'codes', ',')) AS c
  WHERE btrim(c) <> ''
),
wrong_aliases AS (
  SELECT a.id
  FROM weighing.participant_aliases a
  JOIN codes c ON c.code = a.external_id
  WHERE a.company_id = :'company_id'::uuid
    AND a.partner_type = 'producer'
    AND NOT a.own_stock
    AND a.partner_id = :'logistics_id'::uuid
),
tk AS (
  SELECT t.id, t.scale_id, k.stock_movement_id
  FROM weighing.tickets t
  JOIN weighing.ticket_participants tp ON tp.ticket_id = t.id AND tp.partner_type = 'producer'
  JOIN wrong_aliases wa ON wa.id = tp.alias_id
  JOIN weighing.ticket_stock k ON k.ticket_id = t.id AND k.stock_status = 'posted'
  WHERE t.company_id = :'company_id'::uuid
    AND t.direction = 'outbound'
    AND t.deleted_at IS NULL
),
moves AS (
  SELECT l.harvest_id,
         CASE WHEN :'target_harvest_id' = '' THEN l.harvest_id
              ELSE nullif(:'target_harvest_id', '')::uuid END AS safra_destino,
         -l.quantity AS qty
  FROM tk
  JOIN inventory.movement_lines l
    ON l.movement_id = tk.stock_movement_id AND l.company_id = :'company_id'::uuid AND l.line = 1
  LEFT JOIN finance.withdrawals w
    ON w.company_id = :'company_id'::uuid AND w.movement_id = tk.stock_movement_id
  LEFT JOIN finance.titles ti
    ON ti.company_id = :'company_id'::uuid AND ti.origin = 'withdrawal' AND ti.origin_id = w.id
   AND ti.deleted_at IS NULL
  WHERE l.product_id = :'product_id'::uuid
    AND l.owner_id = :'logistics_id'::uuid
    AND EXISTS (SELECT 1 FROM weighing.participant_aliases da
                WHERE da.company_id = :'company_id'::uuid AND da.scale_id = tk.scale_id
                  AND da.partner_type = 'producer' AND NOT da.own_stock
                  AND da.partner_id = :'depositor_id'::uuid)
    AND w.status IS DISTINCT FROM 'reverted'
    AND NOT EXISTS (SELECT 1 FROM finance.settlements st
                    WHERE st.company_id = :'company_id'::uuid AND st.title_id = ti.id AND st.deleted_at IS NULL)
    AND coalesce((SELECT sum(i.settled) FROM finance.installments i WHERE i.title_id = ti.id), 0) = 0
    AND NOT EXISTS (SELECT 1 FROM finance.fiscal_notes fn
                    WHERE fn.company_id = :'company_id'::uuid AND fn.status = 'active'
                      AND (fn.title_id = ti.id
                           OR (fn.operation = 'sale'
                               AND fn.operation_id IN (SELECT sa.id FROM finance.sales sa
                                                       WHERE sa.company_id = :'company_id'::uuid
                                                         AND sa.ticket_id = tk.id))))
    AND NOT EXISTS (SELECT 1 FROM finance.document_links dl
                    WHERE dl.company_id = :'company_id'::uuid AND dl.target = 'title'
                      AND dl.title_id = ti.id AND dl.doc_type = 'nota_fiscal'
                      AND dl.unlinked_at IS NULL)
    AND NOT EXISTS (SELECT 1 FROM finance.sales sa
                    WHERE sa.company_id = :'company_id'::uuid AND sa.ticket_id = tk.id
                      AND sa.status <> 'canceled')
),
log_delta AS (
  SELECT harvest_id, sum(qty) AS qty FROM moves GROUP BY harvest_id
),
dep_delta AS (
  SELECT safra_destino AS harvest_id, sum(qty) AS qty FROM moves GROUP BY safra_destino
),
bal AS (
  SELECT b.harvest_id,
         sum(b.quantity) FILTER (WHERE b.owner_id = :'logistics_id'::uuid) AS log_antes,
         sum(b.quantity) FILTER (WHERE b.owner_id = :'depositor_id'::uuid) AS dep_antes
  FROM inventory.stock_balances b
  WHERE b.company_id = :'company_id'::uuid
    AND b.product_id = :'product_id'::uuid
    AND b.owner_id IN (:'logistics_id'::uuid, :'depositor_id'::uuid)
  GROUP BY b.harvest_id
),
keys AS (
  SELECT harvest_id FROM bal
  UNION
  SELECT harvest_id FROM log_delta
  UNION
  SELECT harvest_id FROM dep_delta
),
x AS (
  SELECT k.harvest_id,
         coalesce(b.log_antes, 0) AS log_antes,
         coalesce(ld.qty, 0) AS log_volta,
         coalesce(b.dep_antes, 0) AS dep_antes,
         coalesce(dd.qty, 0) AS dep_sai
  FROM keys k
  LEFT JOIN bal b ON b.harvest_id IS NOT DISTINCT FROM k.harvest_id
  LEFT JOIN log_delta ld ON ld.harvest_id IS NOT DISTINCT FROM k.harvest_id
  LEFT JOIN dep_delta dd ON dd.harvest_id IS NOT DISTINCT FROM k.harvest_id
)
SELECT CASE WHEN GROUPING(x.harvest_id) = 1 THEN 'TOTAL'
            ELSE coalesce(h.name, CASE WHEN x.harvest_id IS NULL THEN 'sem safra' ELSE '(safra não encontrada)' END)
       END AS safra,
       (sum(x.log_antes) / 60000.0)::numeric(16, 2) AS logistico_antes_sc,
       (sum(x.log_volta) / 60000.0)::numeric(16, 2) AS volta_ao_logistico_sc,
       (sum(x.log_antes + x.log_volta) / 60000.0)::numeric(16, 2) AS logistico_depois_sc,
       (sum(x.dep_antes) / 60000.0)::numeric(16, 2) AS depositante_antes_sc,
       (sum(x.dep_sai) / 60000.0)::numeric(16, 2) AS sai_do_depositante_sc,
       (sum(x.dep_antes - x.dep_sai) / 60000.0)::numeric(16, 2) AS depositante_depois_sc,
       (sum(x.dep_sai) / 1000.0)::numeric(16, 3) AS sai_do_depositante_kg,
       CASE WHEN sum(x.dep_antes - x.dep_sai) < 0 THEN 'depositante NEGATIVO' END AS alerta_depositante,
       CASE WHEN sum(x.log_antes + x.log_volta) <> 0 THEN 'logístico não zera' END AS alerta_logistico
FROM x
LEFT JOIN inventory.harvests h ON h.id = x.harvest_id AND h.company_id = :'company_id'::uuid
GROUP BY GROUPING SETS ((h.starts_on, h.name, x.harvest_id), ())
ORDER BY GROUPING(x.harvest_id), h.starts_on NULLS FIRST, h.name;
\echo 'volta_ao_logistico_sc = sai_do_depositante_sc no TOTAL: o grão só muda de dono. O DEPOIS conta só os tickets do grupo 1 (seção 5). "logístico não zera" é esperado quando ele tem outros movimentos do produto (seção 7) ou tickets bloqueados.'

\echo
\echo '=== 7. O que fica no saldo do parceiro logístico depois ==='
\echo '--- Movimentos do produto em nome dele: os tickets dos códigos informados e os outros ---'
WITH codes AS (
  SELECT DISTINCT btrim(c) AS code
  FROM unnest(string_to_array(:'codes', ',')) AS c
  WHERE btrim(c) <> ''
),
wrong_tickets AS (
  SELECT tp.ticket_id
  FROM weighing.ticket_participants tp
  JOIN weighing.participant_aliases a ON a.id = tp.alias_id AND a.company_id = :'company_id'::uuid
  JOIN codes c ON c.code = a.external_id
  WHERE tp.partner_type = 'producer'
    AND NOT a.own_stock
    AND a.partner_id = :'logistics_id'::uuid
),
lines AS (
  SELECT m.kind, m.origin, m.transfer_purpose, l.harvest_id, l.quantity,
         EXISTS (SELECT 1 FROM inventory.movements r
                 WHERE r.company_id = m.company_id AND r.origin = 'reversal' AND r.origin_id = m.id) AS estornado,
         (m.origin = 'ticket' AND m.origin_id IN (SELECT ticket_id FROM wrong_tickets))
         OR (m.origin = 'reversal' AND EXISTS (SELECT 1 FROM inventory.movements o
                                               WHERE o.id = m.origin_id AND o.company_id = m.company_id
                                                 AND o.origin = 'ticket'
                                                 AND o.origin_id IN (SELECT ticket_id FROM wrong_tickets))) AS pelos_codigos
  FROM inventory.movement_lines l
  JOIN inventory.movements m ON m.id = l.movement_id AND m.company_id = l.company_id
  WHERE l.company_id = :'company_id'::uuid
    AND l.product_id = :'product_id'::uuid
    AND l.owner_id = :'logistics_id'::uuid
)
SELECT CASE WHEN x.pelos_codigos THEN 'tickets dos códigos informados (já na seção 4)' ELSE 'outros' END AS grupo,
       coalesce(h.name, CASE WHEN x.harvest_id IS NULL THEN 'sem safra' ELSE '(safra não encontrada)' END) AS safra,
       CASE x.kind WHEN 'entry' THEN 'Entrada' WHEN 'exit' THEN 'Saída' WHEN 'transfer' THEN 'Transferência'
                   WHEN 'adjustment' THEN 'Ajuste' WHEN 'loss' THEN 'Perda' WHEN 'reversal' THEN 'Estorno'
                   ELSE x.kind END AS tipo,
       CASE x.origin WHEN 'ticket' THEN 'ticket da balança' WHEN 'manual' THEN 'lançamento manual'
                     WHEN 'purchase' THEN 'compra' WHEN 'reversal' THEN 'estorno'
                     WHEN 'harvest_closing' THEN 'fechamento de safra' ELSE x.origin END AS origem,
       x.transfer_purpose AS finalidade,
       x.estornado,
       count(*) AS linhas,
       (sum(x.quantity) / 60000.0)::numeric(16, 2) AS sacas
FROM lines x
LEFT JOIN inventory.harvests h ON h.id = x.harvest_id AND h.company_id = :'company_id'::uuid
GROUP BY 1, h.starts_on, 2, 3, 4, 5, 6
ORDER BY 1 DESC, h.starts_on NULLS FIRST, 2, 3, 4;

\echo '--- Vendas do produto feitas a ele (cobertura de saldo negativo) não canceladas ---'
SELECT s.sold_on AS data,
       CASE s.movement_kind WHEN 'transfer' THEN 'transferência do estoque próprio' ELSE 'saída' END AS tipo,
       CASE s.status WHEN 'pending' THEN 'Pendente' WHEN 'priced' THEN 'Valorizada'
                     WHEN 'reverted' THEN 'Estornada' ELSE s.status END AS situacao,
       coalesce(h.name, CASE WHEN s.harvest_id IS NULL THEN 'sem safra' END) AS safra,
       (s.quantity / 60000.0)::numeric(16, 2) AS sacas,
       (s.price_per_sack / 100.0)::numeric(16, 2) AS preco_sc_rs,
       s.id AS venda_id
FROM finance.sales s
LEFT JOIN inventory.harvests h ON h.id = s.harvest_id AND h.company_id = s.company_id
WHERE s.company_id = :'company_id'::uuid
  AND s.product_id = :'product_id'::uuid
  AND s.buyer_id = :'logistics_id'::uuid
  AND s.status <> 'canceled'
ORDER BY s.sold_on, s.id
LIMIT 200;
\echo 'Uma venda por transferência para ele cobriu um saldo negativo que, depois da correção, não existe mais. O que fazer com ela é decisão do usuário (estornar a transferência pelo sistema ou manter).'

\echo
\echo '=== 8. Outros códigos candidatos (produtor só em saídas, parceiro sem entradas ou negativo) ==='
WITH codes AS (
  SELECT DISTINCT btrim(c) AS code
  FROM unnest(string_to_array(:'codes', ',')) AS c
  WHERE btrim(c) <> ''
),
uses AS (
  SELECT tp.alias_id,
         count(*) FILTER (WHERE t.direction = 'inbound') AS entradas,
         count(*) FILTER (WHERE t.direction = 'outbound') AS saidas,
         sum(t.final_weight_grams) FILTER (WHERE t.direction = 'outbound') AS saidas_g,
         min(t.second_weighing_at) AS primeira,
         max(t.second_weighing_at) AS ultima
  FROM weighing.ticket_participants tp
  JOIN weighing.tickets t ON t.id = tp.ticket_id AND t.company_id = :'company_id'::uuid
  JOIN weighing.ticket_products tpr ON tpr.ticket_id = t.id
  JOIN weighing.product_aliases pa ON pa.id = tpr.alias_id AND pa.company_id = t.company_id
  WHERE tp.partner_type = 'producer'
    AND pa.product_id = :'product_id'::uuid
    AND t.deleted_at IS NULL
  GROUP BY tp.alias_id
),
partner_stock AS (
  SELECT l.owner_id,
         sum(l.quantity) AS saldo,
         sum(l.quantity) FILTER (WHERE m.kind = 'entry') AS entradas_g
  FROM inventory.movement_lines l
  JOIN inventory.movements m ON m.id = l.movement_id AND m.company_id = l.company_id
  WHERE l.company_id = :'company_id'::uuid
    AND l.product_id = :'product_id'::uuid
    AND l.owner_id IS NOT NULL
  GROUP BY l.owner_id
)
SELECT s.name AS balanca,
       a.external_id AS codigo,
       a.name AS nome_na_balanca,
       p.name AS vinculado_a,
       a.partner_id = :'logistics_id'::uuid AS e_o_parceiro_logistico,
       (SELECT string_agg(DISTINCT CASE o.partner_type WHEN 'customer' THEN 'cliente'
                                                       WHEN 'carrier' THEN 'transportadora'
                                                       ELSE o.partner_type END, ', ')
        FROM weighing.participant_aliases o
        WHERE o.company_id = a.company_id AND o.partner_id = a.partner_id
          AND o.partner_type IN ('customer', 'carrier')) AS parceiro_tambem_e,
       u.saidas AS tickets_de_saida,
       (u.saidas_g / 60000.0)::numeric(16, 2) AS saidas_sc,
       (coalesce(ps.entradas_g, 0) / 60000.0)::numeric(16, 2) AS entradas_do_parceiro_sc,
       (coalesce(ps.saldo, 0) / 60000.0)::numeric(16, 2) AS saldo_do_parceiro_sc,
       (u.primeira AT TIME ZONE 'America/Sao_Paulo')::date AS primeira_saida,
       (u.ultima AT TIME ZONE 'America/Sao_Paulo')::date AS ultima_saida
FROM weighing.participant_aliases a
JOIN uses u ON u.alias_id = a.id
JOIN weighing.scales s ON s.id = a.scale_id AND s.company_id = a.company_id
JOIN party.partners p ON p.id = a.partner_id AND p.company_id = a.company_id
LEFT JOIN partner_stock ps ON ps.owner_id = a.partner_id
WHERE a.company_id = :'company_id'::uuid
  AND a.partner_type = 'producer'
  AND NOT a.own_stock
  AND a.partner_id IS NOT NULL
  AND a.partner_id <> :'depositor_id'::uuid
  AND u.entradas = 0
  AND u.saidas > 0
  AND (coalesce(ps.entradas_g, 0) = 0 OR coalesce(ps.saldo, 0) < 0)
  AND NOT (a.partner_id = :'logistics_id'::uuid AND a.external_id IN (SELECT code FROM codes))
ORDER BY coalesce(ps.saldo, 0), s.name, a.external_id
LIMIT 100;
\echo 'Achados só pelo uso (o código só aparece em saídas e o parceiro não trouxe o produto ou está negativo). Quem levou o grão de verdade não se sabe por aqui: confirme cada um antes de incluir numa correção.'

\echo
\echo '=== 9. Conferência depois de aplicar: tickets cuja saída do parceiro logístico já foi estornada ==='
WITH old_exits AS (
  SELECT m.origin_id AS ticket_id, m.id AS movement_id, l.harvest_id, -l.quantity AS qty
  FROM inventory.movements m
  JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id AND l.line = 1
  WHERE m.company_id = :'company_id'::uuid
    AND m.origin = 'ticket'
    AND m.kind = 'exit'
    AND l.product_id = :'product_id'::uuid
    AND l.owner_id = :'logistics_id'::uuid
    AND EXISTS (SELECT 1 FROM inventory.movements r
                WHERE r.company_id = m.company_id AND r.origin = 'reversal' AND r.origin_id = m.id)
),
rows AS (
  SELECT t.id, t.scale_code, t.second_weighing_at, o.qty, o.harvest_id AS safra_antiga,
         k.stock_status, l.owner_id, l.harvest_id AS safra_nova,
         ow.status AS retirada_antiga, nw.status AS retirada_nova, nw.waived_quantity, nwc.value AS taxa_nova,
         (SELECT a.external_id FROM weighing.ticket_participants tp
          JOIN weighing.participant_aliases a ON a.id = tp.alias_id AND a.company_id = :'company_id'::uuid
          WHERE tp.ticket_id = t.id AND tp.partner_type = 'producer') AS codigo_produtor_agora
  FROM old_exits o
  JOIN weighing.tickets t ON t.id = o.ticket_id AND t.company_id = :'company_id'::uuid
  LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  LEFT JOIN inventory.movement_lines l
    ON l.movement_id = k.stock_movement_id AND l.company_id = :'company_id'::uuid AND l.line = 1
  LEFT JOIN finance.withdrawals ow ON ow.company_id = :'company_id'::uuid AND ow.movement_id = o.movement_id
  LEFT JOIN finance.withdrawals nw ON nw.company_id = :'company_id'::uuid AND nw.movement_id = k.stock_movement_id
  LEFT JOIN finance.withdrawal_charges nwc ON nwc.withdrawal_id = nw.id
  WHERE t.direction = 'outbound'
)
SELECT (r.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::date AS data_brasilia,
       r.scale_code AS ticket,
       r.codigo_produtor_agora,
       (r.qty / 60000.0)::numeric(16, 2) AS peso_sc,
       r.stock_status AS situacao_agora,
       CASE WHEN r.owner_id = :'depositor_id'::uuid THEN 'depositante'
            WHEN r.owner_id = :'logistics_id'::uuid THEN 'parceiro logístico'
            WHEN r.owner_id IS NULL AND r.stock_status = 'posted' THEN 'estoque próprio'
            WHEN r.owner_id IS NULL THEN 'não lançado'
            ELSE 'outro parceiro' END AS dono_agora,
       coalesce(ha.name, CASE WHEN r.safra_antiga IS NULL THEN 'sem safra' END) AS safra_antiga,
       CASE WHEN r.stock_status <> 'posted' THEN NULL
            ELSE coalesce(hn.name, CASE WHEN r.safra_nova IS NULL THEN 'sem safra' END) END AS safra_agora,
       CASE WHEN r.stock_status = 'posted'
                 AND r.safra_nova IS DISTINCT FROM CASE WHEN :'target_harvest_id' = '' THEN r.safra_antiga
                                                        ELSE nullif(:'target_harvest_id', '')::uuid END
            THEN 'safra diferente da prévia' END AS observacao,
       CASE r.retirada_antiga WHEN 'canceled' THEN 'Cancelada' WHEN 'reverted' THEN 'Estornada (acerto manual)'
                              WHEN 'pending' THEN 'Pendente' WHEN 'priced' THEN 'Valorizada'
                              ELSE '(sem retirada)' END AS retirada_antiga,
       CASE r.retirada_nova WHEN 'pending' THEN 'Pendente' WHEN 'priced' THEN 'Valorizada'
                            WHEN 'canceled' THEN 'Cancelada' WHEN 'reverted' THEN 'Estornada'
                            ELSE '(sem retirada)' END AS retirada_nova,
       (r.waived_quantity / 60000.0)::numeric(16, 2) AS isento_novo_sc,
       (r.taxa_nova / 100.0)::numeric(16, 2) AS taxa_nova_rs,
       r.id AS ticket_id
FROM rows r
LEFT JOIN inventory.harvests ha ON ha.id = r.safra_antiga AND ha.company_id = :'company_id'::uuid
LEFT JOIN inventory.harvests hn ON hn.id = r.safra_nova AND hn.company_id = :'company_id'::uuid
ORDER BY r.second_weighing_at, r.id
LIMIT 1000;
\echo 'Antes de aplicar, esta seção mostra só correções antigas. Depois, cada ticket corrigido aparece aqui: dono_agora = depositante, retirada_antiga Cancelada e retirada_nova criada (isenta pelo contrato de serviço ou com taxa). Um ticket ainda "reverted" foi estornado e falta relançar.'

ROLLBACK;
