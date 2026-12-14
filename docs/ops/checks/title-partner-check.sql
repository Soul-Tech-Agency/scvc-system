-- Title partner check: is a payable or receivable registered to the right partner? For one title,
-- what it is, where it came from (for an input purchase: the purchase, its supplier and its nota
-- fiscal), which partners of the company match its description or its nota's issuer, and what
-- needs to be corrected and how. Nothing is applied. No UPDATE is ever derived from this output;
-- production data changes only through the application's use cases.
--
-- How to run (psql 12 or later), with a read-only role that can read the party, finance and
-- fiscal schemas (and, for the last section, the tables that name partners). Do not run it during
-- a deploy or a migration. Keep the password off the command line: use ~/.pgpass (mode 0600),
-- PGPASSWORD set in the environment, or a service entry (service=<name> in ~/.pg_service.conf).
--   psql -X -v ON_ERROR_STOP=1 \
--     -v company_id=<uuid of the company in party.companies> \
--     -v title_id=<uuid of the title in finance.titles> \
--     [-v novo_parceiro_id=<uuid of the partner the title should name>] \
--     -f docs/ops/checks/title-partner-check.sql "service=<name>"
--   Without novo_parceiro_id, section 5 uses the only partner whose document equals the nota's
--   issuer document, when there is exactly one; otherwise it asks for novo_parceiro_id. A
--   novo_parceiro_id that is not a uuid stops the script before anything is read.
--
-- The output lists ids, amounts, descriptions, partner names and documents: it is for the user's
-- eyes only. Send it in the conversation, never into the repository.
--
-- Read-only: one BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY, closed by ROLLBACK.
-- No CREATE, no temp table, no write. The script sets, for its transaction only,
-- statement_timeout = '60s', lock_timeout = '2s', TimeZone = 'UTC' and DateStyle = 'ISO, YMD'.
-- Dates are ISO; created_at is read as its UTC date. Amounts are in reais (centavos / 100).
-- Every read is filtered by company_id. Section 6 counts rows per table with query_to_xml over a
-- fixed list of (schema, table, column) that name a partner, read from pg_catalog: a column that
-- does not exist, or a schema or table the role may not use or read, is listed with the reason and
-- not counted (format with %I and %L; no text from the data goes into the SQL).
--
-- Sections, in order:
--   1  O título: kind, origin, amount, open amount, status, description, partner, created date.
--   2  A origem: for origin input_purchase, the purchase (supplier, nota number, date, status);
--      input purchases have no weighing ticket in the schema. Other origins: only origin and
--      origin_id (section 1).
--   3  Notas fiscais ligadas: from fiscal (the purchase's or the title's invoice, and
--      titles.fiscal_invoice_id) and from the title's documents (finance.document_invoices):
--      number, series, issuer name and document, date, total, access key.
--   4  Parceiros candidatos: partners of the company whose document equals a nota's issuer
--      document, or whose name contains a word (4 letters or more, common words left out) of the
--      title's description or of a nota's issuer name; the current partner is marked. The document
--      of a candidate that does not match by document shows only its last 4 digits.
--   5  O QUE PRECISA SER CORRIGIDO (informativo; a correção é feita pelo sistema): the correct
--      partner, then each record naming the wrong one (the title's partner_id; for an input
--      purchase, its supplier_id) with the current and the correct partner and how to correct it in
--      the application, by origin; then the title's installments and settlements (existing
--      settlements must be reversed first).
--   6  O que mais usa o parceiro atual: per table and column, rows of the company that name the
--      current partner, so the user sees whether the record is used elsewhere. References kept
--      in history or audit are not counted.

\set QUIET on
\pset footer off
\pset pager off
\pset null ''

\if :{?company_id}
\else
\echo 'Informe -v company_id=<uuid da companhia>.'
\quit
\endif
\if :{?title_id}
\else
\echo 'Informe -v title_id=<uuid do título>.'
\quit
\endif
\if :{?novo_parceiro_id}
\else
\set novo_parceiro_id ''
\endif

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '2s';
SET LOCAL TimeZone = 'UTC';
SET LOCAL DateStyle = 'ISO, YMD';
SET LOCAL idle_in_transaction_session_timeout = '600s';

SELECT :'novo_parceiro_id' = ''
       OR :'novo_parceiro_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' AS novo_ok \gset

\if :novo_ok
\else
\echo 'novo_parceiro_id precisa ser um uuid (xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx). Nada foi lido.'
ROLLBACK;
\quit
\endif

SELECT count(*) = 1 AS title_ok,
       coalesce(max(t.partner_id::text), '') AS parceiro_atual,
       coalesce(max(t.origin), '') AS origem,
       coalesce(max(t.origin_id::text), '') AS origem_id
FROM finance.titles t
WHERE t.id = :'title_id'::uuid
  AND t.company_id = :'company_id'::uuid \gset

\if :title_ok
\else
\echo 'Título não encontrado nesta companhia. Nada foi lido.'
ROLLBACK;
\quit
\endif

\echo
\echo '=== 1. O título ==='
SELECT t.id,
       CASE WHEN t.kind = 'receivable' THEN 'A receber' ELSE 'A pagar' END AS tipo,
       t.origin AS origem,
       t.origin_id AS origem_id,
       (sum(i.amount) / 100.0)::numeric(16, 2) AS valor_rs,
       (sum(i.amount - i.settled) / 100.0)::numeric(16, 2) AS em_aberto_rs,
       CASE WHEN sum(i.settled) = 0 THEN 'Em aberto'
            WHEN sum(i.settled) < sum(i.amount) THEN 'Parcialmente pago'
            ELSE 'Quitado' END AS situacao,
       t.description AS descricao,
       t.partner_id AS parceiro_id,
       p.name AS parceiro,
       p.document AS parceiro_documento,
       t.created_at::date AS criado_em,
       t.deleted_at IS NOT NULL AS removido,
       t.fiscal_invoice_id AS nota_fiscal_id
FROM finance.titles t
JOIN finance.installments i
  ON i.title_id = t.id
 AND (i.company_id IS NULL OR i.company_id = t.company_id)
LEFT JOIN party.partners p ON p.id = t.partner_id AND p.company_id = t.company_id
WHERE t.id = :'title_id'::uuid
  AND t.company_id = :'company_id'::uuid
GROUP BY t.id, t.kind, t.origin, t.origin_id, t.description, t.partner_id, p.name, p.document,
         t.created_at, t.deleted_at, t.fiscal_invoice_id;

\echo
\echo '=== 2. A origem (compra de insumos) ==='
SELECT ip.id AS compra_id,
       ip.supplier_id AS fornecedor_id,
       p.name AS fornecedor,
       p.document AS fornecedor_documento,
       ip.invoice_number AS numero_nf,
       ip.purchased_on AS comprada_em,
       ip.status AS situacao,
       ip.created_at::date AS criada_em
FROM finance.titles t
JOIN finance.input_purchases ip
  ON ip.id = t.origin_id
 AND ip.company_id = t.company_id
LEFT JOIN party.partners p ON p.id = ip.supplier_id AND p.company_id = ip.company_id
WHERE t.id = :'title_id'::uuid
  AND t.company_id = :'company_id'::uuid
  AND t.origin = 'input_purchase';

\echo
\echo '=== 3. Notas fiscais ligadas ==='
WITH title AS (
  SELECT t.id, t.company_id, t.origin, t.origin_id, t.fiscal_invoice_id
  FROM finance.titles t
  WHERE t.id = :'title_id'::uuid
    AND t.company_id = :'company_id'::uuid
),
notes AS (
  SELECT 'fiscal' AS fonte, n.id, n.number, n.series, n.issuer_name, n.issuer_document,
         n.issued_on, n.total, n.access_key, n.deleted_at IS NOT NULL AS removida
  FROM title t
  JOIN fiscal.invoices n
    ON n.company_id = t.company_id
   AND (n.id = t.fiscal_invoice_id
        OR EXISTS (SELECT 1 FROM fiscal.invoice_operations o
                   WHERE o.invoice_id = n.id
                     AND ((o.operation = 'input_purchase' AND t.origin = 'input_purchase'
                           AND o.operation_id = t.origin_id)
                       OR (o.operation = 'title' AND o.operation_id = t.id))))
  UNION ALL
  SELECT 'documento do título', d.document_id, d.number, d.series, d.issuer_name, d.issuer_document,
         d.issued_on, d.total, d.access_key, l.unlinked_at IS NOT NULL
  FROM title t
  JOIN finance.document_links l
    ON l.company_id = t.company_id
   AND l.title_id = t.id
  JOIN finance.document_invoices d
    ON d.document_id = l.document_id
   AND d.company_id = l.company_id
)
SELECT fonte,
       id,
       number AS numero,
       series AS serie,
       issuer_name AS emitente,
       issuer_document AS emitente_documento,
       issued_on AS emitida_em,
       (total / 100.0)::numeric(16, 2) AS total_rs,
       access_key AS chave,
       removida AS removida_ou_desligada
FROM notes
ORDER BY fonte, issued_on, id;

\echo
\echo '=== 4. Parceiros candidatos (documento do emitente da NF ou palavras da descrição / do emitente) ==='
WITH title AS (
  SELECT t.id, t.company_id, t.origin, t.origin_id, t.fiscal_invoice_id, t.partner_id, t.description
  FROM finance.titles t
  WHERE t.id = :'title_id'::uuid
    AND t.company_id = :'company_id'::uuid
),
issuers AS (
  SELECT n.issuer_name, regexp_replace(n.issuer_document, '\D', '', 'g') AS doc
  FROM title t
  JOIN fiscal.invoices n
    ON n.company_id = t.company_id
   AND (n.id = t.fiscal_invoice_id
        OR EXISTS (SELECT 1 FROM fiscal.invoice_operations o
                   WHERE o.invoice_id = n.id
                     AND ((o.operation = 'input_purchase' AND t.origin = 'input_purchase'
                           AND o.operation_id = t.origin_id)
                       OR (o.operation = 'title' AND o.operation_id = t.id))))
  UNION
  SELECT d.issuer_name, regexp_replace(coalesce(d.issuer_document, ''), '\D', '', 'g')
  FROM title t
  JOIN finance.document_links l ON l.company_id = t.company_id AND l.title_id = t.id
  JOIN finance.document_invoices d ON d.document_id = l.document_id AND d.company_id = l.company_id
),
words AS (
  SELECT DISTINCT w
  FROM (SELECT description AS txt FROM title
        UNION ALL
        SELECT issuer_name FROM issuers WHERE issuer_name IS NOT NULL) s
  CROSS JOIN LATERAL regexp_split_to_table(lower(s.txt), '[^[:alnum:]]+') AS w
  WHERE char_length(w) >= 4
    AND w !~ '^[0-9]+$'
    AND w NOT IN ('compra', 'compras', 'insumo', 'insumos', 'pago', 'paga', 'pela', 'pelo',
                  'para', 'nota', 'fiscal', 'ltda', 'eireli', 'comercio', 'comércio',
                  'industria', 'indústria', 'servicos', 'serviços', 'parcela', 'referente')
)
SELECT p.id AS parceiro_id,
       p.name AS nome,
       CASE WHEN p.document IS NULL THEN NULL
            WHEN EXISTS (SELECT 1 FROM issuers i
                         WHERE i.doc <> ''
                           AND regexp_replace(p.document, '\D', '', 'g') = i.doc) THEN p.document
            ELSE '…' || right(regexp_replace(p.document, '\D', '', 'g'), 4) END AS documento,
       array_to_string(p.types, ', ') AS tipos,
       p.deleted_at IS NOT NULL AS removido,
       p.id = t.partner_id AS atual,
       EXISTS (SELECT 1 FROM issuers i
               WHERE i.doc <> ''
                 AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = i.doc) AS documento_do_emitente,
       (SELECT count(*) FROM words w WHERE position(w.w IN lower(p.name)) > 0) AS palavras_em_comum,
       (SELECT string_agg(w.w, ', ' ORDER BY w.w) FROM words w
        WHERE position(w.w IN lower(p.name)) > 0) AS palavras
FROM title t
JOIN party.partners p ON p.company_id = t.company_id
WHERE p.id = t.partner_id
   OR EXISTS (SELECT 1 FROM issuers i
              WHERE i.doc <> ''
                AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = i.doc)
   OR EXISTS (SELECT 1 FROM words w WHERE position(w.w IN lower(p.name)) > 0)
ORDER BY documento_do_emitente DESC, palavras_em_comum DESC, p.deleted_at NULLS FIRST, p.name, p.id
LIMIT 30;

WITH title AS (
  SELECT t.id, t.company_id, t.origin, t.origin_id, t.fiscal_invoice_id, t.partner_id
  FROM finance.titles t
  WHERE t.id = :'title_id'::uuid
    AND t.company_id = :'company_id'::uuid
),
issuer_docs AS (
  SELECT regexp_replace(n.issuer_document, '\D', '', 'g') AS doc
  FROM title t
  JOIN fiscal.invoices n
    ON n.company_id = t.company_id
   AND (n.id = t.fiscal_invoice_id
        OR EXISTS (SELECT 1 FROM fiscal.invoice_operations o
                   WHERE o.invoice_id = n.id
                     AND ((o.operation = 'input_purchase' AND t.origin = 'input_purchase'
                           AND o.operation_id = t.origin_id)
                       OR (o.operation = 'title' AND o.operation_id = t.id))))
  UNION
  SELECT regexp_replace(coalesce(d.issuer_document, ''), '\D', '', 'g')
  FROM title t
  JOIN finance.document_links l ON l.company_id = t.company_id AND l.title_id = t.id
  JOIN finance.document_invoices d ON d.document_id = l.document_id AND d.company_id = l.company_id
),
by_document AS (
  SELECT p.id
  FROM title t
  JOIN party.partners p ON p.company_id = t.company_id AND p.deleted_at IS NULL
  WHERE p.id IS DISTINCT FROM t.partner_id
    AND EXISTS (SELECT 1 FROM issuer_docs i
                WHERE i.doc <> ''
                  AND regexp_replace(coalesce(p.document, ''), '\D', '', 'g') = i.doc)
)
SELECT CASE WHEN :'novo_parceiro_id' <> '' THEN :'novo_parceiro_id'
            WHEN (SELECT count(*) FROM by_document) = 1 THEN (SELECT id::text FROM by_document)
            ELSE '' END AS alvo_id,
       CASE WHEN :'novo_parceiro_id' <> '' THEN 'informado (novo_parceiro_id)'
            WHEN (SELECT count(*) FROM by_document) = 1 THEN 'único parceiro com o documento do emitente da NF'
            ELSE '' END AS alvo_motivo \gset

SELECT :'alvo_id' <> '' AS tem_alvo \gset

\echo
\echo '=== 5. O QUE PRECISA SER CORRIGIDO (informativo; a correção é feita pelo sistema) ==='
\if :tem_alvo
SELECT p.id AS parceiro_correto_id,
       p.name AS parceiro_correto,
       p.document AS documento,
       array_to_string(p.types, ', ') AS tipos,
       :'alvo_motivo' AS escolhido_por,
       p.deleted_at IS NOT NULL AS removido,
       p.id = t.partner_id AS ja_e_o_atual
FROM finance.titles t
JOIN party.partners p ON p.company_id = t.company_id AND p.id = :'alvo_id'::uuid
WHERE t.id = :'title_id'::uuid
  AND t.company_id = :'company_id'::uuid;

SELECT count(*) = 1 AS alvo_ok
FROM party.partners p
WHERE p.id = :'alvo_id'::uuid
  AND p.company_id = :'company_id'::uuid
  AND p.deleted_at IS NULL \gset

\if :alvo_ok
\echo '--- 5a. Registros com o parceiro errado e como corrigir ---'
SELECT 'finance.titles' AS tabela, t.id, 'partner_id' AS coluna,
       t.partner_id AS parceiro_atual, :'alvo_id'::uuid AS parceiro_correto,
       CASE WHEN t.origin = 'input_purchase'
            THEN 'estornar a entrada no estoque, cancelar a compra de insumos e relançar com o fornecedor certo (pelo sistema)'
            WHEN t.origin = 'manual'
            THEN 'editar a conta na tela e trocar o parceiro (sem baixas)'
            ELSE 'corrigir na operação de origem' END AS como_corrigir
FROM finance.titles t
WHERE t.id = :'title_id'::uuid
  AND t.company_id = :'company_id'::uuid
  AND t.partner_id IS DISTINCT FROM :'alvo_id'::uuid
UNION ALL
SELECT 'finance.input_purchases', ip.id, 'supplier_id', ip.supplier_id, :'alvo_id'::uuid,
       'estornar a entrada no estoque, cancelar a compra de insumos e relançar com o fornecedor certo (pelo sistema)'
FROM finance.titles t
JOIN finance.input_purchases ip ON ip.id = t.origin_id AND ip.company_id = t.company_id
WHERE t.id = :'title_id'::uuid
  AND t.company_id = :'company_id'::uuid
  AND t.origin = 'input_purchase'
  AND ip.supplier_id IS DISTINCT FROM :'alvo_id'::uuid
ORDER BY 1, 2;

\echo '--- 5b. Parcelas e baixas do título (baixas existentes precisam ser estornadas antes) ---'
SELECT 'parcela' AS linha,
       i.number::text AS numero_ou_id,
       i.due_on AS data,
       (i.amount / 100.0)::numeric(16, 2) AS valor_rs,
       ((i.amount - i.settled) / 100.0)::numeric(16, 2) AS em_aberto_rs,
       NULL::text AS tipo
FROM finance.installments i
JOIN finance.titles t ON t.id = i.title_id AND t.company_id = :'company_id'::uuid
WHERE i.title_id = :'title_id'::uuid
  AND (i.company_id IS NULL OR i.company_id = t.company_id)
UNION ALL
SELECT 'baixa', s.id::text, s.settled_on, (s.amount / 100.0)::numeric(16, 2), NULL, s.kind
FROM finance.settlements s
WHERE s.title_id = :'title_id'::uuid
  AND s.company_id = :'company_id'::uuid
  AND s.deleted_at IS NULL
ORDER BY 1 DESC, 3, 2;
\else
\echo 'O parceiro correto precisa ser um parceiro desta companhia, não removido.'
\endif
\else
\echo 'Nenhum parceiro escolhido: rode de novo com -v novo_parceiro_id=<uuid de um candidato da seção 4>.'
\endif

\echo
\echo '=== 6. O que mais usa o parceiro atual (linhas desta companhia por tabela; finance.titles conta este título) ==='
SELECT :'parceiro_atual' <> '' AS tem_parceiro \gset
\if :tem_parceiro
WITH refs(schema_name, table_name, column_name) AS (
  VALUES ('finance', 'titles', 'partner_id'),
         ('finance', 'input_purchases', 'supplier_id'),
         ('finance', 'purchases', 'producer_id'),
         ('finance', 'sales', 'buyer_id'),
         ('finance', 'withdrawals', 'producer_id'),
         ('finance', 'contracts', 'partner_id'),
         ('finance', 'contract_buyers', 'partner_id'),
         ('finance', 'freights', 'carrier_id'),
         ('finance', 'brokerages', 'broker_id'),
         ('finance', 'producer_withholdings', 'producer_id'),
         ('finance', 'withholding_taxes', 'payee_id'),
         ('finance', 'monthly_withholdings', 'payee_id'),
         ('finance', 'service_contracts', 'partner_id'),
         ('finance', 'partner_contracts', 'buyer_id'),
         ('finance', 'partner_contracts', 'seller_id'),
         ('finance', 'settings_shareholders', 'partner_id'),
         ('finance', 'shareholder_bill_marks', 'partner_id'),
         ('finance', 'shareholder_reference_prices', 'partner_id'),
         ('finance', 'waiver_shortfall_charges', 'partner_id'),
         ('finance', 'harvest_closing_owners', 'owner_id'),
         ('finance', 'harvest_closing_tickets', 'customer_id'),
         ('inventory', 'stock_balances', 'owner_id'),
         ('inventory', 'movement_lines', 'owner_id'),
         ('party', 'company_links', 'partner_id'),
         ('party', 'partner_payment_accounts', 'partner_id'),
         ('fiscal', 'partner_tax_profiles', 'partner_id'),
         ('staff', 'employees', 'partner_id'),
         ('payroll', 'run_employees', 'partner_id'),
         ('tasks', 'sector_caretakers', 'partner_id'),
         ('tasks', 'task_responsibles', 'partner_id'),
         ('weighing', 'participant_aliases', 'partner_id'),
         ('inventory', 'movements', 'counterparty_id')
),
catalog AS (
  SELECT r.schema_name, r.table_name, r.column_name,
         n.oid IS NOT NULL AS schema_exists,
         c.oid IS NOT NULL AS table_exists,
         a.attnum IS NOT NULL AS column_exists,
         coalesce(has_schema_privilege(n.oid, 'USAGE'), false) AS can_use,
         coalesce(has_table_privilege(c.oid, 'SELECT'), false) AS can_select,
         EXISTS (SELECT 1 FROM pg_catalog.pg_attribute k
                 WHERE k.attrelid = c.oid
                   AND k.attname = 'company_id'
                   AND k.attnum > 0
                   AND NOT k.attisdropped) AS has_company
  FROM refs r
  LEFT JOIN pg_catalog.pg_namespace n ON n.nspname = r.schema_name
  LEFT JOIN pg_catalog.pg_class c
    ON c.relnamespace = n.oid
   AND c.relname = r.table_name
   AND c.relkind IN ('r', 'p')
  LEFT JOIN pg_catalog.pg_attribute a
    ON a.attrelid = c.oid
   AND a.attname = r.column_name
   AND a.attnum > 0
   AND NOT a.attisdropped
),
present AS (
  SELECT k.*,
         k.column_exists AND k.can_use AND k.can_select AS countable
  FROM catalog k
)
SELECT schema_name || '.' || table_name AS tabela,
       column_name AS coluna,
       CASE WHEN countable
            THEN (xpath('/row/n/text()',
                        query_to_xml(format('SELECT count(*) AS n FROM %I.%I WHERE %I = %L::uuid%s',
                                            schema_name, table_name, column_name, :'parceiro_atual',
                                            CASE WHEN has_company
                                                 THEN format(' AND company_id = %L::uuid', :'company_id')
                                                 ELSE '' END),
                                     false, true, '')))[1]::text::bigint END AS linhas,
       CASE WHEN NOT schema_exists THEN 'esquema não existe neste banco'
            WHEN NOT table_exists THEN 'tabela não existe neste banco'
            WHEN NOT column_exists THEN 'coluna não existe neste banco'
            WHEN NOT can_use THEN 'sem permissão de uso do esquema'
            WHEN NOT can_select THEN 'sem permissão de leitura'
            WHEN NOT has_company THEN 'tabela sem company_id: pelo id do parceiro, que é desta companhia'
            ELSE '' END AS observacao
FROM present
ORDER BY linhas DESC NULLS LAST, tabela, coluna;
\echo 'Referências em histórico/auditoria (por exemplo, audit e eventos) não são contadas.'
\else
\echo 'O título não tem parceiro.'
\endif

ROLLBACK;
