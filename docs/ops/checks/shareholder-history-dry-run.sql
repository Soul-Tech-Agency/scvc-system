-- S5-D (#128, ADR 0047 D9.1): dry run of the history move of one sócio into his current account
-- (conta corrente de sócio). It lists, read-only, what the S5 apply (ADR 0047 D9.2) WOULD post:
-- every proposed ledger entry (kind, direction, date, amount, source keys, description), the checks
-- SH-0 to SH-7 with pass/fail counts, and the items that wait for the user's decision. The ledger
-- tables of ADR 0047 D11 may not exist yet: the script computes the entries from the existing
-- titles, settlements, transactions and marks; where a table of a later slice exists (ledger
-- offsets, source keys, bill links, month closes, account closes), it is read too.
--
-- How to run (psql 12 or later), as the read-only role scvc_dryrun_s5 (see README-2026-12-15.md,
-- section 5), on the primary, off-peak, never during a deploy or a migration. Keep the password off
-- the command line (~/.pgpass mode 0600 or a service entry) and keep the ids and amounts in a
-- private variables file (\set lines, mode 0600, in ~/private/dryruns/):
--   psql -X -v ON_ERROR_STOP=1 -f ~/private/dryruns/<variables>.psql \
--     -f docs/ops/checks/shareholder-history-dry-run.sql "service=<name>" \
--     > ~/private/dryruns/<output>.txt
-- Variables:
--   company_id    (required) uuid of the company in party.companies.
--   partner_id    (required) uuid of the sócio in party.partners of that company.
--   purchase_date (optional) yyyy-mm-dd: the date of the sócio's grain purchase to settle (SH-1).
--   loan_value    (optional) the loan's value in reais, digits and a comma (e.g. 1234,56) (SH-2).
--   aporte_value  (optional) the aporte's value in reais, same format (SH-6).
--   apply_on      (optional) yyyy-mm-dd: the apply day; default today in Brasília.
--   A value out of its format stops the script before anything is read.
--
-- The output lists names, descriptions and amounts (personal financial data): it is for the user's
-- eyes only. Save it mode 0600 in ~/private/dryruns/, never in the repository.
--
-- Read-only: one BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY (every section reads
-- the same snapshot), closed by ROLLBACK. No CREATE, no temp table, no write. For its transaction
-- only: statement_timeout = '60s', lock_timeout = '2s', TimeZone = 'UTC', DateStyle = 'ISO, YMD'.
-- Every read is filtered by company_id; a linked company (party.company_links) is read only in
-- SH-2 and only when both companies have a common active owner (member and user not removed, the
-- linked company not removed); an inter-company payment is read only when both its companies are
-- this one or such a linked company. Amounts are cents in the database
-- and reais (R$) in the output; quantities are grams, shown in sacas (grams / 60000).
--
-- Rules applied (ADR 0047, Revision 6):
--   entry date: every entry is dated the apply day; the original date goes in the description
--     (D9.2, D-A10).
--   live settlement: deleted_at IS NULL, of a title not removed. Net = amount + interest - discount.
--   ledger settlement: a live settlement of an offset with purpose 'ledger' (only when the column
--     finance.offsets.purpose exists); never a source of a history entry (D11.1, Revision 4/5).
--   source keys (D11.1): a transaction of a settlement is that settlement (settlement:<id>); other
--     transactions transaction:<id> (origin shareholder_ledger is refused); a paid title is one
--     settlement:<id> key per live settlement that is not a ledger settlement; an open title amount
--     is settled by a new ledger offset (key offset:new:<title id>); SH-1's paired debit and the
--     source-less history entries hold no key.
--   SH-1: the purchase payable's open part is one history credit through a new ledger offset; the
--     part already paid is a history credit (keyed by its settlements) paired with a history debit
--     of the same amount ("Pago em dinheiro em ..."), with no bank row (D-A16). Nothing is reversed.
--     A paid part with a settlement that is not a payment (offset, intercompany, credit), or a purchase
--     date taken from the title's creation (no purchase or fixation linked), waits for the user.
--   payroll (D3.1, Security M-2): a title of finance.payroll_titles, origin employee_payment, a
--     payroll category or an employee payee is excluded and never proposed (shareholder_bill_payroll);
--     origins monthly_withholding, intercompany_payable and intercompany_receivable too (D4.1 item 8).
--   SH-3: one on_behalf_payment debit per live settlement of kind payment or intercompany of each
--     live mark; a settlement in a closed month (finance.month_closes, when it exists) waits for
--     Q-28 (sócio). H-1: the category change to "Por conta de sócio" is an UPDATE of existing titles:
--     only listed here, for the user's explicit approval per title; a title with a settlement in a
--     closed month or under a closed account horizon keeps its category.
--   SH-2 and SH-6: the records found are candidates (Q-27 (sócio), Q-25 (sócio)); the user confirms
--     which ones the apply links. Records of another company are listed and never proposed.
--
-- Sections, in order:
--   1  Execução: parameters, company, sócio, apply day, which later-slice tables exist.
--   2  SH-0: fingerprints before: accounts (balance, statement hash), expense and category report
--      totals per month, counts and sums of titles, settlements, transactions and offsets, the
--      sócio's stock balances.
--   3  SH-1: the sócio's purchase payables, the target ones and their settlements.
--   4  SH-2: loan candidates, in this company and in the linked companies.
--   5  SH-3: the marked bills and their settlements; the report totals per month before and after;
--      the category changes (H-1) for explicit approval.
--   6  SH-5: the sócio's grain and residue balances.
--   7  SH-6: aporte candidates.
--   8  Lançamentos propostos: every entry the apply would post, and those waiting for a decision.
--   9  SH-4: double counting of source keys.
--  10  SH-7: the resulting balance.
--  11  Verificações: SH-0..SH-7 with pass, fail and decision counts.
--  12  Itens para a sua decisão.

\set ON_ERROR_STOP on
\set QUIET on
\pset footer off
\pset pager off
\pset null ''

\if :{?company_id}
\else
\echo 'Informe -v company_id=<uuid da companhia>.'
DO $$ BEGIN RAISE EXCEPTION 'Teste interrompido: veja a mensagem acima.'; END $$;
\endif
\if :{?partner_id}
\else
\echo 'Informe -v partner_id=<uuid do sócio>.'
DO $$ BEGIN RAISE EXCEPTION 'Teste interrompido: veja a mensagem acima.'; END $$;
\endif
\if :{?purchase_date}
\else
\set purchase_date ''
\endif
\if :{?loan_value}
\else
\set loan_value ''
\endif
\if :{?aporte_value}
\else
\set aporte_value ''
\endif
\if :{?apply_on}
\else
\set apply_on ''
\endif

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '2s';
SET LOCAL TimeZone = 'UTC';
SET LOCAL DateStyle = 'ISO, YMD';
SET LOCAL idle_in_transaction_session_timeout = '600s';

SELECT :'company_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND :'partner_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
       AND :'purchase_date' ~ '^([0-9]{4}-[0-9]{2}-[0-9]{2})?$'
       AND :'apply_on' ~ '^([0-9]{4}-[0-9]{2}-[0-9]{2})?$'
       AND :'loan_value' ~ '^([0-9]{1,11}(,[0-9]{2})?)?$'
       AND :'aporte_value' ~ '^([0-9]{1,11}(,[0-9]{2})?)?$' AS params_ok \gset

\if :params_ok
\else
\echo 'company_id e partner_id precisam ser uuids; purchase_date e apply_on, aaaa-mm-dd; loan_value e aporte_value, só dígitos e vírgula (ex.: 1234,56). Nada foi lido.'
DO $$ BEGIN RAISE EXCEPTION 'Teste interrompido: veja a mensagem acima.'; END $$;
\endif

SELECT coalesce(nullif(:'apply_on', '')::date, (now() AT TIME ZONE 'America/Sao_Paulo')::date)::text AS apply_day,
       coalesce(nullif(:'purchase_date', '')::date::text, '') AS purchase_day,
       coalesce((replace(nullif(:'loan_value', ''), ',', '.')::numeric * 100)::bigint, -1)::text AS loan_cents,
       coalesce((replace(nullif(:'aporte_value', ''), ',', '.')::numeric * 100)::bigint, -1)::text AS aporte_cents \gset

SELECT EXISTS (SELECT 1 FROM party.companies c WHERE c.id = :'company_id'::uuid) AS companhia_ok,
       EXISTS (SELECT 1 FROM party.partners p
               WHERE p.id = :'partner_id'::uuid AND p.company_id = :'company_id'::uuid) AS parceiro_ok \gset

\if :companhia_ok
\else
\echo 'Companhia não encontrada. Nada mais foi lido.'
DO $$ BEGIN RAISE EXCEPTION 'Teste interrompido: veja a mensagem acima.'; END $$;
\endif
\if :parceiro_ok
\else
\echo 'Parceiro não encontrado nesta companhia. Nada mais foi lido.'
DO $$ BEGIN RAISE EXCEPTION 'Teste interrompido: veja a mensagem acima.'; END $$;
\endif

SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_attribute a
               WHERE a.attrelid = 'finance.offsets'::regclass AND a.attname = 'purpose'
                 AND NOT a.attisdropped) AS has_offset_purpose,
       to_regclass('finance.shareholder_entry_sources') IS NOT NULL AS has_entry_sources,
       to_regclass('finance.shareholder_ledger_entries') IS NOT NULL AS has_ledger_entries,
       to_regclass('finance.shareholder_bill_links') IS NOT NULL AS has_bill_links,
       to_regclass('finance.month_closes') IS NOT NULL AS has_month_closes,
       to_regclass('finance.account_period_closes') IS NOT NULL AS has_account_closes \gset

\if :has_offset_purpose
SELECT coalesce(jsonb_agg(o.id), '[]'::jsonb) AS ledger_offsets
FROM finance.offsets o
WHERE o.company_id = :'company_id'::uuid AND o.purpose = 'ledger' \gset
\else
\set ledger_offsets '[]'
\endif

\if :has_entry_sources
SELECT coalesce(jsonb_agg(jsonb_build_object('key', s.source_key, 'entry_id', s.entry_id)), '[]'::jsonb) AS live_keys
FROM finance.shareholder_entry_sources s
WHERE s.company_id = :'company_id'::uuid AND s.released_by_entry_id IS NULL \gset
\else
\set live_keys '[]'
\endif

\if :has_ledger_entries
SELECT coalesce(sum(CASE e.direction WHEN 'credit' THEN e.amount ELSE -e.amount END), 0)::text AS ledger_balance,
       count(*)::text AS ledger_entries
FROM finance.shareholder_ledger_entries e
WHERE e.company_id = :'company_id'::uuid AND e.partner_id = :'partner_id'::uuid \gset
\else
\set ledger_balance '0'
\set ledger_entries '0'
\endif

\if :has_bill_links
SELECT coalesce(jsonb_agg(l.title_id), '[]'::jsonb) AS linked_titles
FROM finance.shareholder_bill_links l
WHERE l.company_id = :'company_id'::uuid AND l.ended_at IS NULL \gset
\else
\set linked_titles '[]'
\endif

\if :has_month_closes
SELECT coalesce(jsonb_agg(m.month), '[]'::jsonb) AS closed_months
FROM finance.month_closes m
WHERE m.company_id = :'company_id'::uuid AND m.reopened_at IS NULL \gset
\else
\set closed_months '[]'
\endif

\if :has_account_closes
SELECT coalesce(jsonb_agg(jsonb_build_object('account_id', a.account_id, 'month', a.month)), '[]'::jsonb) AS account_closes
FROM finance.account_period_closes a
WHERE a.company_id = :'company_id'::uuid AND a.reopened_at IS NULL \gset
\else
\set account_closes '[]'
\endif

\echo
\echo '=== 1. Execução ==='
SELECT now()::timestamp(0) AS executado_em_utc,
       current_database() AS banco,
       current_user AS usuario_do_banco,
       c.name AS companhia,
       p.name AS socio,
       EXISTS (SELECT 1 FROM finance.settings_shareholders s
               WHERE s.company_id = c.id AND s.partner_id = p.id) AS socio_nas_configuracoes,
       p.deleted_at IS NOT NULL AS parceiro_removido,
       :'apply_day'::date AS dia_da_aplicacao,
       :'apply_day'::date - (now() AT TIME ZONE 'America/Sao_Paulo')::date AS dias_ate_a_aplicacao,
       nullif(:'purchase_day', '')::date AS data_da_compra_sh1,
       CASE WHEN :'loan_cents'::bigint < 0 THEN NULL ELSE (:'loan_cents'::bigint / 100.0)::numeric(16, 2) END AS valor_emprestimo_rs,
       CASE WHEN :'aporte_cents'::bigint < 0 THEN NULL ELSE (:'aporte_cents'::bigint / 100.0)::numeric(16, 2) END AS valor_aporte_rs
FROM party.companies c
JOIN party.partners p ON p.company_id = c.id AND p.id = :'partner_id'::uuid
WHERE c.id = :'company_id'::uuid;

SELECT :'has_offset_purpose'::boolean AS tem_finalidade_de_encontro,
       :'has_entry_sources'::boolean AS tem_chaves_da_conta_corrente,
       :'has_ledger_entries'::boolean AS tem_conta_corrente,
       :'ledger_entries'::bigint AS lancamentos_ja_existentes,
       :'has_bill_links'::boolean AS tem_vinculos_por_conta_do_socio,
       :'has_month_closes'::boolean AS tem_fechamento_de_mes,
       jsonb_array_length(:'closed_months'::jsonb) AS meses_fechados,
       :'has_account_closes'::boolean AS tem_fechamento_de_conta,
       jsonb_array_length(:'ledger_offsets'::jsonb) AS encontros_da_conta_corrente;
\echo 'Tabelas que não existem ainda (etapas seguintes da ADR 0047 e da ADR 0045) são tratadas como vazias: nenhum mês fechado, nenhuma chave já lançada.'

\echo
\echo '=== 2. SH-0: impressões digitais antes ==='
\echo '--- 2a. Contas: saldo e hash do extrato (todas as transações, removidas incluídas) ---'
SELECT a.name AS conta,
       a.kind AS tipo,
       a.deleted_at IS NOT NULL AS removida,
       ((a.opening_balance
         + coalesce(sum(CASE WHEN t.deleted_at IS NULL AND t.direction = 'in' THEN t.amount END), 0)
         - coalesce(sum(CASE WHEN t.deleted_at IS NULL AND t.direction = 'out' THEN t.amount END), 0)) / 100.0)::numeric(16, 2) AS saldo_rs,
       count(t.id) FILTER (WHERE t.deleted_at IS NULL) AS transacoes,
       count(t.id) FILTER (WHERE t.deleted_at IS NOT NULL) AS transacoes_removidas,
       md5(coalesce(string_agg(t.id::text || '|' || t.direction || '|' || t.amount || '|' || t.occurred_on
                               || '|' || coalesce(t.deleted_at::text, ''), ',' ORDER BY t.id), '')) AS hash_extrato,
       a.id AS conta_id
FROM finance.accounts a
LEFT JOIN finance.transactions t ON t.account_id = a.id AND t.company_id = a.company_id
WHERE a.company_id = :'company_id'::uuid
GROUP BY a.id, a.name, a.kind, a.deleted_at, a.opening_balance
ORDER BY a.name, a.id;

\echo '--- 2b. Relatórios por mês (despesas sem pessoal; pessoal; por categoria: despesa e receita realizadas) ---'
WITH months AS (
  SELECT m::date AS month
  FROM generate_series(date '2026-01-01', date_trunc('month', :'apply_day'::date), interval '1 month') m
),
paid AS (
  SELECT date_trunc('month', s.settled_on)::date AS month,
         s.amount + s.interest - s.discount AS net,
         c.kind AS cat_kind,
         c.system_key,
         (x.origin = 'employee_payment' OR c.is_payroll
          OR EXISTS (SELECT 1 FROM finance.payroll_titles pt
                     WHERE pt.title_id = x.id AND pt.company_id = x.company_id)) AS payroll,
         x.kind AS title_kind
  FROM finance.settlements s
  JOIN finance.titles x ON x.id = s.title_id AND x.company_id = s.company_id AND x.deleted_at IS NULL
  JOIN finance.categories c ON c.id = x.category_id AND c.company_id = x.company_id
  WHERE s.company_id = :'company_id'::uuid AND s.deleted_at IS NULL
  UNION ALL
  SELECT date_trunc('month', t.occurred_on)::date, t.amount, c.kind, c.system_key, c.is_payroll,
         CASE t.direction WHEN 'out' THEN 'payable' ELSE 'receivable' END
  FROM finance.transactions t
  JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
  WHERE t.company_id = :'company_id'::uuid AND t.deleted_at IS NULL AND t.origin = 'manual'
)
SELECT to_char(m.month, 'YYYY-MM') AS mes,
       CASE WHEN m.month IN (SELECT (jsonb_array_elements_text(:'closed_months'::jsonb))::date)
            THEN 'fechado' ELSE 'aberto' END AS situacao,
       (coalesce(sum(p.net) FILTER (WHERE p.cat_kind = 'expense' AND p.title_kind = 'payable' AND NOT p.payroll
                                    AND coalesce(p.system_key, '') NOT IN ('grain_purchase', 'withheld_tax',
                                        'intercompany_receivable', 'intercompany_payable')), 0) / 100.0)::numeric(16, 2) AS despesas_sem_pessoal_rs,
       (coalesce(sum(p.net) FILTER (WHERE p.cat_kind = 'expense' AND p.title_kind = 'payable' AND p.payroll
                                    AND coalesce(p.system_key, '') NOT IN ('intercompany_receivable', 'intercompany_payable')), 0) / 100.0)::numeric(16, 2) AS pessoal_rs,
       (coalesce(sum(p.net) FILTER (WHERE p.cat_kind = 'expense'
                                    AND coalesce(p.system_key, '') NOT IN ('intercompany_receivable', 'intercompany_payable')), 0) / 100.0)::numeric(16, 2) AS categorias_despesa_realizado_rs,
       (coalesce(sum(p.net) FILTER (WHERE p.cat_kind = 'income'
                                    AND coalesce(p.system_key, '') NOT IN ('intercompany_receivable', 'intercompany_payable')), 0) / 100.0)::numeric(16, 2) AS categorias_receita_realizado_rs
FROM months m
LEFT JOIN paid p ON p.month = m.month
GROUP BY m.month
ORDER BY m.month;

\echo '--- 2c. Contagens e somas da companhia ---'
SELECT 'títulos' AS tabela,
       count(*) FILTER (WHERE x.deleted_at IS NULL) AS vivos,
       count(*) FILTER (WHERE x.deleted_at IS NOT NULL) AS removidos,
       ((SELECT coalesce(sum(i.amount), 0) FROM finance.installments i
         JOIN finance.titles y ON y.id = i.title_id AND y.company_id = :'company_id'::uuid
         WHERE y.deleted_at IS NULL AND (i.company_id IS NULL OR i.company_id = y.company_id)) / 100.0)::numeric(18, 2) AS soma_rs,
       md5(coalesce(string_agg(x.id::text || '|' || x.category_id || '|' || x.version || '|' || coalesce(x.deleted_at::text, ''),
                               ',' ORDER BY x.id), '')) AS hash
FROM finance.titles x WHERE x.company_id = :'company_id'::uuid
UNION ALL
SELECT 'baixas', count(*) FILTER (WHERE s.deleted_at IS NULL), count(*) FILTER (WHERE s.deleted_at IS NOT NULL),
       (coalesce(sum(s.amount + s.interest - s.discount) FILTER (WHERE s.deleted_at IS NULL), 0) / 100.0)::numeric(18, 2),
       md5(coalesce(string_agg(s.id::text || '|' || s.amount || '|' || s.settled_on || '|' || coalesce(s.deleted_at::text, ''),
                               ',' ORDER BY s.id), ''))
FROM finance.settlements s WHERE s.company_id = :'company_id'::uuid
UNION ALL
SELECT 'transações', count(*) FILTER (WHERE t.deleted_at IS NULL), count(*) FILTER (WHERE t.deleted_at IS NOT NULL),
       (coalesce(sum(CASE t.direction WHEN 'in' THEN t.amount ELSE -t.amount END) FILTER (WHERE t.deleted_at IS NULL), 0) / 100.0)::numeric(18, 2),
       md5(coalesce(string_agg(t.id::text || '|' || t.amount || '|' || t.occurred_on || '|' || coalesce(t.deleted_at::text, ''),
                               ',' ORDER BY t.id), ''))
FROM finance.transactions t WHERE t.company_id = :'company_id'::uuid
UNION ALL
SELECT 'encontros', count(*) FILTER (WHERE o.deleted_at IS NULL), count(*) FILTER (WHERE o.deleted_at IS NOT NULL),
       (coalesce(sum(o.amount) FILTER (WHERE o.deleted_at IS NULL), 0) / 100.0)::numeric(18, 2),
       md5(coalesce(string_agg(o.id::text || '|' || o.amount || '|' || o.settled_on || '|' || coalesce(o.deleted_at::text, ''),
                               ',' ORDER BY o.id), ''))
FROM finance.offsets o WHERE o.company_id = :'company_id'::uuid
UNION ALL
SELECT 'marcações do sócio', count(*) FILTER (WHERE m.unmarked_at IS NULL), count(*) FILTER (WHERE m.unmarked_at IS NOT NULL),
       NULL, md5(coalesce(string_agg(m.id::text || '|' || m.title_id || '|' || coalesce(m.unmarked_at::text, ''), ',' ORDER BY m.id), ''))
FROM finance.shareholder_bill_marks m
WHERE m.company_id = :'company_id'::uuid AND m.partner_id = :'partner_id'::uuid
UNION ALL
SELECT 'estoque do sócio', count(*), 0, NULL,
       md5(coalesce(string_agg(b.product_id::text || '|' || coalesce(b.harvest_id::text, '') || '|' || b.quantity,
                               ',' ORDER BY b.product_id, b.harvest_id NULLS FIRST), ''))
FROM inventory.stock_balances b
WHERE b.company_id = :'company_id'::uuid AND b.owner_id = :'partner_id'::uuid;
\echo 'Os saldos de grão do sócio estão na seção 6 (SH-5). Depois da aplicação, esta seção roda de novo: só podem mudar as linhas listadas.'

\echo
\echo '=== 3. SH-1: a compra do sócio (contas a pagar de compra e fixação) ==='
WITH t AS (
  SELECT x.id, x.origin, x.description, x.category_id,
         coalesce(pu.purchased_on, fx.fixed_on, (x.created_at AT TIME ZONE 'America/Sao_Paulo')::date) AS bought_on,
         pu.purchased_on IS NULL AND fx.fixed_on IS NULL AS date_from_fallback,
         (SELECT coalesce(sum(i.amount), 0) FROM finance.installments i
          WHERE i.title_id = x.id AND (i.company_id IS NULL OR i.company_id = x.company_id)) AS total,
         (SELECT coalesce(sum(i.amount - i.settled), 0) FROM finance.installments i
          WHERE i.title_id = x.id AND (i.company_id IS NULL OR i.company_id = x.company_id)) AS open
  FROM finance.titles x
  LEFT JOIN finance.purchases pu ON x.origin = 'purchase' AND pu.id = x.origin_id AND pu.company_id = x.company_id
  LEFT JOIN finance.fixations fx ON x.origin = 'fixation' AND fx.id = x.origin_id AND fx.company_id = x.company_id
  WHERE x.company_id = :'company_id'::uuid
    AND x.partner_id = :'partner_id'::uuid
    AND x.kind = 'payable'
    AND x.origin IN ('purchase', 'fixation')
    AND x.deleted_at IS NULL
),
s AS (
  SELECT st.title_id, st.id, st.kind, st.settled_on, st.amount + st.interest - st.discount AS net,
         st.account_id, st.offset_id,
         st.offset_id IS NOT NULL AND st.offset_id IN (SELECT (jsonb_array_elements_text(:'ledger_offsets'::jsonb))::uuid) AS is_ledger
  FROM finance.settlements st
  WHERE st.company_id = :'company_id'::uuid AND st.deleted_at IS NULL
    AND st.title_id IN (SELECT id FROM t)
),
target_rows AS (
  SELECT t.*,
         :'purchase_day' <> '' AND t.bought_on = nullif(:'purchase_day', '')::date AS target,
         coalesce((SELECT sum(net) FROM s WHERE s.title_id = t.id AND NOT s.is_ledger), 0) AS paid_net,
         coalesce((SELECT jsonb_agg(jsonb_build_object('id', s.id, 'net', s.net, 'settled_on', s.settled_on, 'kind', s.kind,
                                                        'account_id', s.account_id) ORDER BY s.settled_on, s.id)
                   FROM s WHERE s.title_id = t.id AND NOT s.is_ledger), '[]'::jsonb) AS paid,
         coalesce((SELECT sum(net) FROM s WHERE s.title_id = t.id AND s.is_ledger), 0) AS ledger_net,
         coalesce((SELECT bool_or(s.kind <> 'payment') FROM s WHERE s.title_id = t.id AND NOT s.is_ledger), false) AS non_cash
  FROM t
)
SELECT coalesce(jsonb_agg(to_jsonb(target_rows) ORDER BY target_rows.bought_on, target_rows.id), '[]'::jsonb) AS sh1
FROM target_rows \gset

SELECT r.target AS e_a_compra_alvo,
       r.bought_on AS data_da_compra,
       r.origin AS origem,
       r.description AS descricao,
       (r.total / 100.0)::numeric(16, 2) AS valor_rs,
       (r.open / 100.0)::numeric(16, 2) AS em_aberto_rs,
       (r.paid_net / 100.0)::numeric(16, 2) AS ja_pago_rs,
       (r.ledger_net / 100.0)::numeric(16, 2) AS ja_na_conta_corrente_rs,
       CASE WHEN r.open = 0 AND r.paid_net = 0 THEN 'quitada pela conta corrente'
            WHEN r.paid_net = 0 THEN 'em aberto'
            WHEN r.open = 0 THEN 'paga'
            ELSE 'paga em parte' END AS situacao,
       r.date_from_fallback AS data_tirada_da_criacao_da_conta,
       r.non_cash AS tem_baixa_sem_dinheiro,
       r.id AS titulo_id
FROM jsonb_to_recordset(:'sh1'::jsonb) AS r(id uuid, origin text, description text, bought_on date, total bigint,
                                             open bigint, paid_net bigint, ledger_net bigint, target boolean,
                                             date_from_fallback boolean, non_cash boolean)
ORDER BY r.target DESC, r.bought_on, r.id;

\echo '--- 3b. Baixas vivas das compras-alvo (o que já foi pago, e por qual conta) ---'
SELECT r.id AS titulo_id,
       p.settled_on AS pago_em,
       p.kind AS tipo_da_baixa,
       a.name AS conta,
       (p.net / 100.0)::numeric(16, 2) AS valor_liquido_rs,
       (SELECT tr.id FROM finance.transactions tr
        WHERE tr.company_id = :'company_id'::uuid AND tr.origin = 'settlement' AND tr.origin_id = p.id
          AND tr.deleted_at IS NULL LIMIT 1) AS transacao_id,
       CASE WHEN date_trunc('month', p.settled_on)::date IN (SELECT (jsonb_array_elements_text(:'closed_months'::jsonb))::date)
            THEN 'fechado' ELSE 'aberto' END AS mes,
       p.id AS baixa_id
FROM jsonb_to_recordset(:'sh1'::jsonb) AS r(id uuid, target boolean, paid jsonb)
CROSS JOIN LATERAL jsonb_to_recordset(r.paid) AS p(id uuid, net bigint, settled_on date, kind text, account_id uuid)
LEFT JOIN finance.accounts a ON a.id = p.account_id AND a.company_id = :'company_id'::uuid
WHERE r.target
ORDER BY p.settled_on, p.id;
\echo 'A parte já paga NÃO é estornada: a baixa e a transação ficam como estão; a conta corrente recebe um crédito (a compra) e um débito (o dinheiro já pago), sem movimento no banco (D-A16).'

SELECT count(*) FILTER (WHERE r.target)::text AS sh1_targets
FROM jsonb_to_recordset(:'sh1'::jsonb) AS r(target boolean) \gset

SELECT coalesce(jsonb_agg(e ORDER BY e->>'ord'), '[]'::jsonb) AS e1
FROM (
  SELECT jsonb_build_object(
           'ord', '1-' || r.bought_on || '-' || r.id || '-a',
           'check', 'SH-1', 'kind', 'history', 'direction', 'credit', 'amount', r.open,
           'source', 'title:' || r.id, 'keys', jsonb_build_array('offset:new:' || r.id), 'pair', NULL,
           'description', 'Compra de ' || to_char(r.bought_on, 'DD/MM/YYYY') || ': parte em aberto baixada contra a conta corrente',
           'status', CASE WHEN :'sh1_targets'::int <> 1 THEN 'decidir: mais de uma compra na data'
                          WHEN r.date_from_fallback THEN 'decidir: data da compra tirada da criação da conta'
                          ELSE 'lançar' END) AS e
  FROM jsonb_to_recordset(:'sh1'::jsonb) AS r(id uuid, bought_on date, open bigint, target boolean,
                                               date_from_fallback boolean)
  WHERE r.target AND r.open > 0
  UNION ALL
  SELECT jsonb_build_object(
           'ord', '1-' || r.bought_on || '-' || r.id || '-b',
           'check', 'SH-1', 'kind', 'history', 'direction', 'credit', 'amount', r.paid_net,
           'source', 'title:' || r.id,
           'keys', (SELECT jsonb_agg('settlement:' || (p->>'id')) FROM jsonb_array_elements(r.paid) p),
           'pair', 'SH-1 ' || r.id,
           'description', 'Compra de ' || to_char(r.bought_on, 'DD/MM/YYYY') || ': parte já paga',
           'status', CASE WHEN :'sh1_targets'::int <> 1 THEN 'decidir: mais de uma compra na data'
                          WHEN r.date_from_fallback THEN 'decidir: data da compra tirada da criação da conta'
                          WHEN r.non_cash THEN 'decidir: baixa sem dinheiro (encontro/crédito)'
                          ELSE 'lançar' END)
  FROM jsonb_to_recordset(:'sh1'::jsonb) AS r(id uuid, bought_on date, paid_net bigint, paid jsonb, target boolean,
                                               date_from_fallback boolean, non_cash boolean)
  WHERE r.target AND r.paid_net > 0
  UNION ALL
  SELECT jsonb_build_object(
           'ord', '1-' || r.bought_on || '-' || r.id || '-c',
           'check', 'SH-1', 'kind', 'history', 'direction', 'debit', 'amount', r.paid_net,
           'source', 'none (par)', 'keys', '[]'::jsonb, 'pair', 'SH-1 ' || r.id,
           'description', left(CASE WHEN r.non_cash
                                    THEN 'Pago por baixa do tipo '
                                         || (SELECT string_agg(DISTINCT p->>'kind', ', ') FROM jsonb_array_elements(r.paid) p)
                                         || ' em '
                                    ELSE 'Pago em dinheiro em ' END
                               || (SELECT string_agg(DISTINCT to_char((p->>'settled_on')::date, 'DD/MM/YYYY'), ', ')
                                   FROM jsonb_array_elements(r.paid) p), 200),
           'status', CASE WHEN :'sh1_targets'::int <> 1 THEN 'decidir: mais de uma compra na data'
                          WHEN r.date_from_fallback THEN 'decidir: data da compra tirada da criação da conta'
                          WHEN r.non_cash THEN 'decidir: baixa sem dinheiro (encontro/crédito)'
                          ELSE 'lançar' END)
  FROM jsonb_to_recordset(:'sh1'::jsonb) AS r(id uuid, bought_on date, paid_net bigint, paid jsonb, target boolean,
                                               date_from_fallback boolean, non_cash boolean)
  WHERE r.target AND r.paid_net > 0
) x(e) \gset

\echo
\echo '=== 4. SH-2: o empréstimo (registros candidatos, por companhia) ==='
SELECT count(*)::text AS linked_without_owner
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
SELECT :'linked_without_owner'::int > 0 AS tem_ligada_sem_dono \gset
\if :tem_ligada_sem_dono
\echo 'companhia ligada sem dono em comum: não lida. Vínculos não lidos:' :linked_without_owner
\endif

WITH linked AS (
  SELECT DISTINCT x.id
  FROM (SELECT CASE WHEN l.farm_company_id = :'company_id'::uuid
                    THEN l.grain_merchant_company_id ELSE l.farm_company_id END AS id
        FROM party.company_links l
        WHERE l.grain_merchant_company_id = :'company_id'::uuid
           OR l.farm_company_id = :'company_id'::uuid) x
  WHERE EXISTS (SELECT 1
                FROM party.members a
                JOIN party.users u ON u.id = a.user_id AND u.deleted_at IS NULL
                JOIN party.members b
                  ON b.user_id = a.user_id AND b.company_id = x.id AND b.role = 'owner' AND b.deleted_at IS NULL
                JOIN party.companies o ON o.id = x.id AND o.deleted_at IS NULL
                WHERE a.company_id = :'company_id'::uuid AND a.role = 'owner' AND a.deleted_at IS NULL)
),
companies AS (
  SELECT :'company_id'::uuid AS id, true AS this_company
  UNION ALL
  SELECT id, false FROM linked WHERE id <> :'company_id'::uuid
),
partner_doc AS (
  SELECT regexp_replace(coalesce(p.document, ''), '\D', '', 'g') AS doc
  FROM party.partners p WHERE p.id = :'partner_id'::uuid AND p.company_id = :'company_id'::uuid
),
partners AS (
  SELECT :'partner_id'::uuid AS id, :'company_id'::uuid AS company_id
  UNION
  SELECT p.id, p.company_id
  FROM party.partners p, partner_doc d
  WHERE p.company_id IN (SELECT id FROM linked) AND d.doc <> ''
    AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = d.doc
),
title_rows AS (
  SELECT x.company_id, 'título' AS record, x.id, x.kind, x.origin, x.description, x.partner_id,
         (x.created_at AT TIME ZONE 'America/Sao_Paulo')::date AS dated_on,
         (SELECT coalesce(sum(i.amount), 0) FROM finance.installments i
          WHERE i.title_id = x.id AND (i.company_id IS NULL OR i.company_id = x.company_id)) AS total,
         (SELECT coalesce(sum(i.amount - i.settled), 0) FROM finance.installments i
          WHERE i.title_id = x.id AND (i.company_id IS NULL OR i.company_id = x.company_id)) AS open,
         (x.origin IN ('employee_payment', 'monthly_withholding', 'intercompany_payable', 'intercompany_receivable')
          OR c.is_payroll
          OR EXISTS (SELECT 1 FROM finance.payroll_titles pt WHERE pt.title_id = x.id AND pt.company_id = x.company_id)
          OR EXISTS (SELECT 1 FROM party.partners e WHERE e.id = x.partner_id AND e.company_id = x.company_id
                     AND 'employee' = ANY (e.types))) AS excluded,
         (x.company_id, x.partner_id) IN (SELECT company_id, id FROM partners) AS of_the_partner,
         x.description ~* '(empr[eé]stim|m[uú]tuo)' AS text_match
  FROM finance.titles x
  JOIN finance.categories c ON c.id = x.category_id AND c.company_id = x.company_id
  WHERE x.company_id IN (SELECT id FROM companies) AND x.deleted_at IS NULL
),
titles AS (
  SELECT r.*, r.total = :'loan_cents'::bigint AS value_match
  FROM title_rows r
  WHERE r.text_match OR r.total = :'loan_cents'::bigint
     OR (r.of_the_partner AND r.kind = 'receivable' AND r.origin = 'manual')
),
title_paid AS (
  SELECT st.title_id,
         sum(st.amount + st.interest - st.discount) AS paid_net,
         jsonb_agg('settlement:' || st.id ORDER BY st.settled_on, st.id) AS keys,
         string_agg(DISTINCT to_char(st.settled_on, 'DD/MM/YYYY'), ', ') AS dates
  FROM finance.settlements st
  WHERE st.company_id = :'company_id'::uuid AND st.deleted_at IS NULL
    AND st.title_id IN (SELECT id FROM titles WHERE company_id = :'company_id'::uuid)
    AND NOT (st.offset_id IS NOT NULL AND st.offset_id IN (SELECT (jsonb_array_elements_text(:'ledger_offsets'::jsonb))::uuid))
  GROUP BY st.title_id
),
transactions AS (
  SELECT t.company_id, 'transação' AS record, t.id, t.direction AS kind, t.origin, t.description, NULL::uuid AS partner_id,
         t.occurred_on AS dated_on, t.amount AS total, 0::bigint AS open, false AS excluded,
         false AS of_the_partner, t.description ~* '(empr[eé]stim|m[uú]tuo)' AS text_match,
         t.amount = :'loan_cents'::bigint AS value_match,
         CASE WHEN t.origin = 'settlement' THEN 'settlement:' || t.origin_id
              WHEN t.origin = 'shareholder_ledger' THEN NULL
              ELSE 'transaction:' || t.id END AS key
  FROM finance.transactions t
  WHERE t.company_id IN (SELECT id FROM companies) AND t.deleted_at IS NULL
    AND (t.description ~* '(empr[eé]stim|m[uú]tuo)' OR t.amount = :'loan_cents'::bigint)
    AND NOT (t.origin = 'settlement'
             AND EXISTS (SELECT 1 FROM finance.settlements st
                         WHERE st.id = t.origin_id AND st.company_id = t.company_id
                           AND st.title_id IN (SELECT id FROM titles)))
),
intercompany AS (
  SELECT CASE WHEN :'company_id'::uuid IN (ip.expense_company_id, ip.account_company_id) THEN :'company_id'::uuid
              ELSE coalesce(ip.expense_company_id, ip.account_company_id) END AS company_id,
         'pagamento entre companhias' AS record,
         ip.id, CASE WHEN ip.expense_company_id = :'company_id'::uuid THEN 'despesa aqui'
                     WHEN ip.account_company_id = :'company_id'::uuid THEN 'conta daqui'
                     ELSE 'outra companhia' END AS kind,
         ip.expense_company_name || ' / ' || ip.account_company_name AS origin, ip.description,
         NULL::uuid AS partner_id, ip.settled_on AS dated_on, ip.net_amount AS total, 0::bigint AS open, false AS excluded,
         false AS of_the_partner, ip.description ~* '(empr[eé]stim|m[uú]tuo)' AS text_match,
         ip.net_amount = :'loan_cents'::bigint AS value_match,
         CASE WHEN ip.expense_company_id = :'company_id'::uuid THEN 'settlement:' || ip.settlement_id
              WHEN ip.account_company_id = :'company_id'::uuid THEN 'transaction:' || ip.transaction_id END AS key
  FROM finance.intercompany_payments ip
  WHERE ip.deleted_at IS NULL
    AND (ip.expense_company_id IS NOT NULL OR ip.account_company_id IS NOT NULL)
    AND (ip.expense_company_id IS NULL OR ip.expense_company_id IN (SELECT id FROM companies))
    AND (ip.account_company_id IS NULL OR ip.account_company_id IN (SELECT id FROM companies))
    AND (ip.description ~* '(empr[eé]stim|m[uú]tuo)' OR ip.net_amount = :'loan_cents'::bigint)
),
candidates AS (
  SELECT t.company_id, t.record, t.id, t.kind, t.origin, t.description, t.dated_on, t.total, t.open,
         coalesce(tp.paid_net, 0) AS paid_net, t.excluded, t.of_the_partner, t.text_match, t.value_match,
         CASE WHEN t.company_id <> :'company_id'::uuid THEN NULL
              WHEN t.excluded THEN NULL
              WHEN t.kind = 'receivable' AND t.open > 0 THEN 'debit-offset'
              WHEN t.kind = 'payable' AND coalesce(tp.paid_net, 0) > 0 THEN 'debit-paid'
          END AS proposal,
         tp.keys AS paid_keys, tp.dates AS paid_dates, NULL::text AS key
  FROM titles t LEFT JOIN title_paid tp ON tp.title_id = t.id AND t.company_id = :'company_id'::uuid
  UNION ALL
  SELECT r.company_id, r.record, r.id, r.kind, r.origin, r.description, r.dated_on, r.total, r.open, 0, r.excluded,
         r.of_the_partner, r.text_match, r.value_match,
         CASE WHEN r.company_id <> :'company_id'::uuid OR r.key IS NULL THEN NULL
              WHEN r.kind = 'out' THEN 'debit-transaction' END,
         NULL, NULL, r.key
  FROM transactions r
  UNION ALL
  SELECT r.company_id, r.record, r.id, r.kind, r.origin, r.description, r.dated_on, r.total, r.open, 0, r.excluded,
         r.of_the_partner, r.text_match, r.value_match,
         CASE WHEN r.key IS NOT NULL AND r.kind = 'despesa aqui' THEN 'debit-transaction'
              WHEN r.key IS NOT NULL AND r.kind = 'conta daqui' THEN 'debit-transaction' END,
         NULL, NULL, r.key
  FROM intercompany r
)
SELECT coalesce(jsonb_agg(to_jsonb(c) ORDER BY c.company_id <> :'company_id'::uuid, c.value_match DESC, c.text_match DESC,
                          c.dated_on, c.id), '[]'::jsonb) AS sh2
FROM candidates c
WHERE :'loan_cents'::bigint >= 0 \gset

SELECT co.name AS companhia,
       r.company_id = :'company_id'::uuid AS e_esta_companhia,
       r.record AS registro,
       r.kind AS tipo,
       r.origin AS origem,
       r.dated_on AS data,
       (r.total / 100.0)::numeric(16, 2) AS valor_rs,
       (r.open / 100.0)::numeric(16, 2) AS em_aberto_rs,
       (r.paid_net / 100.0)::numeric(16, 2) AS pago_rs,
       r.value_match AS valor_igual,
       r.text_match AS cita_emprestimo,
       r.of_the_partner AS do_socio,
       CASE WHEN r.company_id <> :'company_id'::uuid THEN 'outra companhia: só listado (Q-27 (sócio))'
            WHEN r.excluded THEN 'excluído: folha, retenção ou entre companhias'
            WHEN r.proposal = 'debit-offset' THEN 'débito do valor em aberto (baixa contra a conta corrente)'
            WHEN r.proposal = 'debit-paid' THEN 'débito do valor pago'
            WHEN r.proposal = 'debit-transaction' THEN 'débito do valor da transação'
            WHEN r.record = 'transação' AND r.kind = 'in' THEN 'entrada: não é débito, só listada'
            ELSE 'nada a lançar (quitado ou sem valor)' END AS o_que_a_aplicacao_faria,
       r.description AS descricao,
       r.id
FROM jsonb_to_recordset(:'sh2'::jsonb) AS r(company_id uuid, record text, id uuid, kind text, origin text, description text,
                                             dated_on date, total bigint, open bigint, paid_net bigint, excluded boolean,
                                             of_the_partner boolean, text_match boolean, value_match boolean, proposal text)
JOIN party.companies co ON co.id = r.company_id
LIMIT 60;
SELECT 'mostrando ' || least(n, 60) || ' de ' || n AS linhas_da_secao_4
FROM (SELECT jsonb_array_length(:'sh2'::jsonb) AS n) x;
\echo 'Candidatos: descrição que cita empréstimo ou mútuo, valor igual a loan_value, ou conta a receber manual do sócio (aqui ou, pelo CPF/CNPJ, na companhia ligada). Confirme cada um: a aplicação liga só os que você escolher.'

SELECT (sum(r.total) FILTER (WHERE r.company_id = :'company_id'::uuid) / 100.0)::numeric(16, 2) AS candidatos_aqui_rs,
       count(*) FILTER (WHERE r.company_id = :'company_id'::uuid) AS candidatos_aqui,
       (sum(r.total) FILTER (WHERE r.company_id <> :'company_id'::uuid) / 100.0)::numeric(16, 2) AS candidatos_em_outra_companhia_rs,
       count(*) FILTER (WHERE r.company_id <> :'company_id'::uuid) AS candidatos_em_outra_companhia,
       CASE WHEN :'loan_cents'::bigint < 0 THEN NULL ELSE (:'loan_cents'::bigint / 100.0)::numeric(16, 2) END AS valor_informado_rs
FROM jsonb_to_recordset(:'sh2'::jsonb) AS r(company_id uuid, total bigint);

SELECT coalesce(jsonb_agg(jsonb_build_object(
         'ord', '2-' || r.dated_on || '-' || r.id,
         'check', 'SH-2', 'kind', 'history', 'direction', 'debit',
         'amount', CASE r.proposal WHEN 'debit-offset' THEN r.open WHEN 'debit-paid' THEN r.paid_net ELSE r.total END,
         'source', CASE WHEN r.record = 'título' THEN 'title:' || r.id ELSE coalesce(split_part(r.key, ':', 1), '') || ':' || coalesce(split_part(r.key, ':', 2), '') END,
         'keys', CASE r.proposal WHEN 'debit-offset' THEN jsonb_build_array('offset:new:' || r.id)
                                 WHEN 'debit-paid' THEN r.paid_keys
                                 ELSE jsonb_build_array(r.key) END,
         'pair', NULL,
         'description', left('Empréstimo (histórico) de ' || to_char(r.dated_on, 'DD/MM/YYYY') || ': ' || r.description, 200),
         'status', 'decidir: Q-27 (sócio), confirmar este registro')), '[]'::jsonb) AS e2
FROM jsonb_to_recordset(:'sh2'::jsonb) AS r(company_id uuid, record text, id uuid, description text, dated_on date,
                                             total bigint, open bigint, paid_net bigint, proposal text, paid_keys jsonb, key text)
WHERE r.company_id = :'company_id'::uuid AND r.proposal IS NOT NULL \gset

\echo
\echo '=== 5. SH-3: contas marcadas "Pago em nome do sócio" ==='
WITH marks AS (
  SELECT m.id AS mark_id, m.title_id, m.marked_at
  FROM finance.shareholder_bill_marks m
  WHERE m.company_id = :'company_id'::uuid AND m.partner_id = :'partner_id'::uuid AND m.unmarked_at IS NULL
),
bills AS (
  SELECT k.mark_id, x.id AS title_id, x.description, x.origin, c.name AS category, c.kind AS cat_kind, c.system_key,
         c.is_payroll, x.deleted_at IS NOT NULL AS removed,
         (x.origin IN ('employee_payment', 'monthly_withholding', 'intercompany_payable', 'intercompany_receivable')
          OR c.is_payroll
          OR EXISTS (SELECT 1 FROM finance.payroll_titles pt WHERE pt.title_id = x.id AND pt.company_id = x.company_id)
          OR EXISTS (SELECT 1 FROM party.partners e WHERE e.id = x.partner_id AND e.company_id = x.company_id
                     AND 'employee' = ANY (e.types))) AS excluded,
         pa.name AS payee,
         x.id IN (SELECT (jsonb_array_elements_text(:'linked_titles'::jsonb))::uuid) AS already_linked,
         (x.origin = 'employee_payment' OR c.is_payroll
          OR EXISTS (SELECT 1 FROM finance.payroll_titles pt WHERE pt.title_id = x.id AND pt.company_id = x.company_id)) AS payroll_report
  FROM marks k
  JOIN finance.titles x ON x.id = k.title_id AND x.company_id = :'company_id'::uuid
  JOIN finance.categories c ON c.id = x.category_id AND c.company_id = x.company_id
  LEFT JOIN party.partners pa ON pa.id = x.partner_id AND pa.company_id = x.company_id
),
settlements AS (
  SELECT b.*, st.id AS settlement_id, st.kind, st.settled_on, st.amount + st.interest - st.discount AS net,
         st.account_id,
         st.offset_id IS NOT NULL AND st.offset_id IN (SELECT (jsonb_array_elements_text(:'ledger_offsets'::jsonb))::uuid) AS is_ledger,
         date_trunc('month', st.settled_on)::date IN (SELECT (jsonb_array_elements_text(:'closed_months'::jsonb))::date) AS month_closed,
         EXISTS (SELECT 1 FROM jsonb_to_recordset(:'account_closes'::jsonb) AS a(account_id uuid, month date)
                 WHERE a.account_id = st.account_id AND a.month >= date_trunc('month', st.settled_on)::date) AS account_closed
  FROM bills b
  LEFT JOIN finance.settlements st
    ON st.title_id = b.title_id AND st.company_id = :'company_id'::uuid AND st.deleted_at IS NULL
),
per_title AS (
  SELECT title_id,
         bool_or(month_closed OR account_closed) AS any_closed
  FROM settlements GROUP BY title_id
)
SELECT coalesce(jsonb_agg(jsonb_build_object(
         'mark_id', s.mark_id, 'title_id', s.title_id, 'description', s.description, 'origin', s.origin,
         'category', s.category, 'cat_kind', s.cat_kind, 'system_key', s.system_key, 'payroll_report', s.payroll_report,
         'removed', s.removed, 'excluded', s.excluded, 'payee', s.payee, 'already_linked', s.already_linked,
         'settlement_id', s.settlement_id, 'kind', s.kind, 'settled_on', s.settled_on, 'net', s.net,
         'is_ledger', s.is_ledger, 'month_closed', s.month_closed, 'account_closed', s.account_closed,
         'title_any_closed', pt.any_closed,
         'posts', s.settlement_id IS NOT NULL AND NOT s.excluded AND NOT s.removed AND NOT s.is_ledger
                  AND s.kind IN ('payment', 'intercompany'))
         ORDER BY s.settled_on NULLS LAST, s.title_id, s.settlement_id), '[]'::jsonb) AS sh3
FROM settlements s JOIN per_title pt ON pt.title_id = s.title_id \gset

SELECT r.settled_on AS pago_em,
       to_char(r.settled_on, 'YYYY-MM') AS mes,
       CASE WHEN r.month_closed THEN 'fechado' WHEN r.account_closed THEN 'conta fechada' ELSE 'aberto' END AS situacao_do_mes,
       r.description AS conta,
       r.payee AS favorecido,
       r.category AS categoria,
       r.kind AS tipo_da_baixa,
       (r.net / 100.0)::numeric(16, 2) AS valor_liquido_rs,
       CASE WHEN r.removed THEN 'não lança: conta removida'
            WHEN r.excluded THEN 'EXCLUÍDA: pagamento de pessoal ou origem que não entra (shareholder_bill_payroll)'
            WHEN r.already_linked THEN 'não lança: já está na conta corrente (vínculo vivo)'
            WHEN r.settlement_id IS NULL THEN 'não lança: sem baixa viva'
            WHEN r.is_ledger THEN 'não lança: baixa da conta corrente'
            WHEN NOT r.posts THEN 'não lança: encontro de barter não conta'
            WHEN r.month_closed OR r.account_closed THEN 'débito no dia da aplicação; mês fechado: decidir Q-28 (sócio)'
            ELSE 'débito "Pagamento por conta do sócio" no dia da aplicação' END AS o_que_a_aplicacao_faria,
       r.title_id AS titulo_id,
       r.settlement_id AS baixa_id
FROM jsonb_to_recordset(:'sh3'::jsonb) AS r(title_id uuid, description text, payee text, category text, kind text,
                                             settled_on date, net bigint, removed boolean, excluded boolean,
                                             already_linked boolean, settlement_id uuid, is_ledger boolean, posts boolean,
                                             month_closed boolean, account_closed boolean)
ORDER BY r.settled_on NULLS LAST, r.title_id, r.settlement_id;
\echo 'Na aplicação, cada conta marcada que entra tem a marcação encerrada ("Lançado na conta corrente") e ganha o vínculo "por conta do sócio" (origem: histórico).'

SELECT coalesce(jsonb_agg(jsonb_build_object(
         'ord', '3-' || r.settled_on || '-' || r.settlement_id,
         'check', 'SH-3', 'kind', 'on_behalf_payment', 'direction', 'debit', 'amount', r.net,
         'source', 'settlement:' || r.settlement_id,
         'keys', jsonb_build_array('settlement:' || r.settlement_id), 'pair', NULL,
         'description', left('Pago em ' || to_char(r.settled_on, 'DD/MM/YYYY') || ' (histórico): ' || r.description, 200),
         'status', CASE WHEN r.month_closed OR r.account_closed THEN 'decidir: Q-28 (sócio), mês fechado' ELSE 'lançar' END)),
         '[]'::jsonb) AS e3
FROM jsonb_to_recordset(:'sh3'::jsonb) AS r(title_id uuid, description text, settlement_id uuid, settled_on date, net bigint,
                                             posts boolean, already_linked boolean, month_closed boolean, account_closed boolean)
WHERE r.posts AND NOT r.already_linked \gset

\echo '--- 5b. Relatórios por mês antes e depois da troca de categoria (H-1), só meses abertos com contas que mudariam ---'
WITH moved AS (
  SELECT r.*
  FROM jsonb_to_recordset(:'sh3'::jsonb) AS r(title_id uuid, settlement_id uuid, settled_on date, net bigint, cat_kind text,
                                               system_key text, payroll_report boolean, excluded boolean, removed boolean,
                                               already_linked boolean, title_any_closed boolean)
  WHERE r.settlement_id IS NOT NULL AND NOT r.excluded AND NOT r.removed AND NOT r.already_linked AND NOT r.title_any_closed
),
months AS (SELECT DISTINCT date_trunc('month', settled_on)::date AS month FROM moved),
paid AS (
  SELECT date_trunc('month', s.settled_on)::date AS month, s.amount + s.interest - s.discount AS net,
         c.kind AS cat_kind, c.system_key,
         (x.origin = 'employee_payment' OR c.is_payroll
          OR EXISTS (SELECT 1 FROM finance.payroll_titles pt WHERE pt.title_id = x.id AND pt.company_id = x.company_id)) AS payroll,
         x.kind AS title_kind
  FROM finance.settlements s
  JOIN finance.titles x ON x.id = s.title_id AND x.company_id = s.company_id AND x.deleted_at IS NULL
  JOIN finance.categories c ON c.id = x.category_id AND c.company_id = x.company_id
  WHERE s.company_id = :'company_id'::uuid AND s.deleted_at IS NULL
    AND date_trunc('month', s.settled_on)::date IN (SELECT month FROM months)
  UNION ALL
  SELECT date_trunc('month', t.occurred_on)::date, t.amount, c.kind, c.system_key, c.is_payroll,
         CASE t.direction WHEN 'out' THEN 'payable' ELSE 'receivable' END
  FROM finance.transactions t
  JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
  WHERE t.company_id = :'company_id'::uuid AND t.deleted_at IS NULL AND t.origin = 'manual'
    AND date_trunc('month', t.occurred_on)::date IN (SELECT month FROM months)
),
before AS (
  SELECT m.month,
         coalesce(sum(p.net) FILTER (WHERE p.cat_kind = 'expense' AND p.title_kind = 'payable' AND NOT p.payroll
                                     AND coalesce(p.system_key, '') NOT IN ('grain_purchase', 'withheld_tax',
                                         'intercompany_receivable', 'intercompany_payable')), 0) AS expense,
         coalesce(sum(p.net) FILTER (WHERE p.cat_kind = 'expense'
                                     AND coalesce(p.system_key, '') NOT IN ('intercompany_receivable', 'intercompany_payable')), 0) AS category
  FROM months m LEFT JOIN paid p ON p.month = m.month
  GROUP BY m.month
),
leaving AS (
  SELECT date_trunc('month', settled_on)::date AS month,
         coalesce(sum(net) FILTER (WHERE cat_kind = 'expense' AND NOT payroll_report
                                   AND coalesce(system_key, '') NOT IN ('grain_purchase', 'withheld_tax',
                                       'intercompany_receivable', 'intercompany_payable')), 0) AS expense,
         coalesce(sum(net) FILTER (WHERE cat_kind = 'expense'
                                   AND coalesce(system_key, '') NOT IN ('intercompany_receivable', 'intercompany_payable')), 0) AS category,
         count(DISTINCT title_id) AS titles
  FROM moved GROUP BY 1
)
SELECT to_char(b.month, 'YYYY-MM') AS mes,
       l.titles AS contas_que_mudam,
       (b.expense / 100.0)::numeric(16, 2) AS despesas_antes_rs,
       ((b.expense - l.expense) / 100.0)::numeric(16, 2) AS despesas_depois_rs,
       (b.category / 100.0)::numeric(16, 2) AS categorias_despesa_antes_rs,
       ((b.category - l.category) / 100.0)::numeric(16, 2) AS categorias_despesa_depois_rs
FROM before b JOIN leaving l ON l.month = b.month
ORDER BY b.month;
\echo '"Depois" vale só se você aprovar a troca de categoria de cada conta da lista 5c (H-1). Sem a aprovação, as categorias ficam como estão e os relatórios não mudam.'

\echo '--- 5c. Troca de categoria para "Por conta de sócio" (H-1): precisa da sua aprovação explícita, conta por conta ---'
SELECT r.title_id AS titulo_id,
       r.description AS conta,
       r.category AS categoria_atual,
       'Por conta de sócio' AS categoria_proposta,
       (sum(r.net) / 100.0)::numeric(16, 2) AS pago_rs,
       string_agg(DISTINCT to_char(r.settled_on, 'YYYY-MM'), ', ') AS meses,
       CASE WHEN bool_or(r.title_any_closed) THEN 'NÃO MUDA: tem baixa em mês fechado (fica como despesa da empresa)'
            ELSE 'muda só com a sua aprovação' END AS situacao
FROM jsonb_to_recordset(:'sh3'::jsonb) AS r(title_id uuid, description text, category text, settlement_id uuid, settled_on date,
                                             net bigint, excluded boolean, removed boolean, already_linked boolean,
                                             title_any_closed boolean)
WHERE r.settlement_id IS NOT NULL AND NOT r.excluded AND NOT r.removed AND NOT r.already_linked
GROUP BY r.title_id, r.description, r.category
ORDER BY min(r.settled_on), r.title_id;

\echo
\echo '=== 6. SH-5: grão do sócio ==='
WITH ref AS (
  SELECT DISTINCT ON (rp.product_id) rp.product_id, rp.price_per_sack
  FROM finance.shareholder_reference_prices rp
  WHERE rp.company_id = :'company_id'::uuid AND rp.partner_id = :'partner_id'::uuid
  ORDER BY rp.product_id, rp.created_at DESC, rp.id DESC
)
SELECT pr.name AS produto,
       coalesce(h.name, 'sem safra') AS safra,
       (b.quantity / 60000.0)::numeric(14, 2) AS saldo_sc,
       CASE WHEN b.quantity >= 0 THEN 'sem dívida'
            WHEN pr.category = 'grain' THEN 'dívida em grão (valor só de referência)'
            ELSE 'devido em grão, nunca em R$ (resíduo)' END AS natureza,
       CASE WHEN b.quantity < 0 AND pr.category = 'grain' THEN (ref.price_per_sack / 100.0)::numeric(16, 2) END AS preco_referencia_sc_rs,
       CASE WHEN b.quantity < 0 AND pr.category = 'grain' AND ref.price_per_sack IS NOT NULL
            THEN (round(-b.quantity::numeric * ref.price_per_sack / 60000) / 100.0)::numeric(16, 2) END AS valor_referencia_rs,
       CASE WHEN b.quantity < 0 AND pr.category = 'grain'
            THEN 'cobrança em R$ aguarda P-1 e a simulação H-5; o S5 não lança'
            WHEN b.quantity < 0 THEN 'cobrada em grão (AC-33); o S5 não lança' END AS situacao
FROM inventory.stock_balances b
JOIN inventory.products pr ON pr.id = b.product_id AND pr.company_id = b.company_id
LEFT JOIN inventory.harvests h ON h.id = b.harvest_id AND h.company_id = b.company_id
LEFT JOIN ref ON ref.product_id = b.product_id
WHERE b.company_id = :'company_id'::uuid AND b.owner_id = :'partner_id'::uuid AND b.quantity <> 0
ORDER BY pr.name, h.starts_on NULLS FIRST;
\echo 'Saldo inicial de milho do sócio: 0 sc, nada a lançar (H-2). Todo saldo negativo é dívida.'

\echo
\echo '=== 7. SH-6: o aporte (registros candidatos nesta companhia) ==='
WITH tx AS (
  SELECT 'transação' AS record, t.id, t.occurred_on AS dated_on, t.amount AS total, 0::bigint AS open,
         t.description, a.name AS account, c.name AS category, t.origin,
         t.amount = :'aporte_cents'::bigint AS value_match,
         (t.description ~* '(aporte|integraliza)' OR coalesce(c.name, '') ~* 'aporte') AS text_match,
         CASE WHEN t.origin = 'settlement' THEN 'settlement:' || t.origin_id
              WHEN t.origin = 'shareholder_ledger' THEN NULL
              ELSE 'transaction:' || t.id END AS key
  FROM finance.transactions t
  JOIN finance.accounts a ON a.id = t.account_id AND a.company_id = t.company_id
  LEFT JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
  WHERE t.company_id = :'company_id'::uuid AND t.deleted_at IS NULL AND t.direction = 'in'
    AND (t.amount = :'aporte_cents'::bigint OR t.description ~* '(aporte|integraliza)' OR coalesce(c.name, '') ~* 'aporte')
),
ti AS (
  SELECT 'título' AS record, x.id, (x.created_at AT TIME ZONE 'America/Sao_Paulo')::date AS dated_on,
         (SELECT coalesce(sum(i.amount), 0) FROM finance.installments i
          WHERE i.title_id = x.id AND (i.company_id IS NULL OR i.company_id = x.company_id)) AS total,
         (SELECT coalesce(sum(i.amount - i.settled), 0) FROM finance.installments i
          WHERE i.title_id = x.id AND (i.company_id IS NULL OR i.company_id = x.company_id)) AS open,
         x.description, NULL::text AS account, c.name AS category, x.origin,
         false AS value_match,
         (x.description ~* '(aporte|integraliza)' OR c.name ~* 'aporte') AS text_match,
         NULL::text AS key
  FROM finance.titles x
  JOIN finance.categories c ON c.id = x.category_id AND c.company_id = x.company_id
  WHERE x.company_id = :'company_id'::uuid AND x.deleted_at IS NULL AND x.kind = 'payable'
    AND x.partner_id = :'partner_id'::uuid
)
SELECT coalesce(jsonb_agg(to_jsonb(c) ORDER BY c.value_match DESC, c.text_match DESC, c.dated_on, c.id), '[]'::jsonb) AS sh6
FROM (
  SELECT * FROM tx
  UNION ALL
  SELECT record, id, dated_on, total, open, description, account, category, origin,
         total = :'aporte_cents'::bigint, text_match, key
  FROM ti WHERE text_match OR total = :'aporte_cents'::bigint
) c
WHERE :'aporte_cents'::bigint >= 0 \gset

SELECT r.record AS registro,
       r.dated_on AS data,
       r.account AS conta,
       r.category AS categoria,
       r.origin AS origem,
       (r.total / 100.0)::numeric(16, 2) AS valor_rs,
       (r.open / 100.0)::numeric(16, 2) AS em_aberto_rs,
       r.value_match AS valor_igual,
       r.text_match AS cita_aporte,
       CASE WHEN r.record = 'transação' AND r.key IS NULL THEN 'não lança: já é da conta corrente'
            WHEN r.record = 'transação' THEN 'crédito "Lançamento do histórico" ligado a esta entrada; nenhuma nova entrada no banco'
            WHEN r.open > 0 THEN 'crédito do valor em aberto (baixa contra a conta corrente)'
            ELSE 'nada a lançar: conta já paga ao sócio' END AS o_que_a_aplicacao_faria,
       r.description AS descricao,
       r.id
FROM jsonb_to_recordset(:'sh6'::jsonb) AS r(record text, id uuid, dated_on date, total bigint, open bigint, description text,
                                             account text, category text, origin text, value_match boolean,
                                             text_match boolean, key text)
LIMIT 40;
SELECT 'mostrando ' || least(n, 40) || ' de ' || n AS linhas_da_secao_7
FROM (SELECT jsonb_array_length(:'sh6'::jsonb) AS n) x;
\echo 'Candidatos: entrada com valor igual a aporte_value, ou descrição/categoria que cita aporte; ou conta a pagar ao sócio que cita aporte ou tem o valor. Confirme qual é (Q-25 (sócio)).'

SELECT coalesce(jsonb_agg(jsonb_build_object(
         'ord', '6-' || r.dated_on || '-' || r.id,
         'check', 'SH-6', 'kind', 'history', 'direction', 'credit',
         'amount', CASE WHEN r.record = 'transação' THEN r.total ELSE r.open END,
         'source', CASE WHEN r.record = 'transação' THEN 'transaction:' || r.id ELSE 'title:' || r.id END,
         'keys', CASE WHEN r.record = 'transação' THEN jsonb_build_array(r.key) ELSE jsonb_build_array('offset:new:' || r.id) END,
         'pair', NULL,
         'description', left('Aporte de ' || to_char(r.dated_on, 'DD/MM/YYYY') || ' (histórico)', 200),
         'status', 'decidir: Q-25 (sócio), confirmar este registro')), '[]'::jsonb) AS e6
FROM jsonb_to_recordset(:'sh6'::jsonb) AS r(record text, id uuid, dated_on date, total bigint, open bigint, key text)
WHERE (r.record = 'transação' AND r.key IS NOT NULL) OR (r.record = 'título' AND r.open > 0) \gset

SELECT (:'e1'::jsonb || :'e2'::jsonb || :'e3'::jsonb || :'e6'::jsonb) AS entries \gset

\echo
\echo '=== 8. Lançamentos propostos (nada foi lançado) ==='
SELECT row_number() OVER (ORDER BY e.ord) AS n,
       e."check" AS verificacao,
       CASE e.kind WHEN 'history' THEN 'Lançamento do histórico' WHEN 'on_behalf_payment' THEN 'Pagamento por conta do sócio'
                   ELSE e.kind END AS tipo,
       e.kind AS tipo_codigo,
       CASE e.direction WHEN 'credit' THEN 'crédito (a favor do sócio)' ELSE 'débito (a favor da empresa)' END AS sentido,
       :'apply_day'::date AS data,
       (e.amount / 100.0)::numeric(16, 2) AS valor_rs,
       e.source AS origem,
       (SELECT coalesce(string_agg(k, ' '), '(sem chave)') FROM jsonb_array_elements_text(e.keys) k) AS chaves,
       e.pair AS par,
       e.description AS descricao,
       e.status AS situacao
FROM jsonb_to_recordset(:'entries'::jsonb) AS e(ord text, "check" text, kind text, direction text, amount bigint, source text,
                                                keys jsonb, pair text, description text, status text)
ORDER BY e.ord;
\echo 'Data: todos no dia da aplicação; a data original está na descrição (D-A10). "lançar": entra com o seu "pode aplicar". "decidir": entra só se você confirmar o item.'

\echo
\echo '=== 9. SH-4: contagem em dobro (chaves de origem) ==='
WITH keys AS (
  SELECT e.ord, e."check", e.status, k AS key
  FROM jsonb_to_recordset(:'entries'::jsonb) AS e(ord text, "check" text, status text, keys jsonb)
  CROSS JOIN LATERAL jsonb_array_elements_text(e.keys) k
),
live AS (
  SELECT l.key, l.entry_id FROM jsonb_to_recordset(:'live_keys'::jsonb) AS l(key text, entry_id uuid)
),
dup AS (
  SELECT key, count(*) AS n, string_agg("check" || ' (' || status || ')', '; ' ORDER BY ord) AS where_from,
         bool_and(status = 'lançar') AS all_firm
  FROM keys GROUP BY key HAVING count(*) > 1
)
SELECT 'chave repetida nesta aplicação' AS problema, d.key AS chave, d.where_from AS onde,
       CASE WHEN d.all_firm THEN 'FALHA' ELSE 'decidir: escolha um dos candidatos' END AS resultado
FROM dup d
UNION ALL
SELECT 'chave já lançada na conta corrente', k.key, k."check" || ' (entrada ' || l.entry_id || ')', 'FALHA'
FROM keys k JOIN live l ON l.key = k.key
UNION ALL
SELECT 'chave nula (registro sem chave válida)', '', k."check", 'FALHA'
FROM keys k WHERE k.key IS NULL OR k.key = '' OR k.key LIKE '%:'
ORDER BY 1, 2;

SELECT count(*) AS chaves_propostas,
       count(DISTINCT key) AS chaves_distintas,
       (SELECT count(*) FROM jsonb_to_recordset(:'live_keys'::jsonb) AS l(key text)) AS chaves_ja_lancadas
FROM (SELECT k AS key FROM jsonb_to_recordset(:'entries'::jsonb) AS e(keys jsonb)
      CROSS JOIN LATERAL jsonb_array_elements_text(e.keys) k) x;
\echo 'Uma transação de uma baixa conta como a baixa; uma conta paga conta como cada baixa viva dela; baixa de encontro da conta corrente nunca é origem. Precisa dar 0 FALHA.'

\echo
\echo '=== 10. SH-7: saldo resultante ==='
WITH e AS (
  SELECT x.* FROM jsonb_to_recordset(:'entries'::jsonb) AS x(direction text, amount bigint, status text, "check" text)
),
sums AS (
  SELECT coalesce(sum(CASE direction WHEN 'credit' THEN amount ELSE -amount END) FILTER (WHERE status = 'lançar'), 0) AS firm,
         coalesce(sum(CASE direction WHEN 'credit' THEN amount ELSE -amount END) FILTER (WHERE "check" = 'SH-3' AND status <> 'lançar'), 0) AS q28,
         coalesce(sum(CASE direction WHEN 'credit' THEN amount ELSE -amount END) FILTER (WHERE "check" = 'SH-2'), 0) AS q27,
         coalesce(sum(CASE direction WHEN 'credit' THEN amount ELSE -amount END) FILTER (WHERE "check" = 'SH-6'), 0) AS q25
  FROM e
)
SELECT cenario,
       (saldo / 100.0)::numeric(16, 2) AS saldo_rs,
       CASE WHEN saldo > 0 THEN 'A favor do sócio' WHEN saldo < 0 THEN 'A favor da empresa' ELSE 'Zerado' END AS leitura
FROM sums,
     LATERAL (VALUES
       (1, 'saldo atual da conta corrente', :'ledger_balance'::bigint),
       (2, 'depois dos itens "lançar"', :'ledger_balance'::bigint + firm),
       (3, '+ contas pagas em mês fechado (Q-28 (a))', :'ledger_balance'::bigint + firm + q28),
       (4, '+ todos os candidatos do empréstimo daqui (Q-27)', :'ledger_balance'::bigint + firm + q28 + q27),
       (5, '+ todos os candidatos do aporte (Q-25)', :'ledger_balance'::bigint + firm + q28 + q27 + q25)
     ) v(o, cenario, saldo)
ORDER BY o;
\echo 'Os cenários 4 e 5 somam TODOS os candidatos: depois que você escolher, conta só o que for confirmado.'

SELECT pr.name AS produto,
       (sum(-b.quantity) / 60000.0)::numeric(14, 2) AS devido_sc,
       CASE WHEN pr.category = 'grain' THEN 'grão (fora do saldo em R$)' ELSE 'resíduo, em grão (fora do saldo em R$)' END AS natureza
FROM inventory.stock_balances b
JOIN inventory.products pr ON pr.id = b.product_id AND pr.company_id = b.company_id
WHERE b.company_id = :'company_id'::uuid AND b.owner_id = :'partner_id'::uuid AND b.quantity < 0
GROUP BY pr.name, pr.category
ORDER BY pr.name;

\echo
\echo '=== 11. Verificações ==='
WITH e AS (
  SELECT x.* FROM jsonb_to_recordset(:'entries'::jsonb) AS x("check" text, status text, keys jsonb)
),
keys AS (SELECT e.status, k AS key FROM e CROSS JOIN LATERAL jsonb_array_elements_text(e.keys) k),
dup AS (SELECT key, bool_and(status = 'lançar') AS all_firm FROM keys GROUP BY key HAVING count(*) > 1),
live AS (SELECT l.key FROM jsonb_to_recordset(:'live_keys'::jsonb) AS l(key text)),
sh1 AS (SELECT * FROM jsonb_to_recordset(:'sh1'::jsonb) AS r(target boolean, open bigint, paid_net bigint,
                                                             date_from_fallback boolean, non_cash boolean)),
sh2 AS (SELECT * FROM jsonb_to_recordset(:'sh2'::jsonb) AS r(company_id uuid, proposal text, excluded boolean)),
sh3 AS (SELECT * FROM jsonb_to_recordset(:'sh3'::jsonb) AS r(title_id uuid, settlement_id uuid, posts boolean, excluded boolean,
                                                             removed boolean, already_linked boolean, month_closed boolean,
                                                             account_closed boolean, title_any_closed boolean)),
sh6 AS (SELECT * FROM jsonb_to_recordset(:'sh6'::jsonb) AS r(record text, key text, open bigint))
SELECT v.id AS verificacao, v.what AS o_que,
       CASE WHEN v.applies THEN v.ok ELSE 0 END AS ok,
       CASE WHEN v.applies THEN v.fail ELSE 0 END AS falha,
       CASE WHEN v.applies THEN v.decide ELSE 0 END AS decidir,
       CASE WHEN NOT v.applies THEN 'não se aplica (variável não informada)'
            WHEN v.fail > 0 THEN 'FALHA' WHEN v.decide > 0 THEN 'aguarda decisão' ELSE 'ok' END AS resultado
FROM (VALUES
  ('SH-0', 'impressões digitais lidas; sócio nas configurações; mês da aplicação aberto',
   (SELECT count(*) FROM finance.accounts a WHERE a.company_id = :'company_id'::uuid),
   (CASE WHEN EXISTS (SELECT 1 FROM finance.settings_shareholders s
                      WHERE s.company_id = :'company_id'::uuid AND s.partner_id = :'partner_id'::uuid) THEN 0 ELSE 1 END)
   + (CASE WHEN date_trunc('month', :'apply_day'::date)::date
                IN (SELECT (jsonb_array_elements_text(:'closed_months'::jsonb))::date) THEN 1 ELSE 0 END)
   + (CASE WHEN :'apply_day'::date < (now() AT TIME ZONE 'America/Sao_Paulo')::date THEN 1 ELSE 0 END),
   0::bigint, true),
  ('SH-1', 'compra na data informada encontrada uma vez',
   (SELECT count(*) FROM sh1 WHERE target),
   (CASE WHEN (SELECT count(*) FROM sh1 WHERE target) = 0 THEN 1 ELSE 0 END)::bigint,
   (CASE WHEN (SELECT count(*) FROM sh1 WHERE target) > 1 THEN 1 ELSE 0 END)
   + (SELECT count(*) FROM sh1 WHERE target AND (date_from_fallback OR (non_cash AND paid_net > 0))),
   :'purchase_day' <> ''),
  ('SH-2', 'empréstimo: candidatos nesta companhia (lançáveis) e em outra companhia',
   (SELECT count(*) FROM sh2 WHERE company_id = :'company_id'::uuid AND proposal IS NOT NULL),
   (CASE WHEN (SELECT count(*) FROM sh2) = 0 THEN 1 ELSE 0 END)::bigint,
   (SELECT count(*) FROM sh2 WHERE proposal IS NOT NULL OR company_id <> :'company_id'::uuid),
   :'loan_cents'::bigint >= 0),
  ('SH-3', 'baixas de contas marcadas: lançáveis / excluídas (folha) / mês fechado',
   (SELECT count(*) FROM sh3 WHERE posts AND NOT already_linked AND NOT (month_closed OR account_closed)),
   (SELECT count(*) FROM sh3 WHERE already_linked AND posts),
   (SELECT count(*) FROM sh3 WHERE posts AND NOT already_linked AND (month_closed OR account_closed))
   + (SELECT count(DISTINCT title_id) FROM sh3 WHERE settlement_id IS NOT NULL AND NOT excluded AND NOT removed
                                                  AND NOT already_linked AND NOT title_any_closed),
   true),
  ('SH-4', 'chaves de origem sem repetição (lançar) e sem chave já lançada',
   (SELECT count(DISTINCT key) FROM keys),
   (SELECT count(*) FROM dup WHERE all_firm) + (SELECT count(*) FROM keys k JOIN live l ON l.key = k.key)
   + (SELECT count(*) FROM keys WHERE key IS NULL OR key = '' OR key LIKE '%:'),
   (SELECT count(*) FROM dup WHERE NOT all_firm), true),
  ('SH-5', 'saldos de grão do sócio lidos (nada a lançar)',
   (SELECT count(*) FROM inventory.stock_balances b
    WHERE b.company_id = :'company_id'::uuid AND b.owner_id = :'partner_id'::uuid AND b.quantity <> 0),
   0::bigint, 0::bigint, true),
  ('SH-6', 'aporte: candidatos lançáveis',
   (SELECT count(*) FROM sh6 WHERE (record = 'transação' AND key IS NOT NULL) OR (record = 'título' AND open > 0)),
   (CASE WHEN (SELECT count(*) FROM sh6 WHERE (record = 'transação' AND key IS NOT NULL) OR (record = 'título' AND open > 0)) = 0
         THEN 1 ELSE 0 END)::bigint,
   (SELECT count(*) FROM sh6 WHERE (record = 'transação' AND key IS NOT NULL) OR (record = 'título' AND open > 0)),
   :'aporte_cents'::bigint >= 0),
  ('SH-7', 'saldo resultante calculado',
   (SELECT count(*) FROM e), 0::bigint, 0::bigint, true)
) v(id, what, ok, fail, decide, applies)
ORDER BY v.id;
\echo 'ok = itens conferidos; falha = itens que impedem a aplicação; decidir = itens que esperam a sua resposta (seção 12).'
\echo 'SH-1 só se aplica com purchase_date, SH-2 com loan_value, SH-6 com aporte_value. Informadas, falham quando nada foi achado.'

\echo
\echo '=== 12. Itens para a sua decisão ==='
SELECT q.questao, q.item, q.valor_rs, q.detalhe
FROM (
  SELECT 1 AS o, 'H-1: trocar a categoria para "Por conta de sócio"? (aprovação explícita por conta)' AS questao,
         r.description AS item, (sum(r.net) / 100.0)::numeric(16, 2) AS valor_rs,
         'título ' || r.title_id || '; meses ' || string_agg(DISTINCT to_char(r.settled_on, 'YYYY-MM'), ', ') AS detalhe,
         min(r.settled_on) AS d
  FROM jsonb_to_recordset(:'sh3'::jsonb) AS r(title_id uuid, description text, settlement_id uuid, settled_on date, net bigint,
                                               excluded boolean, removed boolean, already_linked boolean, title_any_closed boolean)
  WHERE r.settlement_id IS NOT NULL AND NOT r.excluded AND NOT r.removed AND NOT r.already_linked AND NOT r.title_any_closed
  GROUP BY r.title_id, r.description
  UNION ALL
  SELECT 2, 'Q-25 (sócio): este é o registro do aporte?', r.description,
         (CASE WHEN r.record = 'transação' THEN r.total ELSE r.open END / 100.0)::numeric(16, 2),
         r.record || ' ' || r.id || ' de ' || to_char(r.dated_on, 'DD/MM/YYYY')
         || CASE WHEN r.value_match THEN '; valor igual' ELSE '' END, r.dated_on
  FROM jsonb_to_recordset(:'sh6'::jsonb) AS r(record text, id uuid, dated_on date, total bigint, open bigint, description text,
                                               value_match boolean, key text)
  WHERE (r.record = 'transação' AND r.key IS NOT NULL) OR (r.record = 'título' AND r.open > 0)
  UNION ALL
  SELECT 3, CASE WHEN r.company_id = :'company_id'::uuid THEN 'Q-27 (sócio): este registro DAQUI é do empréstimo?'
                 ELSE 'Q-27 (sócio): registro em OUTRA companhia (' || co.name || '): (a) fica só listado / (b) entra o valor inteiro aqui sem ligação' END,
         r.description, (r.total / 100.0)::numeric(16, 2),
         r.record || ' ' || r.id || ' de ' || to_char(r.dated_on, 'DD/MM/YYYY')
         || CASE WHEN r.value_match THEN '; valor igual' ELSE '' END, r.dated_on
  FROM jsonb_to_recordset(:'sh2'::jsonb) AS r(company_id uuid, record text, id uuid, description text, dated_on date,
                                               total bigint, proposal text, value_match boolean)
  JOIN party.companies co ON co.id = r.company_id
  WHERE r.proposal IS NOT NULL OR r.company_id <> :'company_id'::uuid
  UNION ALL
  SELECT 4, 'Q-28 (sócio): conta paga em mês fechado: (a) débito no dia da aplicação, mês fechado sem mudança / (b) fora da conta',
         r.description, (r.net / 100.0)::numeric(16, 2),
         'baixa ' || r.settlement_id || ' de ' || to_char(r.settled_on, 'DD/MM/YYYY'), r.settled_on
  FROM jsonb_to_recordset(:'sh3'::jsonb) AS r(description text, settlement_id uuid, settled_on date, net bigint, posts boolean,
                                               already_linked boolean, month_closed boolean, account_closed boolean)
  WHERE r.posts AND NOT r.already_linked AND (r.month_closed OR r.account_closed)
  UNION ALL
  SELECT 5, 'SH-1: mais de uma compra na data informada: qual entra?', r.description, (r.total / 100.0)::numeric(16, 2),
         'título ' || r.id, r.bought_on
  FROM jsonb_to_recordset(:'sh1'::jsonb) AS r(id uuid, description text, total bigint, bought_on date, target boolean)
  WHERE r.target AND :'sh1_targets'::int > 1
  UNION ALL
  SELECT 5, 'SH-1: a data da compra veio da criação da conta (sem compra nem fixação ligada): é esta a compra?',
         r.description, (r.total / 100.0)::numeric(16, 2), 'título ' || r.id, r.bought_on
  FROM jsonb_to_recordset(:'sh1'::jsonb) AS r(id uuid, description text, total bigint, bought_on date, target boolean,
                                               date_from_fallback boolean)
  WHERE r.target AND r.date_from_fallback
  UNION ALL
  SELECT 5, 'SH-1: parte paga por baixa sem dinheiro (encontro/crédito): entra como crédito + débito?',
         r.description, (r.paid_net / 100.0)::numeric(16, 2), 'título ' || r.id, r.bought_on
  FROM jsonb_to_recordset(:'sh1'::jsonb) AS r(id uuid, description text, paid_net bigint, bought_on date, target boolean,
                                               non_cash boolean)
  WHERE r.target AND r.non_cash AND r.paid_net > 0
  UNION ALL
  SELECT 6, 'D-A16: a parte já paga da compra entra como crédito + débito, sem estorno da baixa e sem movimento no banco. Manter?',
         r.description, (r.paid_net / 100.0)::numeric(16, 2), 'título ' || r.id, r.bought_on
  FROM jsonb_to_recordset(:'sh1'::jsonb) AS r(id uuid, description text, paid_net bigint, bought_on date, target boolean)
  WHERE r.target AND r.paid_net > 0
) q
ORDER BY q.o, q.d, q.item;

ROLLBACK;
