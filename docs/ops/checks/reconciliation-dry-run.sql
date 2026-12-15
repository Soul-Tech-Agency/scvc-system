-- Reconciliation dry run 1-D: ADR 0043 section 8 (checks RC-0 to RC-8) as revised in section 12.7;
-- spec docs/product/features/contract-reconciliation.md, AC-48. How to run and read it: README.md here.
--
-- NEVER COMMIT THE OUTPUT. It holds names, amounts and descriptions of one company. Write it to a
-- 0600 file outside every worktree (~/private/dryruns/), share it privately, delete it after 1-H.
--
-- Read-only on the company's data. In one psql session, on the primary:
--   1. SET statement_timeout and friends (session);
--   2. CREATE TEMP TABLE for the sheet's CSVs and \copy them (client side, from the current
--      directory: run psql from the folder that holds the CSVs);
--   3. CREATE TEMP VIEW / FUNCTION in pg_temp (definitions only), and for each view an empty temp
--      table of the same shape (CREATE TEMP TABLE ... WITH NO DATA): a read-only transaction can't
--      create tables, but it may insert into temporary ones;
--   4. BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY: the views are copied into their
--      temp tables (one snapshot, each computed once), then every RC block reads them;
--   5. ROLLBACK. Temporary objects vanish with the session.
-- Run it off-peak. Needs only CONNECT and TEMPORARY on the database and SELECT on the tables and
-- columns the README lists. search_path is pg_catalog, pg_temp: every table is schema-qualified.
-- Nothing is written outside pg_temp. Every input is a psql variable interpolated as a quoted
-- literal (:'name'); every view filters company_id = :'company_id'; text patterns go through
-- pg_temp.like_escape before ILIKE, and contract codes through pg_temp.regex_escape before a regex.
--
-- Variables (-v name=value, or \set lines in a private file passed with -f before this one):
--   company_id               required, the company's uuid
--   produto                  default milho   (contracts in scope: product name contains it)
--   safra                    default 2026    (and harvest name or season contains it)
--   tolerancia_centavos      default 100     (RC-3 amount rule: ± R$ 1,00)
--   janela_dias              default 60      (RC-3 date rule: 0..N days after the load)
--   dias_ticket              default 1       (RC-1c warning: ticket date vs sheet date differ by more)
--   fuso                     default America/Sao_Paulo (the ticket's local date)
--   excluir_contratos        default empty   (RC-7: system contract uuids, comma separated)
--   excluir_codigos_planilha default empty   (RC-7: sheet contract codes, comma separated)
--   excluir_tickets          default empty   (RC-7: ticket codes, comma separated)
--   excluir_lancamentos      default empty   (RC-7: lançamento uuids, comma separated)
--   r8_venda, r8_alocacao, r8_titulo  default empty (RC-8; the block is skipped when r8_titulo is empty)
-- Files read from the current directory (made by tools/xlsx_to_csv.py):
--   contratos_venda.csv, saida.csv, fixacoes.csv, pagamentos_agregados.csv, mapa_contratos.csv

\set ON_ERROR_STOP on
\set AUTOCOMMIT on
\set QUIET on
\pset footer off
\pset null '-'

\if :{?company_id}
\else
\echo 'erro: informe -v company_id=<uuid da empresa>'
\quit
\endif
\if :{?produto}
\else
\set produto milho
\endif
\if :{?safra}
\else
\set safra 2026
\endif
\if :{?tolerancia_centavos}
\else
\set tolerancia_centavos 100
\endif
\if :{?janela_dias}
\else
\set janela_dias 60
\endif
\if :{?dias_ticket}
\else
\set dias_ticket 1
\endif
\if :{?fuso}
\else
\set fuso America/Sao_Paulo
\endif
\if :{?excluir_contratos}
\else
\set excluir_contratos ''
\endif
\if :{?excluir_codigos_planilha}
\else
\set excluir_codigos_planilha ''
\endif
\if :{?excluir_tickets}
\else
\set excluir_tickets ''
\endif
\if :{?excluir_lancamentos}
\else
\set excluir_lancamentos ''
\endif
\if :{?r8_venda}
\else
\set r8_venda ''
\endif
\if :{?r8_alocacao}
\else
\set r8_alocacao ''
\endif
\if :{?r8_titulo}
\else
\set r8_titulo ''
\endif

SET search_path = pg_catalog, pg_temp;
SET statement_timeout = '60s';
SET lock_timeout = '2s';
SET idle_in_transaction_session_timeout = '600s';
SET TimeZone = 'UTC';
SET DateStyle = 'ISO, YMD';

CREATE TEMP TABLE dr_params AS
SELECT :'company_id'::uuid AS company_id,
       :'produto'::text AS produto,
       :'safra'::text AS safra,
       :'tolerancia_centavos'::bigint AS tolerance,
       :'janela_dias'::int AS window_days,
       :'dias_ticket'::int AS ticket_days,
       (now() AT TIME ZONE :'fuso') IS NOT NULL AS time_zone_valid,
       :'fuso'::text AS time_zone,
       COALESCE(regexp_split_to_array(NULLIF(btrim(:'excluir_contratos'), ''), '\s*,\s*')::uuid[], '{}') AS excluded_contracts,
       COALESCE(regexp_split_to_array(NULLIF(upper(btrim(:'excluir_codigos_planilha')), ''), '\s*,\s*'), '{}') AS excluded_codes,
       COALESCE(regexp_split_to_array(NULLIF(btrim(:'excluir_tickets'), ''), '\s*,\s*'), '{}') AS excluded_tickets,
       COALESCE(regexp_split_to_array(NULLIF(btrim(:'excluir_lancamentos'), ''), '\s*,\s*')::uuid[], '{}') AS excluded_transactions;

CREATE FUNCTION pg_temp.like_escape(value text) RETURNS text
LANGUAGE sql IMMUTABLE STRICT
AS $$ SELECT replace(replace(replace(value, '\', '\\'), '%', '\%'), '_', '\_') $$;

CREATE FUNCTION pg_temp.regex_escape(value text) RETURNS text
LANGUAGE sql IMMUTABLE STRICT
AS $$ SELECT regexp_replace(value, '([]\\^$.*+?(){}|/[-])', '\\\1', 'g') $$;

CREATE FUNCTION pg_temp.sacks(grams numeric) RETURNS numeric
LANGUAGE sql IMMUTABLE
AS $$ SELECT round(grams / 60000.0, 2) $$;

CREATE TEMP TABLE dr_sheet_contracts_raw (
  linha int, codigo text, produto text, safra text, sacas text, preco_saca text,
  tipo_preco text, entrega_inicio text, entrega_fim text, recebimento_previsto text,
  valor_recebido text, status text
);
CREATE TEMP TABLE dr_sheet_loads_raw (
  linha int, data text, kg text, sacas text, ticket text, contrato text,
  preco_saca text, valor text, forma_pagto text, vencimento text, pago_em text, status text
);
CREATE TEMP TABLE dr_sheet_fixations_raw (
  linha int, data text, tipo text, contrato text, sacas text, preco_saca text, valor text, pago_em text
);
CREATE TEMP TABLE dr_aggregated_raw (grupo text, ticket text, valor_pago text, data_pago text);
CREATE TEMP TABLE dr_map_raw (codigo_planilha text, numero_sistema text);

\copy pg_temp.dr_sheet_contracts_raw FROM 'contratos_venda.csv' WITH (FORMAT csv, HEADER MATCH)
\copy pg_temp.dr_sheet_loads_raw FROM 'saida.csv' WITH (FORMAT csv, HEADER MATCH)
\copy pg_temp.dr_sheet_fixations_raw FROM 'fixacoes.csv' WITH (FORMAT csv, HEADER MATCH)
\copy pg_temp.dr_aggregated_raw FROM 'pagamentos_agregados.csv' WITH (FORMAT csv, HEADER MATCH)
\copy pg_temp.dr_map_raw FROM 'mapa_contratos.csv' WITH (FORMAT csv, HEADER MATCH)

CREATE TEMP TABLE dr_sheet_contracts AS
SELECT linha, upper(btrim(codigo)) AS code,
       round(sacas::numeric * 60000)::bigint AS grams,
       round(NULLIF(preco_saca, '')::numeric * 100)::bigint AS price_cents,
       tipo_preco, NULLIF(entrega_inicio, '')::date AS delivery_from, NULLIF(entrega_fim, '')::date AS delivery_until,
       round(COALESCE(NULLIF(valor_recebido, ''), '0')::numeric * 100)::bigint AS received_cents
  FROM pg_temp.dr_sheet_contracts_raw;

CREATE TEMP TABLE dr_sheet_loads (
  linha int PRIMARY KEY,
  load_date date NOT NULL,
  grams bigint NOT NULL CHECK (grams > 0),
  sacas numeric,
  ticket text NOT NULL CHECK (ticket ~ '^[0-9]{1,9}$'),
  code text,
  price_cents bigint,
  value_cents bigint,
  paid_on text,
  status text
);
INSERT INTO pg_temp.dr_sheet_loads
SELECT linha, data::date, round(kg::numeric * 1000)::bigint, NULLIF(sacas, '')::numeric, btrim(ticket),
       NULLIF(upper(btrim(contrato)), ''),
       round(NULLIF(preco_saca, '')::numeric * 100)::bigint,
       round(NULLIF(valor, '')::numeric * 100)::bigint,
       pago_em, status
  FROM pg_temp.dr_sheet_loads_raw;

CREATE TEMP TABLE dr_sheet_fixations AS
SELECT linha, data::date AS fixed_on, upper(btrim(tipo)) AS kind, upper(btrim(contrato)) AS code,
       round(sacas::numeric * 60000)::bigint AS grams
  FROM pg_temp.dr_sheet_fixations_raw;

CREATE TEMP TABLE dr_aggregated (
  grupo text NOT NULL,
  ticket text NOT NULL CHECK (ticket ~ '^[0-9]{1,9}$'),
  paid_cents bigint,
  paid_on date
);
INSERT INTO pg_temp.dr_aggregated
SELECT btrim(grupo), btrim(ticket), round(NULLIF(valor_pago, '')::numeric * 100)::bigint, NULLIF(data_pago, '')::date
  FROM pg_temp.dr_aggregated_raw;

CREATE TEMP TABLE dr_map AS
SELECT upper(btrim(codigo_planilha)) AS code, btrim(numero_sistema) AS number FROM pg_temp.dr_map_raw;

SELECT to_regclass('finance.sale_allocations') IS NOT NULL AS has_allocations,
       to_regclass('finance.part_title_links') IS NOT NULL AS has_title_links,
       to_regclass('finance.transaction_uses') IS NOT NULL AS has_transaction_uses,
       to_regclass('finance.sale_allocation_legacy_links') IS NOT NULL AS has_legacy_links,
       EXISTS (SELECT 1 FROM information_schema.columns
                WHERE table_schema = 'finance' AND table_name = 'titles' AND column_name = 'reversed_by_offset_id') AS has_title_reversal
\gset

\if :has_allocations
CREATE TEMP VIEW dr_active_allocations_v AS
SELECT a.id AS allocation_id, a.sale_id, a.contract_id, a.quantity
  FROM finance.sale_allocations a
 WHERE a.company_id = :'company_id' AND a.ended_at IS NULL;
\else
CREATE TEMP VIEW dr_active_allocations_v AS
SELECT s.id AS allocation_id, s.id AS sale_id, s.contract_id, s.quantity
  FROM finance.sales s
 WHERE s.company_id = :'company_id' AND s.contract_id IS NOT NULL;
\endif
CREATE TEMP TABLE dr_active_allocations AS SELECT * FROM pg_temp.dr_active_allocations_v WITH NO DATA;

\if :has_title_links
CREATE TEMP VIEW dr_existing_title_links_v AS
SELECT l.title_id, sum(l.amount)::bigint AS amount
  FROM finance.part_title_links l
 WHERE l.company_id = :'company_id'
   AND NOT EXISTS (SELECT 1 FROM finance.part_title_link_ends e WHERE e.link_id = l.id)
 GROUP BY l.title_id;
\else
CREATE TEMP VIEW dr_existing_title_links_v AS
SELECT NULL::uuid AS title_id, 0::bigint AS amount WHERE false;
\endif
CREATE TEMP TABLE dr_existing_title_links AS SELECT * FROM pg_temp.dr_existing_title_links_v WITH NO DATA;

\if :has_transaction_uses
CREATE TEMP VIEW dr_existing_uses_v AS
SELECT u.transaction_id, sum(u.amount)::bigint AS amount
  FROM finance.transaction_uses u
 WHERE u.company_id = :'company_id'
   AND NOT EXISTS (SELECT 1 FROM finance.transaction_use_ends e WHERE e.use_id = u.id)
 GROUP BY u.transaction_id;
\else
CREATE TEMP VIEW dr_existing_uses_v AS
SELECT NULL::uuid AS transaction_id, 0::bigint AS amount WHERE false;
\endif
CREATE TEMP TABLE dr_existing_uses AS SELECT * FROM pg_temp.dr_existing_uses_v WITH NO DATA;

\if :has_title_reversal
CREATE TEMP VIEW dr_reversed_titles_v AS
SELECT t.id FROM finance.titles t WHERE t.company_id = :'company_id' AND t.reversed_by_offset_id IS NOT NULL;
\else
CREATE TEMP VIEW dr_reversed_titles_v AS
SELECT NULL::uuid AS id WHERE false;
\endif
CREATE TEMP TABLE dr_reversed_titles AS SELECT * FROM pg_temp.dr_reversed_titles_v WITH NO DATA;

CREATE TEMP VIEW dr_contracts_v AS
SELECT c.id, c.number, c.partner_id, c.pricing, c.price_per_sack, c.quantity, c.delivery_from, c.delivery_until, c.notes,
       pr.name AS product, h.name AS harvest,
       (pr.name ILIKE '%' || pg_temp.like_escape(p.produto) || '%'
        AND (h.name ILIKE '%' || pg_temp.like_escape(p.safra) || '%' OR h.season ILIKE '%' || pg_temp.like_escape(p.safra) || '%')) AS in_scope
  FROM finance.contracts c
  CROSS JOIN pg_temp.dr_params p
  JOIN inventory.products pr ON pr.id = c.product_id
  LEFT JOIN inventory.harvests h ON h.id = c.harvest_id
 WHERE c.company_id = :'company_id' AND c.kind = 'sale' AND c.deleted_at IS NULL;
CREATE TEMP TABLE dr_contracts AS SELECT * FROM pg_temp.dr_contracts_v WITH NO DATA;

CREATE TEMP VIEW dr_codes_v AS
SELECT code FROM pg_temp.dr_sheet_contracts
UNION
SELECT code FROM pg_temp.dr_sheet_loads WHERE code IS NOT NULL;
CREATE TEMP TABLE dr_codes AS SELECT * FROM pg_temp.dr_codes_v WITH NO DATA;

CREATE TEMP VIEW dr_contract_match_v AS
WITH candidates AS (
  SELECT k.code, 0 AS rule, c.id
    FROM pg_temp.dr_codes k
    JOIN pg_temp.dr_map m ON m.code = k.code
    JOIN pg_temp.dr_contracts c ON c.number = m.number
  UNION ALL
  SELECT k.code, 1, c.id
    FROM pg_temp.dr_codes k
    JOIN pg_temp.dr_contracts c ON upper(c.number) = k.code
  UNION ALL
  SELECT k.code, 2, c.id
    FROM pg_temp.dr_codes k
    JOIN pg_temp.dr_contracts c
      ON c.notes ~* ('(^|[^[:alnum:]])' || pg_temp.regex_escape(k.code) || '($|[^[:alnum:]])')
  UNION ALL
  SELECT s.code, 3, c.id
    FROM pg_temp.dr_sheet_contracts s
    JOIN pg_temp.dr_contracts c
      ON c.quantity = s.grams
     AND c.price_per_sack IS NOT DISTINCT FROM s.price_cents
     AND c.delivery_from = s.delivery_from
     AND c.delivery_until = s.delivery_until
), best AS (
  SELECT code, min(rule) AS rule FROM candidates GROUP BY code
)
SELECT k.code,
       b.rule,
       CASE b.rule WHEN 0 THEN 'mapa' WHEN 1 THEN 'numero' WHEN 2 THEN 'observacao' WHEN 3 THEN 'dados' END AS rule_name,
       count(DISTINCT x.id) AS found,
       CASE WHEN count(DISTINCT x.id) = 1 THEN min(x.id::text)::uuid END AS contract_id,
       string_agg(DISTINCT c.number, ' ') AS numbers
  FROM pg_temp.dr_codes k
  LEFT JOIN best b ON b.code = k.code
  LEFT JOIN candidates x ON x.code = k.code AND x.rule = b.rule
  LEFT JOIN pg_temp.dr_contracts c ON c.id = x.id
 GROUP BY k.code, b.rule;
CREATE TEMP TABLE dr_contract_match AS SELECT * FROM pg_temp.dr_contract_match_v WITH NO DATA;

CREATE TEMP VIEW dr_ticket_match_v AS
WITH codes AS (
  SELECT DISTINCT ticket FROM pg_temp.dr_sheet_loads
), by_scale_code AS (
  SELECT k.ticket, t.id, t.second_weighing_at
    FROM codes k
    JOIN weighing.tickets t ON t.company_id = :'company_id' AND t.deleted_at IS NULL AND t.scale_code = k.ticket
), by_external AS (
  SELECT k.ticket, t.id, t.second_weighing_at
    FROM codes k
    JOIN weighing.tickets t ON t.company_id = :'company_id' AND t.deleted_at IS NULL AND t.external_id = k.ticket
   WHERE NOT EXISTS (SELECT 1 FROM by_scale_code b WHERE b.ticket = k.ticket)
), found AS (
  SELECT ticket, id, second_weighing_at, 'codigo' AS rule FROM by_scale_code
  UNION ALL
  SELECT ticket, id, second_weighing_at, 'id_balanca' FROM by_external
)
SELECT k.ticket, min(f.rule) AS rule, count(f.id) AS found,
       CASE WHEN count(f.id) = 1 THEN min(f.id::text)::uuid END AS ticket_id,
       CASE WHEN count(f.id) = 1 THEN min((f.second_weighing_at AT TIME ZONE p.time_zone)::date) END AS ticket_date
  FROM codes k
  CROSS JOIN pg_temp.dr_params p
  LEFT JOIN found f ON f.ticket = k.ticket
 GROUP BY k.ticket;
CREATE TEMP TABLE dr_ticket_match AS SELECT * FROM pg_temp.dr_ticket_match_v WITH NO DATA;

CREATE TEMP VIEW dr_ticket_sales_v AS
SELECT m.ticket,
       count(s.id) AS sales,
       count(s.id) FILTER (WHERE s.status IN ('pending', 'priced')) AS live_sales,
       CASE WHEN count(s.id) FILTER (WHERE s.status IN ('pending', 'priced')) = 1
            THEN min(s.id::text) FILTER (WHERE s.status IN ('pending', 'priced'))::uuid END AS sale_id,
       string_agg(s.status, ' ' ORDER BY s.created_at) AS statuses
  FROM pg_temp.dr_ticket_match m
  LEFT JOIN finance.sales s ON s.company_id = :'company_id' AND s.ticket_id = m.ticket_id
 GROUP BY m.ticket;
CREATE TEMP TABLE dr_ticket_sales AS SELECT * FROM pg_temp.dr_ticket_sales_v WITH NO DATA;

CREATE TEMP VIEW dr_loads_v AS
WITH base AS (
  SELECT l.*,
         row_number() OVER (PARTITION BY l.ticket ORDER BY l.linha) AS seq,
         count(*) OVER (PARTITION BY l.ticket) AS parts_in_ticket,
         cm.contract_id, cm.rule_name AS contract_rule, cm.found AS contracts_found, cm.numbers AS contract_numbers,
         cm.rule AS contract_rule_number,
         tm.ticket_id, tm.rule AS ticket_rule, tm.found AS tickets_found, tm.ticket_date,
         ts.sale_id, ts.sales, ts.live_sales, ts.statuses,
         p.excluded_contracts, p.excluded_codes, p.excluded_tickets, p.ticket_days,
         sc.rows AS sheet_contract_rows, sc.grams AS sheet_contract_grams, sc.price_cents AS sheet_contract_price
    FROM pg_temp.dr_sheet_loads l
    CROSS JOIN pg_temp.dr_params p
    LEFT JOIN pg_temp.dr_contract_match cm ON cm.code = l.code
    LEFT JOIN (SELECT code, count(*) AS rows, min(grams) AS grams, min(price_cents) AS price_cents
                 FROM pg_temp.dr_sheet_contracts GROUP BY code) sc ON sc.code = l.code
    LEFT JOIN pg_temp.dr_ticket_match tm ON tm.ticket = l.ticket
    LEFT JOIN pg_temp.dr_ticket_sales ts ON ts.ticket = l.ticket
   WHERE l.code IS NOT NULL
)
SELECT b.linha, b.load_date, b.ticket, b.seq, b.parts_in_ticket, b.grams, b.sacas, b.code, b.contract_rule,
       b.ticket_rule, b.ticket_date,
       b.contract_id, c.number AS contract_number, c.in_scope, c.pricing, c.price_per_sack AS contract_price,
       b.price_cents AS sheet_price, b.value_cents AS sheet_value, b.paid_on, b.status AS sheet_status,
       b.ticket_id, b.sale_id, s.status AS sale_status, s.buyer_id, s.quantity AS sale_grams, s.sold_on,
       CASE WHEN c.pricing = 'fixed' THEN round(b.grams::numeric * c.price_per_sack / 60000)::bigint END AS value_cents,
       array_remove(ARRAY[
         CASE WHEN b.code = ANY (b.excluded_codes) OR b.contract_id = ANY (b.excluded_contracts) OR b.ticket = ANY (b.excluded_tickets)
              THEN 'excluido' END,
         CASE WHEN b.contracts_found IS NULL OR b.contracts_found = 0 THEN 'contrato_nao_encontrado' END,
         CASE WHEN b.contracts_found > 1 THEN 'contrato_ambiguo' END,
         CASE WHEN b.sheet_contract_rows > 1 THEN 'codigo_duplicado_na_aba_contratos' END,
         CASE WHEN b.contract_rule_number IN (1, 2, 3) AND b.sheet_contract_rows = 1
                   AND (c.quantity <> b.sheet_contract_grams OR c.price_per_sack IS DISTINCT FROM b.sheet_contract_price)
              THEN 'contrato_nao_confere' END,
         CASE WHEN b.tickets_found = 0 THEN 'ticket_nao_encontrado' END,
         CASE WHEN b.tickets_found > 1 THEN 'ticket_ambiguo' END,
         CASE WHEN b.tickets_found = 1 AND b.sales = 0 THEN 'venda_nao_encontrada' END,
         CASE WHEN b.tickets_found = 1 AND b.sales > 0 AND b.live_sales = 0 THEN 'venda_cancelada_ou_estornada' END,
         CASE WHEN b.live_sales > 1 THEN 'mais_de_uma_venda' END
       ], NULL) AS blockers,
       array_remove(ARRAY[
         CASE WHEN s.status = 'priced' THEN 'venda_ja_precificada' END,
         CASE WHEN s.id IS NOT NULL AND c.id IS NOT NULL AND s.buyer_id <> c.partner_id
                   AND NOT EXISTS (SELECT 1 FROM finance.contract_buyers cb
                                    WHERE cb.company_id = :'company_id' AND cb.contract_id = c.id AND cb.partner_id = s.buyer_id)
              THEN 'comprador_diferente' END,
         CASE WHEN c.id IS NOT NULL AND NOT c.in_scope THEN 'contrato_fora_do_escopo' END,
         CASE WHEN c.id IS NOT NULL AND b.sheet_contract_rows IS NULL THEN 'contrato_sem_linha_na_aba_contratos' END,
         CASE WHEN b.ticket_rule = 'id_balanca' AND b.tickets_found = 1 THEN 'ticket_pelo_id_da_balanca' END,
         CASE WHEN b.ticket_date IS NOT NULL AND abs(b.ticket_date - b.load_date) > b.ticket_days THEN 'data_ticket_diferente' END,
         CASE WHEN c.pricing = 'to_be_fixed' THEN 'contrato_a_fixar' END,
         CASE WHEN c.pricing = 'fixed' AND b.price_cents IS NOT NULL AND b.price_cents <> c.price_per_sack THEN 'preco_planilha_diferente' END
       ], NULL) AS warnings
  FROM base b
  LEFT JOIN pg_temp.dr_contracts c ON c.id = b.contract_id
  LEFT JOIN finance.sales s ON s.id = b.sale_id AND s.company_id = :'company_id';
CREATE TEMP TABLE dr_loads AS SELECT * FROM pg_temp.dr_loads_v WITH NO DATA;

CREATE TEMP VIEW dr_parts_v AS
SELECT l.*,
       sum(l.grams) OVER (PARTITION BY l.ticket) AS ticket_grams
  FROM pg_temp.dr_loads l
 WHERE cardinality(l.blockers) = 0;
CREATE TEMP TABLE dr_parts AS SELECT * FROM pg_temp.dr_parts_v WITH NO DATA;

CREATE TEMP VIEW dr_sale_nfs_v AS
SELECT n.operation_id AS sale_id, ltrim(substr(n.access_key, 26, 9), '0') AS nf
  FROM finance.fiscal_notes n
 WHERE n.company_id = :'company_id' AND n.operation = 'sale' AND n.status = 'active'
   AND n.access_key ~ '^[0-9]{44}$';
CREATE TEMP TABLE dr_sale_nfs AS SELECT * FROM pg_temp.dr_sale_nfs_v WITH NO DATA;

CREATE TEMP VIEW dr_groups_v AS
WITH members AS (
  SELECT 'parte:' || p.linha AS group_key, 1 AS priority, 'parte' AS kind, p.linha, NULL::bigint AS paid_cents, NULL::date AS paid_on
    FROM pg_temp.dr_parts p
  UNION ALL
  SELECT 'ticket:' || p.ticket, 2, 'ticket', p.linha, NULL, NULL
    FROM pg_temp.dr_parts p
   WHERE p.parts_in_ticket > 1
  UNION ALL
  SELECT 'agregado:' || a.grupo, 3, 'agregado', p.linha, max(a.paid_cents) OVER (PARTITION BY a.grupo), max(a.paid_on) OVER (PARTITION BY a.grupo)
    FROM pg_temp.dr_aggregated a
    JOIN pg_temp.dr_parts p ON p.ticket = a.ticket
  UNION ALL
  SELECT 'dia:' || p.buyer_id || ':' || p.load_date, 4, 'dia', p.linha, NULL, NULL
    FROM pg_temp.dr_parts p
   WHERE (SELECT count(DISTINCT q.ticket) FROM pg_temp.dr_parts q WHERE q.buyer_id = p.buyer_id AND q.load_date = p.load_date) > 1
)
SELECT m.group_key, min(m.priority) AS priority, min(m.kind) AS kind,
       array_agg(DISTINCT m.linha ORDER BY m.linha) AS members,
       CASE WHEN count(DISTINCT p.buyer_id) = 1 THEN min(p.buyer_id::text)::uuid END AS buyer_id,
       COALESCE(max(m.paid_cents), sum(p.value_cents)) AS target_cents,
       bool_and(p.value_cents IS NOT NULL) AS valued,
       min(p.load_date) AS first_date, max(p.load_date) AS last_date, max(m.paid_on) AS paid_on,
       array_agg(DISTINCT p.ticket) AS tickets,
       array_agg(DISTINCT p.sale_id) AS sale_ids,
       (SELECT array_agg(DISTINCT n.nf) FROM pg_temp.dr_sale_nfs n WHERE n.sale_id = ANY (array_agg(p.sale_id))) AS nfs
  FROM members m
  JOIN pg_temp.dr_parts p ON p.linha = m.linha
 GROUP BY m.group_key;
CREATE TEMP TABLE dr_groups AS SELECT * FROM pg_temp.dr_groups_v WITH NO DATA;

CREATE TEMP VIEW dr_title_pool_v AS
SELECT t.id, t.partner_id, t.origin, t.origin_id, t.description, t.fiscal_invoice_id,
       sum(i.amount)::bigint AS amount, sum(i.settled)::bigint AS settled,
       COALESCE((SELECT min(st.settled_on) FROM finance.settlements st
                  WHERE st.company_id = t.company_id AND st.title_id = t.id AND st.deleted_at IS NULL), min(i.due_on)) AS ref_date,
       COALESCE((SELECT l.amount FROM pg_temp.dr_existing_title_links l WHERE l.title_id = t.id), 0) AS linked
  FROM finance.titles t
  JOIN finance.installments i ON i.title_id = t.id AND i.company_id = t.company_id
 WHERE t.company_id = :'company_id' AND t.kind = 'receivable' AND t.deleted_at IS NULL
   AND t.origin IN ('manual', 'sale')
   AND NOT EXISTS (SELECT 1 FROM pg_temp.dr_reversed_titles r WHERE r.id = t.id)
 GROUP BY t.id;
CREATE TEMP TABLE dr_title_pool AS SELECT * FROM pg_temp.dr_title_pool_v WITH NO DATA;

CREATE TEMP VIEW dr_transaction_pool_v AS
SELECT x.id, x.account_id, x.amount, x.occurred_on AS ref_date, x.description,
       COALESCE((SELECT u.amount FROM pg_temp.dr_existing_uses u WHERE u.transaction_id = x.id), 0) AS used
  FROM finance.transactions x
  CROSS JOIN pg_temp.dr_params p
 WHERE x.company_id = :'company_id' AND x.origin = 'manual' AND x.direction = 'in' AND x.deleted_at IS NULL
   AND NOT x.id = ANY (p.excluded_transactions);
CREATE TEMP TABLE dr_transaction_pool AS SELECT * FROM pg_temp.dr_transaction_pool_v WITH NO DATA;

CREATE TEMP VIEW dr_candidates_v AS
WITH raw AS (
  SELECT g.group_key, 'conta_a_receber' AS source, t.id AS money_id, t.origin, t.amount, t.amount - t.linked AS free,
         t.settled, t.linked AS already_used, t.ref_date, t.description,
         (t.origin = 'sale' AND t.origin_id = ANY (g.sale_ids)) AS own_sale
    FROM pg_temp.dr_groups g
    JOIN pg_temp.dr_title_pool t
      ON t.partner_id = g.buyer_id
     AND (t.origin = 'manual' OR t.origin_id = ANY (g.sale_ids))
  UNION ALL
  SELECT g.group_key, 'lancamento', x.id, 'manual', x.amount, x.amount - x.used, x.amount, x.used, x.ref_date, x.description, false
    FROM pg_temp.dr_groups g
    JOIN pg_temp.dr_transaction_pool x ON true
), judged AS (
  SELECT r.*, g.kind, g.priority, g.members, g.target_cents,
         (g.target_cents IS NOT NULL AND abs(r.amount - g.target_cents) <= p.tolerance) AS amount_ok,
         CASE WHEN g.paid_on IS NOT NULL THEN r.ref_date = g.paid_on
              ELSE r.ref_date BETWEEN g.first_date AND g.last_date + p.window_days END AS date_ok,
         (r.own_sale
          OR EXISTS (SELECT 1 FROM unnest(g.tickets) k
                      WHERE r.description ILIKE '%ticket ' || pg_temp.like_escape(k) || '%'
                        AND r.description !~* ('ticket ' || k || '[0-9]'))
          OR EXISTS (SELECT 1 FROM unnest(g.nfs) n
                      WHERE r.description ILIKE '%NF-e ' || pg_temp.like_escape(n) || '%'
                        AND r.description !~* ('NF-e ' || n || '[0-9]'))) AS text_ok
    FROM raw r
    JOIN pg_temp.dr_groups g ON g.group_key = r.group_key
    CROSS JOIN pg_temp.dr_params p
)
SELECT j.*, (j.amount_ok AND j.date_ok AND (j.text_ok OR j.kind = 'agregado') AND j.free > 0) AS complete
  FROM judged j
 WHERE (j.amount_ok AND j.date_ok) OR j.text_ok;
CREATE TEMP TABLE dr_candidates AS SELECT * FROM pg_temp.dr_candidates_v WITH NO DATA;

CREATE TEMP VIEW dr_group_choice_v AS
SELECT c.group_key, count(*) FILTER (WHERE c.complete) AS complete_candidates,
       CASE WHEN count(*) FILTER (WHERE c.complete) = 1
            THEN min(c.source || '|' || c.money_id) FILTER (WHERE c.complete) END AS choice
  FROM pg_temp.dr_candidates c
 GROUP BY c.group_key;
CREATE TEMP TABLE dr_group_choice AS SELECT * FROM pg_temp.dr_group_choice_v WITH NO DATA;

CREATE TEMP VIEW dr_part_choice_v AS
WITH ranked AS (
  SELECT p.linha, g.group_key, g.members, gc.complete_candidates, gc.choice,
         row_number() OVER (PARTITION BY p.linha ORDER BY g.priority, g.group_key) AS rn
    FROM pg_temp.dr_parts p
    JOIN pg_temp.dr_groups g ON p.linha = ANY (g.members)
    JOIN pg_temp.dr_group_choice gc ON gc.group_key = g.group_key
   WHERE gc.complete_candidates >= 1 AND p.value_cents IS NOT NULL
), first AS (
  SELECT linha, group_key, members, complete_candidates, choice FROM ranked WHERE rn = 1
), partial AS (
  SELECT f.group_key
    FROM first f
   WHERE EXISTS (SELECT 1 FROM unnest(f.members) m(linha)
                  WHERE NOT EXISTS (SELECT 1 FROM first o WHERE o.linha = m.linha AND o.group_key = f.group_key))
), contested AS (
  SELECT choice FROM first WHERE choice IS NOT NULL GROUP BY choice HAVING count(DISTINCT group_key) > 1
)
SELECT f.linha, f.group_key,
       split_part(f.choice, '|', 1) AS source, NULLIF(split_part(f.choice, '|', 2), '')::uuid AS money_id,
       CASE WHEN f.complete_candidates > 1 THEN 'ambiguo_varios_candidatos'
            WHEN f.group_key IN (SELECT group_key FROM partial) THEN 'ambiguo_grupo_parcial'
            WHEN f.choice IN (SELECT choice FROM contested) THEN 'ambiguo_dinheiro_disputado'
       END AS reason
  FROM first f;
CREATE TEMP TABLE dr_part_choice AS SELECT * FROM pg_temp.dr_part_choice_v WITH NO DATA;

CREATE TEMP VIEW dr_proposal_v AS
WITH chosen AS (
  SELECT pc.linha, pc.group_key, pc.source, pc.money_id, p.value_cents, p.load_date, p.ticket, p.seq, p.contract_id, p.sale_id,
         CASE pc.source WHEN 'lancamento' THEN x.amount - x.used ELSE t.amount - t.linked END AS free,
         t.settled - t.linked AS title_settled_free
    FROM pg_temp.dr_part_choice pc
    JOIN pg_temp.dr_parts p ON p.linha = pc.linha
    LEFT JOIN pg_temp.dr_transaction_pool x ON pc.source = 'lancamento' AND x.id = pc.money_id
    LEFT JOIN pg_temp.dr_title_pool t ON pc.source = 'conta_a_receber' AND t.id = pc.money_id
   WHERE pc.reason IS NULL
), ordered AS (
  SELECT c.*,
         COALESCE(sum(c.value_cents) OVER (PARTITION BY c.money_id ORDER BY c.load_date, c.linha
                                           ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS before
    FROM chosen c
)
SELECT o.linha, o.group_key, o.source, o.money_id, o.contract_id, o.sale_id, o.value_cents,
       LEAST(o.value_cents, GREATEST(o.free - o.before, 0)) AS used,
       CASE o.source
         WHEN 'lancamento' THEN LEAST(o.value_cents, GREATEST(o.free - o.before, 0))
         ELSE LEAST(LEAST(o.value_cents, GREATEST(o.free - o.before, 0)), GREATEST(o.title_settled_free - o.before, 0))
       END AS received
  FROM ordered o;
CREATE TEMP TABLE dr_proposal AS SELECT * FROM pg_temp.dr_proposal_v WITH NO DATA;

CREATE TEMP VIEW dr_part_result_v AS
SELECT p.linha, p.ticket, p.seq, p.contract_number, p.contract_id, p.sale_id, p.grams, p.value_cents,
       pr.source, pr.money_id, COALESCE(pr.used, 0) AS used, COALESCE(pr.received, 0) AS received,
       COALESCE(pr.used, 0) - COALESCE(p.value_cents, 0) AS difference,
       CASE WHEN pr.linha IS NOT NULL THEN CASE pr.source WHEN 'lancamento' THEN 'existing_transactions' ELSE 'existing_titles' END
            WHEN pc.reason IS NOT NULL THEN pc.reason
            WHEN p.value_cents IS NULL THEN 'sem_valor'
            ELSE 'sem_dinheiro_encontrado' END AS proposal
  FROM pg_temp.dr_parts p
  LEFT JOIN pg_temp.dr_proposal pr ON pr.linha = p.linha
  LEFT JOIN pg_temp.dr_part_choice pc ON pc.linha = p.linha;
CREATE TEMP TABLE dr_part_result AS SELECT * FROM pg_temp.dr_part_result_v WITH NO DATA;

CREATE TEMP VIEW dr_contract_figures_v AS
WITH scope AS (
  SELECT c.id FROM pg_temp.dr_contracts c WHERE c.in_scope
  UNION
  SELECT l.contract_id FROM pg_temp.dr_loads l WHERE l.contract_id IS NOT NULL
), resplit AS (
  SELECT DISTINCT sale_id FROM pg_temp.dr_parts
), live_sales AS (
  SELECT s.* FROM finance.sales s WHERE s.company_id = :'company_id' AND s.status <> 'canceled'
), items_by_contract AS (
  SELECT s.contract_id, s.id AS sale_id, sum(i.quantity) AS grams,
         sum(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL) AS priced_grams,
         sum(i.value) FILTER (WHERE i.price_per_sack IS NOT NULL) AS priced_value
    FROM live_sales s JOIN finance.sale_items i ON i.sale_id = s.id
   WHERE s.contract_id IS NOT NULL
   GROUP BY s.contract_id, s.id
), alloc_by_contract AS (
  SELECT a.contract_id, a.sale_id, a.allocation_id, a.quantity
    FROM pg_temp.dr_active_allocations a JOIN live_sales s ON s.id = a.sale_id
), received_by_sale AS (
  SELECT t.origin_id AS money_of, sum(i.settled) AS settled
    FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id AND i.company_id = t.company_id
   WHERE t.company_id = :'company_id' AND t.kind = 'receivable' AND t.deleted_at IS NULL
     AND t.origin IN ('sale', 'sale_allocation')
   GROUP BY t.origin_id
), before AS (
  SELECT k.id,
         COALESCE((SELECT sum(x.grams) FROM items_by_contract x WHERE x.contract_id = k.id), 0) AS delivered_items,
         COALESCE((SELECT sum(a.quantity) FROM alloc_by_contract a WHERE a.contract_id = k.id), 0) AS delivered_parts,
         COALESCE((SELECT sum(x.priced_grams) FROM items_by_contract x WHERE x.contract_id = k.id), 0) AS priced_grams,
         COALESCE((SELECT sum(x.priced_value) FROM items_by_contract x WHERE x.contract_id = k.id), 0) AS priced_value,
         COALESCE((SELECT sum(r.settled) FROM received_by_sale r
                    WHERE r.money_of IN (SELECT a.allocation_id FROM alloc_by_contract a WHERE a.contract_id = k.id)
                       OR r.money_of IN (SELECT s.id FROM live_sales s WHERE s.contract_id = k.id)), 0) AS received
    FROM scope k
), untouched AS (
  SELECT k.id,
         COALESCE((SELECT sum(a.quantity) FROM alloc_by_contract a
                    WHERE a.contract_id = k.id AND a.sale_id NOT IN (SELECT sale_id FROM resplit)), 0) AS grams,
         COALESCE((SELECT sum(x.priced_value) FROM items_by_contract x
                    WHERE x.contract_id = k.id AND x.sale_id NOT IN (SELECT sale_id FROM resplit)), 0) AS priced_value,
         COALESCE((SELECT sum(r.settled) FROM received_by_sale r
                    WHERE r.money_of IN (SELECT a.allocation_id FROM alloc_by_contract a
                                          WHERE a.contract_id = k.id AND a.sale_id NOT IN (SELECT sale_id FROM resplit))), 0) AS received
    FROM scope k
)
SELECT c.id AS contract_id, c.number, c.in_scope, c.pricing, c.quantity AS contract_grams,
       b.delivered_items, b.delivered_parts, b.priced_grams, b.priced_value, b.received,
       u.grams + COALESCE(sum(r.grams), 0) AS delivered_after,
       CASE WHEN c.pricing = 'fixed' THEN u.grams + COALESCE(sum(r.grams), 0) END AS priced_grams_after,
       u.priced_value + COALESCE(sum(r.value_cents), 0) AS priced_value_after,
       u.received + COALESCE(sum(r.received), 0) AS received_after,
       COALESCE(sum(r.difference), 0) AS difference_total,
       count(r.linha) AS proposed_parts
  FROM scope k
  JOIN pg_temp.dr_contracts c ON c.id = k.id
  JOIN before b ON b.id = k.id
  JOIN untouched u ON u.id = k.id
  LEFT JOIN pg_temp.dr_part_result r ON r.contract_id = k.id
 GROUP BY c.id, c.number, c.in_scope, c.pricing, c.quantity, b.delivered_items, b.delivered_parts, b.priced_grams,
          b.priced_value, b.received, u.grams, u.priced_value, u.received;
CREATE TEMP TABLE dr_contract_figures AS SELECT * FROM pg_temp.dr_contract_figures_v WITH NO DATA;

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;

INSERT INTO pg_temp.dr_active_allocations SELECT * FROM pg_temp.dr_active_allocations_v;
INSERT INTO pg_temp.dr_existing_title_links SELECT * FROM pg_temp.dr_existing_title_links_v;
INSERT INTO pg_temp.dr_existing_uses SELECT * FROM pg_temp.dr_existing_uses_v;
INSERT INTO pg_temp.dr_reversed_titles SELECT * FROM pg_temp.dr_reversed_titles_v;
INSERT INTO pg_temp.dr_contracts SELECT * FROM pg_temp.dr_contracts_v;
INSERT INTO pg_temp.dr_codes SELECT * FROM pg_temp.dr_codes_v;
INSERT INTO pg_temp.dr_contract_match SELECT * FROM pg_temp.dr_contract_match_v;
INSERT INTO pg_temp.dr_ticket_match SELECT * FROM pg_temp.dr_ticket_match_v;
INSERT INTO pg_temp.dr_ticket_sales SELECT * FROM pg_temp.dr_ticket_sales_v;
INSERT INTO pg_temp.dr_loads SELECT * FROM pg_temp.dr_loads_v;
INSERT INTO pg_temp.dr_parts SELECT * FROM pg_temp.dr_parts_v;
INSERT INTO pg_temp.dr_sale_nfs SELECT * FROM pg_temp.dr_sale_nfs_v;
INSERT INTO pg_temp.dr_groups SELECT * FROM pg_temp.dr_groups_v;
INSERT INTO pg_temp.dr_title_pool SELECT * FROM pg_temp.dr_title_pool_v;
INSERT INTO pg_temp.dr_transaction_pool SELECT * FROM pg_temp.dr_transaction_pool_v;
INSERT INTO pg_temp.dr_candidates SELECT * FROM pg_temp.dr_candidates_v;
INSERT INTO pg_temp.dr_group_choice SELECT * FROM pg_temp.dr_group_choice_v;
INSERT INTO pg_temp.dr_part_choice SELECT * FROM pg_temp.dr_part_choice_v;
INSERT INTO pg_temp.dr_proposal SELECT * FROM pg_temp.dr_proposal_v;
INSERT INTO pg_temp.dr_part_result SELECT * FROM pg_temp.dr_part_result_v;
INSERT INTO pg_temp.dr_contract_figures SELECT * FROM pg_temp.dr_contract_figures_v;

\echo '== RUN (guarde a data e a hora: o "pode aplicar" cita esta execução)'
SELECT now() AS executado_em, current_database() AS banco, :'company_id'::uuid AS empresa,
       :'has_allocations'::boolean AS tem_alocacoes, :'has_title_links'::boolean AS tem_vinculos_contas,
       :'has_transaction_uses'::boolean AS tem_usos_lancamentos, :'has_legacy_links'::boolean AS tem_vinculos_legados,
       (SELECT count(*) FROM pg_temp.dr_sheet_contracts) AS contratos_planilha,
       (SELECT count(*) FROM pg_temp.dr_sheet_loads) AS cargas_planilha,
       (SELECT count(DISTINCT grupo) FROM pg_temp.dr_aggregated) AS pagamentos_agregados_informados;

\echo
\echo '== RC-0 contas: saldo e impressão digital dos lançamentos (devem ficar idênticos depois de aplicar)'
SELECT a.id AS conta_id, a.name AS conta, a.kind AS tipo,
       count(x.id) FILTER (WHERE x.deleted_at IS NULL) AS lancamentos,
       COALESCE(sum(x.amount) FILTER (WHERE x.deleted_at IS NULL AND x.direction = 'in'), 0) AS entradas_centavos,
       COALESCE(sum(x.amount) FILTER (WHERE x.deleted_at IS NULL AND x.direction = 'out'), 0) AS saidas_centavos,
       a.opening_balance + COALESCE(sum(x.amount) FILTER (WHERE x.deleted_at IS NULL AND x.direction = 'in'), 0)
         - COALESCE(sum(x.amount) FILTER (WHERE x.deleted_at IS NULL AND x.direction = 'out'), 0) AS saldo_centavos,
       md5(COALESCE(string_agg(x.id::text || '|' || x.direction || '|' || x.amount || '|' || x.occurred_on || '|' || x.origin
                               || '|' || COALESCE(x.category_id::text, '') || '|' || x.version || '|' || COALESCE(x.deleted_at::text, ''),
                               ',' ORDER BY x.id), '')) AS impressao_digital
  FROM finance.accounts a
  LEFT JOIN finance.transactions x ON x.account_id = a.id AND x.company_id = a.company_id
 WHERE a.company_id = :'company_id'
 GROUP BY a.id, a.name, a.kind, a.opening_balance
 ORDER BY a.name, a.id;

\echo
\echo '== RC-1a contratos da planilha: como cada código foi achado no sistema'
SELECT s.linha, s.code AS codigo_planilha, pg_temp.sacks(s.grams) AS sacas_planilha, s.price_cents AS preco_planilha_centavos,
       (SELECT count(*) FROM pg_temp.dr_sheet_contracts d WHERE d.code = s.code) > 1 AS codigo_duplicado,
       m.rule_name AS regra, m.found AS achados, m.numbers AS contratos_sistema, c.in_scope AS no_escopo,
       pg_temp.sacks(c.quantity) AS sacas_sistema, c.price_per_sack AS preco_sistema_centavos,
       CASE WHEN c.id IS NULL THEN NULL
            ELSE (c.quantity = s.grams AND c.price_per_sack IS NOT DISTINCT FROM s.price_cents) END AS confere
  FROM pg_temp.dr_sheet_contracts s
  LEFT JOIN pg_temp.dr_contract_match m ON m.code = s.code
  LEFT JOIN pg_temp.dr_contracts c ON c.id = m.contract_id
 ORDER BY s.linha;

\echo
\echo '== RC-1b contratos de venda do sistema no escopo sem linha na planilha'
SELECT c.number AS contrato, c.product AS produto, c.harvest AS safra, pg_temp.sacks(c.quantity) AS sacas
  FROM pg_temp.dr_contracts c
 WHERE c.in_scope AND NOT EXISTS (SELECT 1 FROM pg_temp.dr_contract_match m WHERE m.contract_id = c.id)
 ORDER BY c.number;

\echo
\echo '== RC-1c cada carga da planilha e a parte que viraria (bloqueios impedem a proposta; avisos não)'
SELECT l.linha, l.load_date AS data, l.ticket, l.seq || '/' || l.parts_in_ticket AS parte, l.sacas, l.grams AS gramas,
       l.code AS contrato_planilha, l.contract_number AS contrato, l.contract_rule AS regra_contrato,
       l.ticket_rule AS regra_ticket, l.ticket_date AS data_ticket, l.sale_status AS status_venda, l.sale_grams AS gramas_venda,
       (SELECT string_agg(c.number, ' ' ORDER BY c.number) FROM pg_temp.dr_active_allocations a
          JOIN pg_temp.dr_contracts c ON c.id = a.contract_id WHERE a.sale_id = l.sale_id) AS partes_hoje,
       l.value_cents AS valor_parte_centavos, l.sheet_value AS valor_planilha_centavos,
       array_to_string(l.blockers, ' ') AS bloqueios, array_to_string(l.warnings, ' ') AS avisos
  FROM pg_temp.dr_loads l
 ORDER BY l.linha;

\echo
\echo '== RC-1d tickets: soma das partes da planilha contra o peso da venda'
SELECT p.ticket, count(*) AS partes, string_agg(p.contract_number, ' -> ' ORDER BY p.seq) AS sequencia,
       sum(p.grams) AS gramas_partes, min(p.sale_grams) AS gramas_venda,
       CASE WHEN sum(p.grams) = min(p.sale_grams) THEN 'alocada'
            WHEN sum(p.grams) < min(p.sale_grams) THEN 'parcialmente_alocada'
            ELSE 'acima_do_peso_da_venda' END AS situacao
  FROM pg_temp.dr_parts p
 GROUP BY p.ticket
 ORDER BY p.ticket::bigint;

\echo
\echo '== RC-1e cargas da planilha sem contrato de venda (não entram na proposta; só contagem)'
SELECT count(*) AS cargas, count(DISTINCT ticket) AS tickets, pg_temp.sacks(sum(grams)) AS sacas
  FROM pg_temp.dr_sheet_loads WHERE code IS NULL;

\echo
\echo '== RC-2 por contrato: antes (hoje) e depois (com as partes e o dinheiro propostos); centavos e gramas'
SELECT f.number AS contrato, f.in_scope AS no_escopo, pg_temp.sacks(f.contract_grams) AS sacas_contrato,
       pg_temp.sacks(f.delivered_items) AS entregue_hoje_sc, pg_temp.sacks(f.delivered_parts) AS entregue_partes_hoje_sc,
       pg_temp.sacks(f.priced_grams) AS precificado_hoje_sc, f.priced_value AS valor_precificado_hoje, f.received AS recebido_hoje,
       f.proposed_parts AS partes_propostas,
       pg_temp.sacks(f.delivered_after) AS entregue_depois_sc, pg_temp.sacks(f.priced_grams_after) AS precificado_depois_sc,
       f.priced_value_after AS valor_precificado_depois, f.received_after AS recebido_depois,
       f.difference_total AS diferenca_conciliacao,
       (f.delivered_after > f.contract_grams) AS acima_do_contrato,
       pg_temp.sacks((SELECT sum(l.grams) FROM pg_temp.dr_sheet_loads l
          JOIN pg_temp.dr_contract_match m ON m.code = l.code WHERE m.contract_id = f.contract_id)) AS carregado_planilha_sc,
       (SELECT sum(s.received_cents) FROM pg_temp.dr_sheet_contracts s
          JOIN pg_temp.dr_contract_match m ON m.code = s.code WHERE m.contract_id = f.contract_id) AS recebido_planilha,
       pg_temp.sacks((SELECT sum(x.grams) FROM pg_temp.dr_sheet_fixations x
          JOIN pg_temp.dr_contract_match m ON m.code = x.code WHERE m.contract_id = f.contract_id AND x.kind = 'VENDA')) AS fixado_planilha_sc
  FROM pg_temp.dr_contract_figures f
 ORDER BY f.number;

\echo
\echo '== RC-3 dinheiro candidato por parte ou grupo (regra: valor ± tolerância, data na janela, ticket/NF-e na descrição)'
\echo '   completo = os três critérios; só um candidato completo por grupo vira proposta; os outros ficam listados, nunca escolhidos'
SELECT c.group_key AS grupo, c.kind AS tipo_grupo, array_to_string(c.members, ',') AS linhas, c.target_cents AS alvo_centavos,
       c.source AS fonte, c.money_id AS id, c.origin AS origem, c.amount AS valor, c.free AS livre, c.settled AS baixado,
       c.ref_date AS data, c.amount_ok AS valor_ok, c.date_ok AS data_ok, c.text_ok AS texto_ok, c.complete AS completo,
       gc.complete_candidates AS completos_no_grupo, c.description AS descricao
  FROM pg_temp.dr_candidates c
  JOIN pg_temp.dr_group_choice gc ON gc.group_key = c.group_key
 ORDER BY c.members[1], c.priority, c.group_key, c.complete DESC, c.source, c.ref_date, c.money_id;

\echo
\echo '== RC-3b pagamentos que parecem agregados (citam 2 ou mais tickets, ou casam com a soma de um dia): precisam da lista de cargas do usuário'
SELECT c.source AS fonte, c.money_id AS id, c.amount AS valor, c.ref_date AS data,
       string_agg(DISTINCT c.group_key, ' ') AS grupos,
       (SELECT count(DISTINCT p.ticket) FROM pg_temp.dr_parts p
         WHERE c.description ILIKE '%ticket ' || pg_temp.like_escape(p.ticket) || '%'
           AND c.description !~* ('ticket ' || p.ticket || '[0-9]')) AS tickets_citados,
       min(c.description) AS descricao
  FROM pg_temp.dr_candidates c
 GROUP BY c.source, c.money_id, c.amount, c.ref_date, c.description
HAVING bool_or(c.kind = 'dia' AND c.amount_ok AND c.date_ok)
    OR (SELECT count(DISTINCT p.ticket) FROM pg_temp.dr_parts p
         WHERE c.description ILIKE '%ticket ' || pg_temp.like_escape(p.ticket) || '%'
           AND c.description !~* ('ticket ' || p.ticket || '[0-9]')) >= 2
 ORDER BY c.ref_date, c.money_id;

\echo
\echo '== RC-3c tickets do pagamentos_agregados.csv que não viraram parte (fora da planilha, sem contrato ou bloqueados): conferir a lista'
SELECT a.grupo, a.ticket,
       CASE WHEN NOT EXISTS (SELECT 1 FROM pg_temp.dr_sheet_loads l WHERE l.ticket = a.ticket) THEN 'ticket_fora_da_planilha'
            WHEN NOT EXISTS (SELECT 1 FROM pg_temp.dr_loads l WHERE l.ticket = a.ticket) THEN 'carga_sem_contrato'
            ELSE 'carga_bloqueada: ' || (SELECT string_agg(DISTINCT b, ' ') FROM pg_temp.dr_loads l, unnest(l.blockers) b WHERE l.ticket = a.ticket)
       END AS motivo
  FROM pg_temp.dr_aggregated a
 WHERE NOT EXISTS (SELECT 1 FROM pg_temp.dr_parts p WHERE p.ticket = a.ticket)
 ORDER BY a.grupo, a.ticket;

\echo
\echo '== RC-4 cada conta a receber ou lançamento proposto: valor, já usado, proposto agora, não alocado depois (negativo = erro, deve ser nenhum)'
SELECT pr.source AS fonte, pr.money_id AS id,
       COALESCE(x.amount, t.amount) AS valor, COALESCE(x.used, t.linked) AS ja_usado,
       sum(pr.used) AS proposto, COALESCE(x.amount, t.amount) - COALESCE(x.used, t.linked) - sum(pr.used) AS nao_alocado_depois,
       string_agg(pr.linha::text, ',' ORDER BY pr.linha) AS linhas
  FROM pg_temp.dr_proposal pr
  LEFT JOIN pg_temp.dr_transaction_pool x ON pr.source = 'lancamento' AND x.id = pr.money_id
  LEFT JOIN pg_temp.dr_title_pool t ON pr.source = 'conta_a_receber' AND t.id = pr.money_id
 GROUP BY pr.source, pr.money_id, x.amount, x.used, t.amount, t.linked
 ORDER BY pr.source, pr.money_id;

SELECT count(*) AS rc4_acima_do_valor_deve_ser_0
  FROM (SELECT pr.money_id
          FROM pg_temp.dr_proposal pr
          LEFT JOIN pg_temp.dr_transaction_pool x ON pr.source = 'lancamento' AND x.id = pr.money_id
          LEFT JOIN pg_temp.dr_title_pool t ON pr.source = 'conta_a_receber' AND t.id = pr.money_id
         GROUP BY pr.money_id, x.amount, x.used, t.amount, t.linked
        HAVING sum(pr.used) > COALESCE(x.amount, t.amount) - COALESCE(x.used, t.linked)) v;

\echo
\echo '== RC-5 por parte: proposta, valor da parte, dinheiro usado, recebido e "Diferença de conciliação" (negativo = a menos)'
SELECT r.linha, r.ticket, r.seq AS parte, r.contract_number AS contrato, pg_temp.sacks(r.grams) AS sacas, r.value_cents AS valor_parte,
       r.proposal AS proposta, r.money_id AS dinheiro_id, r.used AS usado, r.received AS recebido, r.difference AS diferenca
  FROM pg_temp.dr_part_result r
 ORDER BY r.linha;

\echo
\echo '== RC-5b o que não casou, por motivo: ambiguo_varios_candidatos (mais de um completo no primeiro grupo com candidato),'
\echo '   ambiguo_grupo_parcial (o grupo escolhido não vale para todas as suas partes), ambiguo_dinheiro_disputado, sem_valor, sem_dinheiro_encontrado'
SELECT r.proposal AS motivo, count(*) AS partes, sum(r.value_cents) AS valor_centavos
  FROM pg_temp.dr_part_result r
 WHERE r.proposal NOT IN ('existing_transactions', 'existing_titles')
 GROUP BY r.proposal
 ORDER BY r.proposal;

\echo
\echo '== RC-6a vendas da empresa por status (precificadas precisam da B5a para mudar a divisão)'
SELECT s.status, count(*) AS vendas, count(*) FILTER (WHERE s.id IN (SELECT sale_id FROM pg_temp.dr_parts)) AS na_proposta
  FROM finance.sales s
 WHERE s.company_id = :'company_id'
 GROUP BY s.status
 ORDER BY s.status;

\echo
\echo '== RC-6b contas a receber geradas das vendas da proposta que não viram dinheiro de nenhuma parte: ficariam "Estornado"; com baixa, bloqueiam'
SELECT t.id AS conta_id, t.origin AS origem, t.origin_id, sum(i.amount) AS valor, sum(i.settled) AS baixado,
       CASE WHEN sum(i.settled) > 0 THEN 'bloqueia: tem baixa (estornar antes)' ELSE 'ficaria Estornado' END AS efeito
  FROM finance.titles t
  JOIN finance.installments i ON i.title_id = t.id AND i.company_id = t.company_id
 WHERE t.company_id = :'company_id' AND t.kind = 'receivable' AND t.deleted_at IS NULL
   AND ((t.origin = 'sale' AND t.origin_id IN (SELECT sale_id FROM pg_temp.dr_parts))
     OR (t.origin = 'sale_allocation' AND t.origin_id IN (SELECT a.allocation_id FROM pg_temp.dr_active_allocations a
                                                           WHERE a.sale_id IN (SELECT sale_id FROM pg_temp.dr_parts))))
   AND t.id NOT IN (SELECT money_id FROM pg_temp.dr_proposal WHERE source = 'conta_a_receber')
 GROUP BY t.id, t.origin, t.origin_id
 ORDER BY t.origin, t.id;

\echo
\echo '== RC-7a cargas excluídas por regra (retiradas de produtor, ticket em revisão, códigos fora)'
SELECT l.linha, l.load_date AS data, l.ticket, l.code AS contrato_planilha, l.contract_number AS contrato, l.sacas
  FROM pg_temp.dr_loads l
 WHERE 'excluido' = ANY (l.blockers)
 ORDER BY l.linha;

\echo
\echo '== RC-7b lançamentos excluídos por regra (não entram como candidatos)'
SELECT x.id, x.occurred_on AS data, x.direction AS sentido, x.amount AS valor, x.origin AS origem, x.description AS descricao
  FROM finance.transactions x
  CROSS JOIN pg_temp.dr_params p
 WHERE x.company_id = :'company_id' AND x.id = ANY (p.excluded_transactions)
 ORDER BY x.id;

\echo
\echo '== RC-7c valores de exclusão informados que não existem (todos devem ser 0)'
SELECT (SELECT count(*) FROM unnest(p.excluded_contracts) u(id)
         WHERE NOT EXISTS (SELECT 1 FROM finance.contracts c
                            WHERE c.company_id = :'company_id' AND c.id = u.id AND c.kind = 'sale' AND c.deleted_at IS NULL)) AS contratos_nao_achados,
       (SELECT count(*) FROM unnest(p.excluded_transactions) u(id)
         WHERE NOT EXISTS (SELECT 1 FROM finance.transactions x WHERE x.company_id = :'company_id' AND x.id = u.id)) AS lancamentos_nao_achados,
       (SELECT count(*) FROM unnest(p.excluded_tickets) u(code)
         WHERE NOT EXISTS (SELECT 1 FROM pg_temp.dr_sheet_loads l WHERE l.ticket = u.code)) AS tickets_fora_da_planilha,
       (SELECT count(*) FROM unnest(p.excluded_codes) u(code)
         WHERE NOT EXISTS (SELECT 1 FROM pg_temp.dr_codes k WHERE k.code = u.code)) AS codigos_fora_da_planilha
  FROM pg_temp.dr_params p;

\echo
\echo '== TOTAIS das partes (conferir com RC-2, RC-4 e RC-5b)'
SELECT count(*) AS partes,
       count(*) FILTER (WHERE proposal IN ('existing_transactions', 'existing_titles')) AS partes_com_proposta,
       sum(value_cents) AS valor_partes, sum(used) AS dinheiro_usado, sum(received) AS recebido, sum(difference) AS diferencas,
       (SELECT count(*) FROM pg_temp.dr_loads WHERE cardinality(blockers) > 0) AS cargas_bloqueadas
  FROM pg_temp.dr_part_result;

SELECT (:'r8_titulo' <> '') AS run_rc8 \gset
\echo
\if :run_rc8
\echo '== RC-8 resíduo do teste do ticket 658: a venda, a parte e a conta duplicada (todas as condições devem dar true)'
SELECT t.id AS conta_id, t.kind = 'receivable' AS e_conta_a_receber, t.deleted_at IS NULL AS ativa,
       (SELECT sum(i.amount) FROM finance.installments i WHERE i.title_id = t.id AND i.company_id = t.company_id) AS valor,
       NOT EXISTS (SELECT 1 FROM finance.settlements st WHERE st.title_id = t.id AND st.company_id = t.company_id AND st.deleted_at IS NULL) AS sem_baixa,
       NOT EXISTS (SELECT 1 FROM finance.offsets o WHERE o.company_id = t.company_id AND o.sale_id = NULLIF(:'r8_venda', '')::uuid AND o.deleted_at IS NULL) AS venda_sem_compensacao,
       NOT EXISTS (SELECT 1 FROM finance.fiscal_notes n WHERE n.company_id = t.company_id AND n.status = 'active'
                    AND (n.title_id = t.id OR (n.operation = 'sale' AND n.operation_id = NULLIF(:'r8_venda', '')::uuid))) AS sem_nota,
       EXISTS (SELECT 1 FROM finance.sales s WHERE s.id = NULLIF(:'r8_venda', '')::uuid AND s.company_id = t.company_id) AS venda_existe,
       EXISTS (SELECT 1 FROM pg_temp.dr_active_allocations a
                WHERE a.allocation_id = NULLIF(:'r8_alocacao', '')::uuid AND a.sale_id = NULLIF(:'r8_venda', '')::uuid) AS parte_ativa_da_venda
  FROM finance.titles t
 WHERE t.company_id = :'company_id' AND t.id = :'r8_titulo'::uuid;
\if :has_legacy_links
SELECT count(*) = 0 AS rc8_sem_vinculo_legado_a_outra_parte
  FROM finance.sale_allocation_legacy_links k
  JOIN pg_temp.dr_active_allocations a ON a.allocation_id = k.allocation_id
 WHERE k.company_id = :'company_id' AND k.title_id = :'r8_titulo'::uuid
   AND k.sale_id <> NULLIF(:'r8_venda', '')::uuid;
\else
\echo 'RC-8: vínculos legados (S) não existem neste banco; esta condição só pode ser lida depois da 1-0d2 (CR F-23)'
\endif
\else
\echo '== RC-8 pulado: informe -v r8_titulo=<uuid> -v r8_venda=<uuid> -v r8_alocacao=<uuid> (nota privada de operação)'
\endif

ROLLBACK;
