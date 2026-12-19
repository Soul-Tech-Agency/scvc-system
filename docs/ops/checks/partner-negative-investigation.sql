-- Partner negative balance investigation: why a partner's balance of one product is below zero.
-- Written for the logistics company with a large negative soybean balance (R2-Q6, 2026-12-15),
-- whose inbound soybean is suspected not to have been posted in its name; usable for any partner
-- and product. It shows every movement in its name, every ticket where it appears (in any role),
-- the scale codes that point to it or look like it, the inbound tickets where it appears but the
-- grain went to another owner (or was never posted), and the harvest each posting fell into by
-- date (Q-28 (estoque): an inbound ticket goes to the harvest whose period contains its date).
-- Nothing is applied. No UPDATE is ever derived from this output; production data changes only
-- through the application's use cases.
--
-- How to run (psql 12 or later), with a read-only role that can read the party, inventory and
-- weighing schemas. Do not run it during a deploy or a migration. Keep the password off the
-- command line: use ~/.pgpass (mode 0600), PGPASSWORD set in the environment, or a service entry
-- (service=<name> in ~/.pg_service.conf).
--   psql -X -v ON_ERROR_STOP=1 \
--     -v company_id=<uuid of the company in party.companies> \
--     -v partner_id=<uuid of the partner in party.partners> \
--     -v product_id=<uuid of the product in inventory.products> \
--     -f docs/ops/checks/partner-negative-investigation.sql "service=<name>"
--   A value that is not a uuid stops the script before anything is read.
--
-- The output lists ids, names, scale codes, dates and quantities: it is for the user's eyes only.
-- Run it on the user's own machine, never on the agent server, and write the output straight
-- to a file with mode 0600 (umask 077; see README-2026-12-15.md). Never into the repository.
-- Paste into the conversation only the sections and columns the README names for this check:
-- ticket ids, scale codes and figures, never people's or companies' names.
--
-- Read-only: one BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY (every section reads
-- the same snapshot), closed by ROLLBACK. No CREATE, no temp table, no write. The script sets, for
-- its transaction only, statement_timeout = '120s', lock_timeout = '2s', TimeZone = 'UTC' and
-- DateStyle = 'ISO, YMD'. Ticket and movement dates are Brasília dates (America/Sao_Paulo), the
-- date inventory uses to pick a harvest. Quantities in sacas (grams / 60000). Every read is
-- filtered by company_id.
--
-- Terms:
--   his codes: scale participant codes (weighing.participant_aliases) linked to the partner, in
--     any role.
--   look-alike codes: codes of the company not linked to him whose name shares a word of 4 letters
--     or more with his name (legal and generic words left out: ltda, transportes, logística, ...).
--     Found by text only: the user confirms each one.
--   his tickets: tickets of the product (its product code linked to the product, or a movement of
--     the product) with one of his codes or a look-alike code in any role.
--   owner in stock: the owner_id of the ticket's current movement line: him, another partner, or
--     the company's own stock (NULL); "não lançado" when the ticket has no current movement.
--
-- Sections, in order:
--   1  Execução: run time, database, company, partner, product, and the harvests of the product's
--      crop with their periods (removed ones marked).
--   2  Saldo do parceiro por safra.
--   3  Movimentos em nome dele: per harvest, kind, origin and direction, with a TOTAL row and a
--      check that it equals the balance.
--   4  Códigos da balança: his codes and the look-alike codes, per role, with what each is linked
--      to and how many tickets of the product per direction use it; at most 100 rows, with
--      total_de_codigos and a line saying whether the list was cut.
--   5  Tickets em que ele aparece: per direction, his role, code, stock status and owner in stock.
--   6  Entradas em que ele aparece mas o grão NÃO foi para ele: the inbound tickets, one per line,
--      with who the stock went to (or why it was not posted), then their totals.
--   7  Safra pela data: his postings per month, direction, the harvest they fell into and the
--      harvest whose period contains the date; "fora do período" marks the differences.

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
\echo 'Informe -v partner_id=<uuid do parceiro>.'
\quit
\endif
\if :{?product_id}
\else
\echo 'Informe -v product_id=<uuid do produto>.'
\quit
\endif

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '120s';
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
       p.deleted_at IS NOT NULL AS parceiro_removido,
       pr.name AS produto,
       pr.category AS categoria,
       pr.subcategory AS cultura
FROM party.companies c
JOIN party.partners p ON p.company_id = c.id AND p.id = :'partner_id'::uuid
JOIN inventory.products pr ON pr.company_id = c.id AND pr.id = :'product_id'::uuid
WHERE c.id = :'company_id'::uuid;

\echo '--- Safras da cultura do produto ---'
SELECT h.name AS safra,
       h.season AS tipo,
       h.starts_on AS inicio,
       h.ends_on AS fim,
       h.deleted_at IS NOT NULL AS removida,
       h.id AS safra_id
FROM inventory.harvests h
JOIN inventory.products pr ON pr.id = :'product_id'::uuid AND pr.company_id = h.company_id
WHERE h.company_id = :'company_id'::uuid
  AND h.crop = pr.subcategory
ORDER BY h.starts_on, h.id;

\echo
\echo '=== 2. Saldo do parceiro por safra ==='
SELECT coalesce(h.name, CASE WHEN b.harvest_id IS NULL THEN 'sem safra' ELSE '(safra não encontrada)' END) AS safra,
       (b.quantity / 60000.0)::numeric(16, 2) AS saldo_sc
FROM inventory.stock_balances b
LEFT JOIN inventory.harvests h ON h.id = b.harvest_id AND h.company_id = b.company_id
WHERE b.company_id = :'company_id'::uuid
  AND b.product_id = :'product_id'::uuid
  AND b.owner_id = :'partner_id'::uuid
UNION ALL
SELECT 'TOTAL', (coalesce(sum(b.quantity), 0) / 60000.0)::numeric(16, 2)
FROM inventory.stock_balances b
WHERE b.company_id = :'company_id'::uuid
  AND b.product_id = :'product_id'::uuid
  AND b.owner_id = :'partner_id'::uuid;

\echo
\echo '=== 3. Movimentos em nome dele (por safra, tipo, origem e direção) ==='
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
\echo 'estornado = t: o movimento foi estornado depois (o estorno aparece como tipo Estorno). A linha TOTAL soma tudo.'

\echo
\echo '=== 4. Códigos da balança: os ligados a ele e os de nome parecido ==='
WITH words AS (
  SELECT DISTINCT w
  FROM party.partners p
  CROSS JOIN LATERAL regexp_split_to_table(lower(p.name), '[^[:alnum:]]+') AS w
  WHERE p.id = :'partner_id'::uuid
    AND p.company_id = :'company_id'::uuid
    AND char_length(w) >= 4
    AND w !~ '^[0-9]+$'
    AND w NOT IN ('ltda', 'eireli', 'comercio', 'comércio', 'transporte', 'transportes',
                  'transportadora', 'logistica', 'logística', 'agro', 'agricola', 'agrícola',
                  'cereais', 'servicos', 'serviços', 'industria', 'indústria', 'fazenda',
                  'filial', 'matriz', 'armazens', 'armazéns', 'grãos', 'graos')
),
codes AS (
  SELECT a.*,
         a.partner_id IS NOT DISTINCT FROM :'partner_id'::uuid AS dele,
         (SELECT string_agg(w.w, ', ' ORDER BY w.w) FROM words w
          WHERE position(w.w IN lower(coalesce(a.name, '') || ' ' || a.normalized_name)) > 0) AS palavras
  FROM weighing.participant_aliases a
  WHERE a.company_id = :'company_id'::uuid
),
picked AS (
  SELECT * FROM codes WHERE dele OR palavras IS NOT NULL
),
uses AS (
  SELECT tp.alias_id,
         count(*) FILTER (WHERE t.direction = 'inbound') AS entradas,
         count(*) FILTER (WHERE t.direction = 'outbound') AS saidas
  FROM weighing.ticket_participants tp
  JOIN weighing.tickets t ON t.id = tp.ticket_id AND t.company_id = :'company_id'::uuid
  JOIN weighing.ticket_products tpr ON tpr.ticket_id = t.id
  JOIN weighing.product_aliases pa ON pa.id = tpr.alias_id AND pa.company_id = t.company_id
  WHERE pa.product_id = :'product_id'::uuid
    AND t.deleted_at IS NULL
    AND tp.alias_id IN (SELECT id FROM picked)
  GROUP BY tp.alias_id
)
SELECT CASE WHEN x.dele THEN 'ligado a ele' ELSE 'nome parecido' END AS grupo,
       s.name AS balanca,
       CASE x.partner_type WHEN 'producer' THEN 'Produtor (dono do estoque)'
                           WHEN 'customer' THEN 'Cliente (destino/comprador)'
                           WHEN 'carrier' THEN 'Transportadora'
                           WHEN 'grain_merchant' THEN 'Cerealista'
                           WHEN 'driver' THEN 'Motorista'
                           ELSE x.partner_type END AS papel,
       x.external_id AS codigo,
       x.name AS nome_na_balanca,
       CASE WHEN x.own_stock THEN 'estoque próprio da companhia'
            WHEN x.partner_id IS NULL THEN '(sem vínculo)'
            ELSE p.name END AS vinculado_a,
       x.palavras AS palavras_em_comum,
       coalesce(u.entradas, 0) AS tickets_de_entrada,
       coalesce(u.saidas, 0) AS tickets_de_saida,
       count(*) OVER () AS total_de_codigos
FROM picked x
JOIN weighing.scales s ON s.id = x.scale_id AND s.company_id = x.company_id
LEFT JOIN party.partners p ON p.id = x.partner_id AND p.company_id = x.company_id
LEFT JOIN uses u ON u.alias_id = x.id
ORDER BY x.dele DESC, x.partner_type, s.name, x.external_id
LIMIT 100;

WITH words AS (
  SELECT DISTINCT w
  FROM party.partners p
  CROSS JOIN LATERAL regexp_split_to_table(lower(p.name), '[^[:alnum:]]+') AS w
  WHERE p.id = :'partner_id'::uuid
    AND p.company_id = :'company_id'::uuid
    AND char_length(w) >= 4
    AND w !~ '^[0-9]+$'
    AND w NOT IN ('ltda', 'eireli', 'comercio', 'comércio', 'transporte', 'transportes',
                  'transportadora', 'logistica', 'logística', 'agro', 'agricola', 'agrícola',
                  'cereais', 'servicos', 'serviços', 'industria', 'indústria', 'fazenda',
                  'filial', 'matriz', 'armazens', 'armazéns', 'grãos', 'graos')
)
SELECT count(*) AS total_codigos_secao_4
FROM weighing.participant_aliases a
WHERE a.company_id = :'company_id'::uuid
  AND (a.partner_id IS NOT DISTINCT FROM :'partner_id'::uuid
       OR EXISTS (SELECT 1 FROM words w
                  WHERE position(w.w IN lower(coalesce(a.name, '') || ' ' || a.normalized_name)) > 0)) \gset
SELECT :total_codigos_secao_4 > 100 AS secao_4_cortada \gset
\if :secao_4_cortada
\echo 'Lista cortada: mostrados 100 de' :total_codigos_secao_4 'códigos (os ligados a ele vêm primeiro).'
\else
\echo 'Lista completa:' :total_codigos_secao_4 'código(s).'
\endif

\echo
\echo '=== 5. Tickets do produto em que ele aparece (por direção, papel, código, situação e dono no estoque) ==='
WITH words AS (
  SELECT DISTINCT w
  FROM party.partners p
  CROSS JOIN LATERAL regexp_split_to_table(lower(p.name), '[^[:alnum:]]+') AS w
  WHERE p.id = :'partner_id'::uuid
    AND p.company_id = :'company_id'::uuid
    AND char_length(w) >= 4
    AND w !~ '^[0-9]+$'
    AND w NOT IN ('ltda', 'eireli', 'comercio', 'comércio', 'transporte', 'transportes',
                  'transportadora', 'logistica', 'logística', 'agro', 'agricola', 'agrícola',
                  'cereais', 'servicos', 'serviços', 'industria', 'indústria', 'fazenda',
                  'filial', 'matriz', 'armazens', 'armazéns', 'grãos', 'graos')
),
picked AS (
  SELECT a.id, a.partner_id IS NOT DISTINCT FROM :'partner_id'::uuid AS dele
  FROM weighing.participant_aliases a
  WHERE a.company_id = :'company_id'::uuid
    AND (a.partner_id IS NOT DISTINCT FROM :'partner_id'::uuid
         OR EXISTS (SELECT 1 FROM words w
                    WHERE position(w.w IN lower(coalesce(a.name, '') || ' ' || a.normalized_name)) > 0))
),
tickets AS (
  SELECT t.id, t.direction, t.final_weight_grams, k.stock_status, k.stock_movement_id
  FROM weighing.tickets t
  LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  LEFT JOIN weighing.ticket_products tpr ON tpr.ticket_id = t.id
  LEFT JOIN weighing.product_aliases pa ON pa.id = tpr.alias_id AND pa.company_id = t.company_id
  WHERE t.company_id = :'company_id'::uuid
    AND t.deleted_at IS NULL
    AND (pa.product_id = :'product_id'::uuid
         OR EXISTS (SELECT 1 FROM inventory.movements m
                    JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
                    WHERE m.company_id = t.company_id
                      AND m.origin = 'ticket'
                      AND m.origin_id = t.id
                      AND l.product_id = :'product_id'::uuid))
)
SELECT CASE t.direction WHEN 'inbound' THEN 'Entrada' ELSE 'Saída' END AS direcao,
       CASE tp.partner_type WHEN 'producer' THEN 'Produtor (dono do estoque)'
                            WHEN 'customer' THEN 'Cliente (destino/comprador)'
                            WHEN 'carrier' THEN 'Transportadora'
                            WHEN 'grain_merchant' THEN 'Cerealista'
                            WHEN 'driver' THEN 'Motorista'
                            ELSE tp.partner_type END AS papel_dele,
       a.external_id AS codigo,
       CASE WHEN pk.dele THEN 'ligado a ele' ELSE 'nome parecido' END AS codigo_e,
       t.stock_status AS situacao,
       CASE WHEN t.stock_movement_id IS NULL THEN 'não lançado'
            WHEN l.owner_id = :'partner_id'::uuid THEN 'ele'
            WHEN l.owner_id IS NULL THEN 'estoque próprio'
            ELSE 'outro parceiro' END AS dono_no_estoque,
       count(DISTINCT t.id) AS tickets,
       (sum(t.final_weight_grams) / 60000.0)::numeric(16, 2) AS peso_final_sc
FROM tickets t
JOIN weighing.ticket_participants tp ON tp.ticket_id = t.id
JOIN picked pk ON pk.id = tp.alias_id
JOIN weighing.participant_aliases a ON a.id = tp.alias_id AND a.company_id = :'company_id'::uuid
LEFT JOIN inventory.movement_lines l
  ON l.movement_id = t.stock_movement_id
 AND l.company_id = :'company_id'::uuid
 AND l.line = 1
GROUP BY 1, 2, 3, 4, 5, 6
ORDER BY 1, 2, 3, 5, 6;
\echo 'Um ticket aparece em mais de uma linha quando ele está em mais de um papel no mesmo ticket.'

\echo
\echo '=== 6. Entradas em que ele aparece mas o grão NÃO foi lançado em nome dele ==='
WITH words AS (
  SELECT DISTINCT w
  FROM party.partners p
  CROSS JOIN LATERAL regexp_split_to_table(lower(p.name), '[^[:alnum:]]+') AS w
  WHERE p.id = :'partner_id'::uuid
    AND p.company_id = :'company_id'::uuid
    AND char_length(w) >= 4
    AND w !~ '^[0-9]+$'
    AND w NOT IN ('ltda', 'eireli', 'comercio', 'comércio', 'transporte', 'transportes',
                  'transportadora', 'logistica', 'logística', 'agro', 'agricola', 'agrícola',
                  'cereais', 'servicos', 'serviços', 'industria', 'indústria', 'fazenda',
                  'filial', 'matriz', 'armazens', 'armazéns', 'grãos', 'graos')
),
picked AS (
  SELECT a.id, a.partner_id IS NOT DISTINCT FROM :'partner_id'::uuid AS dele
  FROM weighing.participant_aliases a
  WHERE a.company_id = :'company_id'::uuid
    AND (a.partner_id IS NOT DISTINCT FROM :'partner_id'::uuid
         OR EXISTS (SELECT 1 FROM words w
                    WHERE position(w.w IN lower(coalesce(a.name, '') || ' ' || a.normalized_name)) > 0))
),
inbound AS (
  SELECT t.id, t.scale_code, t.second_weighing_at, t.final_weight_grams,
         k.stock_status, k.stock_rejection, k.stock_movement_id
  FROM weighing.tickets t
  LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  LEFT JOIN weighing.ticket_products tpr ON tpr.ticket_id = t.id
  LEFT JOIN weighing.product_aliases pa ON pa.id = tpr.alias_id AND pa.company_id = t.company_id
  WHERE t.company_id = :'company_id'::uuid
    AND t.deleted_at IS NULL
    AND t.direction = 'inbound'
    AND (pa.product_id = :'product_id'::uuid
         OR EXISTS (SELECT 1 FROM inventory.movements m
                    JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
                    WHERE m.company_id = t.company_id
                      AND m.origin = 'ticket'
                      AND m.origin_id = t.id
                      AND l.product_id = :'product_id'::uuid))
    AND EXISTS (SELECT 1 FROM weighing.ticket_participants tp
                JOIN picked pk ON pk.id = tp.alias_id
                WHERE tp.ticket_id = t.id)
),
rows AS (
  SELECT i.*,
         (SELECT string_agg(CASE tp.partner_type WHEN 'producer' THEN 'produtor' WHEN 'customer' THEN 'cliente'
                                                 WHEN 'carrier' THEN 'transportadora' WHEN 'driver' THEN 'motorista'
                                                 WHEN 'grain_merchant' THEN 'cerealista' ELSE tp.partner_type END
                            || ' ' || a.external_id
                            || CASE WHEN pk.dele THEN '' ELSE ' (parecido)' END,
                            ', ' ORDER BY tp.partner_type)
          FROM weighing.ticket_participants tp
          JOIN picked pk ON pk.id = tp.alias_id
          JOIN weighing.participant_aliases a ON a.id = tp.alias_id AND a.company_id = :'company_id'::uuid
          WHERE tp.ticket_id = i.id) AS aparece_como,
         pa.external_id AS codigo_produtor,
         pa.name AS produtor_na_balanca,
         CASE WHEN pa.id IS NULL THEN '(sem produtor no ticket)'
              WHEN pa.own_stock THEN 'estoque próprio'
              WHEN pa.partner_id IS NULL THEN '(código sem vínculo)'
              ELSE pp.name END AS produtor_vinculado_a,
         l.owner_id,
         o.name AS dono_nome,
         h.name AS safra_lancada,
         l.harvest_id
  FROM inbound i
  LEFT JOIN weighing.ticket_participants tpp ON tpp.ticket_id = i.id AND tpp.partner_type = 'producer'
  LEFT JOIN weighing.participant_aliases pa ON pa.id = tpp.alias_id AND pa.company_id = :'company_id'::uuid
  LEFT JOIN party.partners pp ON pp.id = pa.partner_id AND pp.company_id = :'company_id'::uuid
  LEFT JOIN inventory.movement_lines l
    ON l.movement_id = i.stock_movement_id
   AND l.company_id = :'company_id'::uuid
   AND l.line = 1
  LEFT JOIN party.partners o ON o.id = l.owner_id AND o.company_id = :'company_id'::uuid
  LEFT JOIN inventory.harvests h ON h.id = l.harvest_id AND h.company_id = :'company_id'::uuid
  WHERE i.stock_movement_id IS NULL
     OR l.owner_id IS DISTINCT FROM :'partner_id'::uuid
)
SELECT (r.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::date AS data_brasilia,
       r.scale_code AS ticket,
       r.aparece_como,
       r.codigo_produtor,
       r.produtor_na_balanca,
       r.produtor_vinculado_a,
       r.stock_status AS situacao,
       r.stock_rejection AS recusa,
       CASE WHEN r.stock_movement_id IS NULL THEN 'não lançado'
            WHEN r.owner_id IS NULL THEN 'estoque próprio'
            ELSE r.dono_nome END AS foi_para,
       coalesce(r.safra_lancada, CASE WHEN r.stock_movement_id IS NOT NULL AND r.harvest_id IS NULL THEN 'sem safra' END) AS safra,
       (r.final_weight_grams / 60000.0)::numeric(16, 2) AS peso_final_sc,
       r.id AS ticket_id
FROM rows r
ORDER BY r.second_weighing_at, r.id
LIMIT 300;

\echo '--- Totais da seção 6 (todas as linhas, mesmo além das 300 mostradas) ---'
WITH words AS (
  SELECT DISTINCT w
  FROM party.partners p
  CROSS JOIN LATERAL regexp_split_to_table(lower(p.name), '[^[:alnum:]]+') AS w
  WHERE p.id = :'partner_id'::uuid
    AND p.company_id = :'company_id'::uuid
    AND char_length(w) >= 4
    AND w !~ '^[0-9]+$'
    AND w NOT IN ('ltda', 'eireli', 'comercio', 'comércio', 'transporte', 'transportes',
                  'transportadora', 'logistica', 'logística', 'agro', 'agricola', 'agrícola',
                  'cereais', 'servicos', 'serviços', 'industria', 'indústria', 'fazenda',
                  'filial', 'matriz', 'armazens', 'armazéns', 'grãos', 'graos')
),
picked AS (
  SELECT a.id
  FROM weighing.participant_aliases a
  WHERE a.company_id = :'company_id'::uuid
    AND (a.partner_id IS NOT DISTINCT FROM :'partner_id'::uuid
         OR EXISTS (SELECT 1 FROM words w
                    WHERE position(w.w IN lower(coalesce(a.name, '') || ' ' || a.normalized_name)) > 0))
),
inbound AS (
  SELECT t.id, t.final_weight_grams, k.stock_movement_id
  FROM weighing.tickets t
  LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  LEFT JOIN weighing.ticket_products tpr ON tpr.ticket_id = t.id
  LEFT JOIN weighing.product_aliases pa ON pa.id = tpr.alias_id AND pa.company_id = t.company_id
  WHERE t.company_id = :'company_id'::uuid
    AND t.deleted_at IS NULL
    AND t.direction = 'inbound'
    AND (pa.product_id = :'product_id'::uuid
         OR EXISTS (SELECT 1 FROM inventory.movements m
                    JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
                    WHERE m.company_id = t.company_id
                      AND m.origin = 'ticket'
                      AND m.origin_id = t.id
                      AND l.product_id = :'product_id'::uuid))
    AND EXISTS (SELECT 1 FROM weighing.ticket_participants tp
                WHERE tp.ticket_id = t.id AND tp.alias_id IN (SELECT id FROM picked))
)
SELECT CASE WHEN i.stock_movement_id IS NULL THEN 'não lançado'
            WHEN l.owner_id IS NULL THEN 'estoque próprio'
            WHEN l.owner_id = :'partner_id'::uuid THEN 'ele (para comparar)'
            ELSE 'outro parceiro' END AS foi_para,
       count(*) AS tickets,
       (sum(i.final_weight_grams) / 60000.0)::numeric(16, 2) AS peso_final_sc
FROM inbound i
LEFT JOIN inventory.movement_lines l
  ON l.movement_id = i.stock_movement_id
 AND l.company_id = :'company_id'::uuid
 AND l.line = 1
GROUP BY 1
ORDER BY 1;

\echo
\echo '=== 7. Safra pela data: os lançamentos em nome dele, por mês ==='
WITH crop_harvests AS (
  SELECT h.id, h.name, h.starts_on, h.ends_on
  FROM inventory.harvests h
  JOIN inventory.products pr ON pr.id = :'product_id'::uuid AND pr.company_id = h.company_id
  WHERE h.company_id = :'company_id'::uuid
    AND h.crop = pr.subcategory
    AND h.deleted_at IS NULL
),
lines AS (
  SELECT m.kind,
         m.origin,
         (m.occurred_at AT TIME ZONE 'America/Sao_Paulo')::date AS dia,
         l.harvest_id,
         l.quantity
  FROM inventory.movement_lines l
  JOIN inventory.movements m ON m.id = l.movement_id AND m.company_id = l.company_id
  WHERE l.company_id = :'company_id'::uuid
    AND l.product_id = :'product_id'::uuid
    AND l.owner_id = :'partner_id'::uuid
)
SELECT to_char(x.dia, 'YYYY-MM') AS mes,
       CASE WHEN x.quantity > 0 THEN 'aumenta' ELSE 'diminui' END AS direcao,
       CASE x.kind WHEN 'entry' THEN 'Entrada' WHEN 'exit' THEN 'Saída' WHEN 'transfer' THEN 'Transferência'
                   WHEN 'adjustment' THEN 'Ajuste' WHEN 'loss' THEN 'Perda' WHEN 'reversal' THEN 'Estorno'
                   ELSE x.kind END AS tipo,
       coalesce(hl.name, CASE WHEN x.harvest_id IS NULL THEN 'sem safra' ELSE '(safra removida ou não encontrada)' END) AS safra_lancada,
       coalesce(hd.name, '(nenhuma safra contém a data)') AS safra_que_contem_a_data,
       CASE WHEN x.harvest_id IS NOT DISTINCT FROM hd.id THEN '' ELSE 'fora do período' END AS observacao,
       min(x.dia) AS primeira_data,
       max(x.dia) AS ultima_data,
       count(*) AS lancamentos,
       (sum(x.quantity) / 60000.0)::numeric(16, 2) AS sacas
FROM lines x
LEFT JOIN inventory.harvests hl ON hl.id = x.harvest_id AND hl.company_id = :'company_id'::uuid
LEFT JOIN LATERAL (
  SELECT c.id, c.name FROM crop_harvests c
  WHERE x.dia BETWEEN c.starts_on AND c.ends_on
  ORDER BY c.starts_on DESC, c.id DESC
  LIMIT 1
) hd ON true
GROUP BY 1, 2, 3, 4, 5, 6
ORDER BY 1, 2, 3, 4;
\echo 'Uma entrada vai para a safra que contém a data. Uma saída vai para a safra mais recente já iniciada com saldo; sem saldo, ela pode ficar em outra safra ou sem safra — "fora do período" numa saída não é erro por si só.'

ROLLBACK;
