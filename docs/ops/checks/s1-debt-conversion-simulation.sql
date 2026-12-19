-- P-1 (#127/#128, ADR 0046 D3.7): simulation of the conversion of a sócio's whole negative balance
-- of one grain product into his sócio account. The conversion, as designed, is one transfer from the
-- company's own stock of the same product and harvest to the sócio, for the whole open quantity of
-- that harvest, refused (insufficient_stock) when the company's own balance of that harvest is
-- smaller. This script computes, per harvest, whether that refusal would happen today and by how
-- much. Nothing is applied and nothing is simulated by writing: it only reads balances.
--
-- How to run (psql 12 or later), with a read-only role that can read the party, inventory and
-- finance schemas. Do not run it during a deploy or a migration. Keep the password off the command
-- line: use ~/.pgpass (mode 0600), PGPASSWORD set in the environment, or a service entry
-- (service=<name> in ~/.pg_service.conf).
--   psql -X -v ON_ERROR_STOP=1 \
--     -v company_id=<uuid of the company in party.companies> \
--     -v partner_id=<uuid of the sócio in party.partners> \
--     -v product_id=<uuid of the grain product in inventory.products> \
--     -f docs/ops/checks/s1-debt-conversion-simulation.sql "service=<name>"
--   A value that is not a uuid stops the script before anything is read.
--
-- The output lists names, quantities and ids: it is for the user's eyes only.
-- Run it on the user's own machine, never on the agent server, and write the output straight
-- to a file with mode 0600 (umask 077; see README-2026-12-15.md). Never into the repository.
-- Paste into the conversation only the sections and columns the README names for this check:
-- ticket ids, scale codes and figures, never people's or companies' names.
--
-- Read-only: one BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY (every section reads
-- the same snapshot), closed by ROLLBACK. No CREATE, no temp table, no write. The script sets, for
-- its transaction only, statement_timeout = '60s', lock_timeout = '2s', TimeZone = 'UTC' and
-- DateStyle = 'ISO, YMD'. Every read is filtered by company_id. Quantities are stored in grams;
-- sacas are 60 kg (grams / 60000), toneladas grams / 1000000.
--
-- Terms:
--   own stock: inventory.stock_balances with owner_id NULL (the company's own grain).
--   partner balance: owner_id set. Below zero = a grain debt (ADR 0013, ADR 0046 S2).
--   harvest key: (product, harvest); harvest NULL is "sem safra", a key of its own.
--
-- Sections, in order:
--   1  Execução: run time, database, the company, the partner (and whether he is a sócio in the
--      finance settings), the product.
--   2  Simulação por safra: for each harvest key where the partner or the company has a balance:
--      the partner's balance, his debt, the company's own balance, the other partners' debts and
--      deposits in the same key, and the verdict: "seria aceita" or "seria RECUSADA", with the
--      shortfall in sacas.
--   3  Totais do produto: the company's own total, the partner's total, every partner's positive
--      and negative totals, the book total (own + every partner), and the gaps derived from them,
--      in sacas and toneladas.
--   4  Como a dívida do parceiro se formou: his movements of the product per harvest, kind, origin
--      and direction, with totals that must equal his balance (column confere).

\set QUIET on
\pset footer off
\pset pager off
\pset null ''

\if :{?company_id}
\else
\echo 'Informe -v company_id=<uuid da companhia>.'
\quit
\endif
\if :{?partner_id}
\else
\echo 'Informe -v partner_id=<uuid do sócio>.'
\quit
\endif
\if :{?product_id}
\else
\echo 'Informe -v product_id=<uuid do produto (milho)>.'
\quit
\endif

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '2s';
SET LOCAL TimeZone = 'UTC';
SET LOCAL DateStyle = 'ISO, YMD';
SET LOCAL idle_in_transaction_session_timeout = '600s';

SELECT :'company_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND :'partner_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND :'product_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' AS ids_ok \gset

\if :ids_ok
\else
\echo 'company_id, partner_id e product_id precisam ser uuids (xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx). Nada foi lido.'
ROLLBACK;
\quit
\endif

SELECT EXISTS (SELECT 1 FROM party.companies c WHERE c.id = :'company_id'::uuid) AS companhia_ok,
       EXISTS (SELECT 1 FROM party.partners p
               WHERE p.id = :'partner_id'::uuid AND p.company_id = :'company_id'::uuid) AS parceiro_ok,
       EXISTS (SELECT 1 FROM inventory.products pr
               WHERE pr.id = :'product_id'::uuid AND pr.company_id = :'company_id'::uuid) AS produto_ok \gset

\if :companhia_ok
\else
\echo 'Companhia não encontrada. Nada mais foi lido.'
ROLLBACK;
\quit
\endif
\if :parceiro_ok
\else
\echo 'Parceiro não encontrado nesta companhia. Nada mais foi lido.'
ROLLBACK;
\quit
\endif
\if :produto_ok
\else
\echo 'Produto não encontrado nesta companhia. Nada mais foi lido.'
ROLLBACK;
\quit
\endif

\echo
\echo '=== 1. Execução ==='
SELECT now()::timestamp(0) AS executado_em_utc,
       current_database() AS banco,
       c.name AS companhia,
       p.name AS parceiro,
       array_to_string(p.types, ', ') AS tipos_do_parceiro,
       EXISTS (SELECT 1 FROM finance.settings_shareholders s
               WHERE s.company_id = c.id AND s.partner_id = p.id) AS socio_nas_configuracoes,
       p.deleted_at IS NOT NULL AS parceiro_removido,
       pr.name AS produto,
       pr.category AS categoria,
       pr.subcategory AS cultura,
       pr.deleted_at IS NOT NULL AS produto_removido
FROM party.companies c
JOIN party.partners p ON p.company_id = c.id AND p.id = :'partner_id'::uuid
JOIN inventory.products pr ON pr.company_id = c.id AND pr.id = :'product_id'::uuid
WHERE c.id = :'company_id'::uuid;

\echo
\echo '=== 2. Simulação da conversão por safra (a conversão tira do estoque próprio da mesma safra) ==='
WITH balances AS (
  SELECT b.harvest_id,
         coalesce(sum(b.quantity) FILTER (WHERE b.owner_id = :'partner_id'::uuid), 0) AS partner_q,
         coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NULL), 0) AS own_q,
         coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL
                                            AND b.owner_id <> :'partner_id'::uuid
                                            AND b.quantity < 0), 0) AS others_debt_q,
         coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL
                                            AND b.owner_id <> :'partner_id'::uuid
                                            AND b.quantity > 0), 0) AS others_deposit_q
  FROM inventory.stock_balances b
  WHERE b.company_id = :'company_id'::uuid
    AND b.product_id = :'product_id'::uuid
  GROUP BY b.harvest_id
)
SELECT coalesce(h.name, CASE WHEN x.harvest_id IS NULL THEN 'sem safra' ELSE '(safra não encontrada)' END) AS safra,
       h.starts_on AS inicio,
       h.ends_on AS fim,
       h.deleted_at IS NOT NULL AS safra_removida,
       (x.partner_q / 60000.0)::numeric(16, 2) AS saldo_parceiro_sc,
       (greatest(-x.partner_q, 0) / 60000.0)::numeric(16, 2) AS divida_parceiro_sc,
       (x.own_q / 60000.0)::numeric(16, 2) AS estoque_proprio_sc,
       (-x.others_debt_q / 60000.0)::numeric(16, 2) AS dividas_de_outros_sc,
       (x.others_deposit_q / 60000.0)::numeric(16, 2) AS depositos_de_outros_sc,
       CASE WHEN x.partner_q >= 0 THEN 'sem dívida nesta safra'
            WHEN x.own_q >= -x.partner_q THEN 'seria aceita'
            ELSE 'seria RECUSADA' END AS conversao,
       (greatest(-x.partner_q - greatest(x.own_q, 0), 0) / 60000.0)::numeric(16, 2) AS falta_no_estoque_proprio_sc,
       CASE WHEN x.partner_q < 0 AND x.own_q >= -x.partner_q
            THEN ((x.own_q + x.partner_q) / 60000.0)::numeric(16, 2) END AS estoque_proprio_depois_sc,
       x.harvest_id AS safra_id
FROM balances x
LEFT JOIN inventory.harvests h ON h.id = x.harvest_id AND h.company_id = :'company_id'::uuid
WHERE x.partner_q <> 0 OR x.own_q <> 0
ORDER BY h.starts_on NULLS LAST, safra;

\echo
\echo '=== 3. Totais do produto na companhia (todas as safras e sem safra) ==='
WITH t AS (
  SELECT coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NULL), 0) AS own_q,
         coalesce(sum(b.quantity) FILTER (WHERE b.owner_id = :'partner_id'::uuid), 0) AS partner_q,
         coalesce(sum(b.quantity) FILTER (WHERE b.owner_id = :'partner_id'::uuid AND b.quantity < 0), 0) AS partner_debt_q,
         coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL AND b.quantity > 0), 0) AS partners_pos_q,
         coalesce(sum(b.quantity) FILTER (WHERE b.owner_id IS NOT NULL AND b.quantity < 0), 0) AS partners_neg_q,
         count(DISTINCT b.owner_id) FILTER (WHERE b.owner_id IS NOT NULL AND b.quantity > 0) AS partners_pos_n,
         count(DISTINCT b.owner_id) FILTER (WHERE b.owner_id IS NOT NULL AND b.quantity < 0) AS partners_neg_n
  FROM inventory.stock_balances b
  WHERE b.company_id = :'company_id'::uuid
    AND b.product_id = :'product_id'::uuid
),
figures(ordem, item, gramas, parceiros) AS (
  SELECT 1, 'A. Estoque próprio da companhia', own_q, NULL::bigint FROM t
  UNION ALL SELECT 2, 'B. Saldo do parceiro (todas as safras)', partner_q, NULL FROM t
  UNION ALL SELECT 3, 'C. Dívida do parceiro (soma das safras negativas)', partner_debt_q, NULL FROM t
  UNION ALL SELECT 4, 'D. Saldos positivos de todos os parceiros (grão de terceiros guardado)', partners_pos_q, partners_pos_n FROM t
  UNION ALL SELECT 5, 'E. Saldos negativos de todos os parceiros (dívidas de grão)', partners_neg_q, partners_neg_n FROM t
  UNION ALL SELECT 6, 'F. Saldo de todos os parceiros (D + E)', partners_pos_q + partners_neg_q, NULL FROM t
  UNION ALL SELECT 7, 'G. Estoque próprio menos a dívida do parceiro (A + C)', own_q + partner_debt_q, NULL FROM t
  UNION ALL SELECT 8, 'H. Estoque próprio menos todas as dívidas (A + E)', own_q + partners_neg_q, NULL FROM t
  UNION ALL SELECT 9, 'I. Total no livro: próprio + todos os parceiros (A + F) = o que deveria estar no armazém', own_q + partners_pos_q + partners_neg_q, NULL FROM t
)
SELECT item,
       (gramas / 60000.0)::numeric(16, 2) AS sacas,
       (gramas / 1000000.0)::numeric(16, 3) AS toneladas,
       parceiros
FROM figures
ORDER BY ordem;

\echo
\echo '=== 4. Como o saldo do parceiro se formou (movimentos do produto em nome dele) ==='
WITH lines AS (
  SELECT l.harvest_id,
         m.kind,
         m.origin,
         m.transfer_purpose,
         l.quantity,
         EXISTS (SELECT 1 FROM inventory.movements r
                 WHERE r.company_id = m.company_id
                   AND r.origin = 'reversal'
                   AND r.origin_id = m.id) AS estornado
  FROM inventory.movement_lines l
  JOIN inventory.movements m ON m.id = l.movement_id AND m.company_id = l.company_id
  WHERE l.company_id = :'company_id'::uuid
    AND l.product_id = :'product_id'::uuid
    AND l.owner_id = :'partner_id'::uuid
)
SELECT CASE WHEN GROUPING(x.harvest_id) = 1 THEN 'TOTAL'
            ELSE coalesce(h.name, CASE WHEN x.harvest_id IS NULL THEN 'sem safra' ELSE '(safra não encontrada)' END)
       END AS safra,
       CASE x.kind WHEN 'entry' THEN 'Entrada' WHEN 'exit' THEN 'Saída' WHEN 'transfer' THEN 'Transferência'
                   WHEN 'adjustment' THEN 'Ajuste' WHEN 'loss' THEN 'Perda' WHEN 'reversal' THEN 'Estorno'
                   ELSE x.kind END AS tipo,
       CASE x.origin WHEN 'ticket' THEN 'ticket da balança' WHEN 'manual' THEN 'lançamento manual'
                     WHEN 'purchase' THEN 'compra' WHEN 'reversal' THEN 'estorno'
                     WHEN 'harvest_closing' THEN 'fechamento de safra' ELSE x.origin END AS origem,
       x.transfer_purpose AS finalidade,
       CASE WHEN GROUPING(x.harvest_id) = 1 THEN NULL
            WHEN x.quantity > 0 THEN 'aumenta' ELSE 'diminui' END AS direcao,
       x.estornado,
       count(*) AS linhas,
       (sum(x.quantity) / 60000.0)::numeric(16, 2) AS sacas
FROM lines x
LEFT JOIN inventory.harvests h ON h.id = x.harvest_id AND h.company_id = :'company_id'::uuid
GROUP BY GROUPING SETS ((h.starts_on, h.name, x.harvest_id, x.kind, x.origin, x.transfer_purpose,
                         x.quantity > 0, x.estornado), ())
ORDER BY GROUPING(x.harvest_id), h.starts_on NULLS LAST, h.name, x.kind, x.origin, x.quantity > 0;

SELECT (coalesce((SELECT sum(l.quantity) FROM inventory.movement_lines l
                  WHERE l.company_id = :'company_id'::uuid
                    AND l.product_id = :'product_id'::uuid
                    AND l.owner_id = :'partner_id'::uuid), 0)
        = coalesce((SELECT sum(b.quantity) FROM inventory.stock_balances b
                    WHERE b.company_id = :'company_id'::uuid
                      AND b.product_id = :'product_id'::uuid
                      AND b.owner_id = :'partner_id'::uuid), 0)) AS confere_movimentos_com_saldo;
\echo 'A linha TOTAL soma os movimentos; confere_movimentos_com_saldo = t quando ela é igual ao saldo do parceiro.'

ROLLBACK;
