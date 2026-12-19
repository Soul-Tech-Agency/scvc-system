-- Partner documents pre-check (#139, 3-A1): counts the partners that would make the migration
-- backend/crates/party/migrations/20261215100000_add_partner_documents.up.sql stop, before it runs.
-- It replicates the migration's own RAISE conditions, over every partner, removed ones included
-- (deleted_at not null), because the migration copies them all:
--   A  document is not NULL and its length is not 11 (CPF) or 14 (CNPJ);
--   B  document is not NULL, state_registration is not NULL, not 'ISENTO' and not 1 to 14 digits.
-- The migration's fill check (the second RAISE) cannot fail when A and B are zero: person_kind is
-- filled from the document length, the copies come from the same rows, and the existing unique
-- index partners_company_document_key already keeps active documents unique per company, as the
-- new partner_documents unique indexes require; partner_addresses has the same columns and
-- nullability as partner_document_addresses and one row per partner. So A = 0 and B = 0 means the
-- migration's data conditions pass.
-- It also counts, without blocking: partners with a document and NULL person_kind (the migration
-- fills them from the length), 1-digit state registrations (accepted by the migration), documents
-- of a valid length with a character that is not a digit (accepted by the migration), and the
-- partners per company.
--
-- How to run (psql 12 or later), with a read-only role that can read party.partners. Keep the
-- password off the command line: ~/.pgpass (mode 0600), PGPASSWORD in the environment, or a
-- service entry (service=<name> in ~/.pg_service.conf).
--   psql -X -v ON_ERROR_STOP=1 -f docs/ops/checks/partner-documents-precheck.sql "service=<name>"
-- No variables.
--
-- The output has counts only, per company_id, reason and active/removed: no document (CPF/CNPJ),
-- state registration, name, phone or address is ever printed.
--
-- Read-only: one BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY (every section reads
-- the same snapshot), closed by ROLLBACK. No CREATE, no temp table, no write. The script sets, for
-- its transaction only, statement_timeout = '60s', lock_timeout = '2s' and TimeZone = 'UTC'.
--
-- Sections, in order:
--   1  Execução: run time, database, total partners.
--   2  Veredito: the blocking counts over all partners, and whether the migration would stop.
--   3  Bloqueios por companhia e motivo, split into active and removed.
--   4  Tipos de inscrição estadual inválida (reason B), per company: lowercase or spaced "isento",
--      empty, punctuation or letters, more than 14 digits.
--   5  Parceiros por companhia: totals, active/removed, with and without document, CPF/CNPJ,
--      NULL person_kind to be filled, 1-digit state registrations, non-digit documents.

\set ON_ERROR_STOP on
\set QUIET on
\pset footer off
\pset pager off
\pset null ''

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '2s';
SET LOCAL TimeZone = 'UTC';
SET LOCAL idle_in_transaction_session_timeout = '600s';

\echo ''
\echo '== 1. Execução =='
SELECT now() AS executado_em,
       current_database() AS banco,
       (SELECT count(*) FROM party.partners) AS parceiros_total;

\echo ''
\echo '== 2. Veredito (todos os parceiros, inclusive removidos) =='
WITH r AS (
  SELECT count(*) FILTER (WHERE document IS NOT NULL AND length(document) NOT IN (11, 14)) AS a_documento_tamanho,
         count(*) FILTER (WHERE document IS NOT NULL
                            AND state_registration IS NOT NULL
                            AND state_registration <> 'ISENTO'
                            AND state_registration !~ '^[0-9]{1,14}$') AS b_inscricao_estadual
  FROM party.partners
)
SELECT a_documento_tamanho,
       b_inscricao_estadual,
       CASE WHEN a_documento_tamanho = 0 AND b_inscricao_estadual = 0
            THEN 'a migração passa'
            ELSE 'a migração PARA' END AS veredito
FROM r;

\echo ''
\echo '== 3. Bloqueios por companhia e motivo =='
WITH bad AS (
  SELECT company_id,
         deleted_at IS NOT NULL AS removido,
         'A documento com tamanho diferente de 11 e 14' AS motivo
  FROM party.partners
  WHERE document IS NOT NULL AND length(document) NOT IN (11, 14)
  UNION ALL
  SELECT company_id,
         deleted_at IS NOT NULL,
         'B inscrição estadual não é 1 a 14 dígitos nem ISENTO'
  FROM party.partners
  WHERE document IS NOT NULL
    AND state_registration IS NOT NULL
    AND state_registration <> 'ISENTO'
    AND state_registration !~ '^[0-9]{1,14}$'
)
SELECT company_id,
       motivo,
       count(*) FILTER (WHERE NOT removido) AS ativos,
       count(*) FILTER (WHERE removido) AS removidos,
       count(*) AS total
FROM bad
GROUP BY company_id, motivo
UNION ALL
SELECT NULL, 'TOTAL',
       count(*) FILTER (WHERE NOT removido),
       count(*) FILTER (WHERE removido),
       count(*)
FROM bad
ORDER BY 1 NULLS LAST, 2;

\echo ''
\echo '== 4. Tipos de inscrição estadual inválida (motivo B) =='
WITH b AS (
  SELECT company_id,
         deleted_at IS NOT NULL AS removido,
         CASE
           WHEN upper(btrim(state_registration)) = 'ISENTO' THEN 'isento escrito diferente (minúsculas ou espaços)'
           WHEN btrim(state_registration) = '' THEN 'vazia ou só espaços'
           WHEN state_registration ~ '^[0-9]+$' THEN 'mais de 14 dígitos'
           WHEN regexp_replace(state_registration, '[^0-9]', '', 'g') ~ '^[0-9]{1,14}$'
             THEN 'dígitos com pontuação, espaços ou letras'
           ELSE 'outro formato'
         END AS tipo
  FROM party.partners
  WHERE document IS NOT NULL
    AND state_registration IS NOT NULL
    AND state_registration <> 'ISENTO'
    AND state_registration !~ '^[0-9]{1,14}$'
)
SELECT company_id,
       tipo,
       count(*) FILTER (WHERE NOT removido) AS ativos,
       count(*) FILTER (WHERE removido) AS removidos,
       count(*) AS total
FROM b
GROUP BY company_id, tipo
ORDER BY company_id, tipo;

\echo ''
\echo '== 5. Parceiros por companhia =='
SELECT company_id,
       count(*) AS parceiros,
       count(*) FILTER (WHERE deleted_at IS NULL) AS ativos,
       count(*) FILTER (WHERE deleted_at IS NOT NULL) AS removidos,
       count(*) FILTER (WHERE document IS NOT NULL) AS com_documento,
       count(*) FILTER (WHERE document IS NULL) AS sem_documento,
       count(*) FILTER (WHERE length(document) = 11) AS cpf,
       count(*) FILTER (WHERE length(document) = 14) AS cnpj,
       count(*) FILTER (WHERE document IS NOT NULL AND person_kind IS NULL AND deleted_at IS NULL)
         AS tipo_pessoa_vazio_sera_preenchido_ativos,
       count(*) FILTER (WHERE document IS NOT NULL AND person_kind IS NULL AND deleted_at IS NOT NULL)
         AS tipo_pessoa_vazio_sera_preenchido_removidos,
       count(*) FILTER (WHERE document IS NOT NULL AND state_registration ~ '^[0-9]$' AND deleted_at IS NULL)
         AS ie_de_1_digito_ativos,
       count(*) FILTER (WHERE document IS NOT NULL AND state_registration ~ '^[0-9]$' AND deleted_at IS NOT NULL)
         AS ie_de_1_digito_removidos,
       count(*) FILTER (WHERE length(document) IN (11, 14) AND document !~ '^[0-9]+$')
         AS documento_com_nao_digito
FROM party.partners
GROUP BY ROLLUP (company_id)
ORDER BY company_id NULLS LAST;
\echo 'A última linha (company_id vazio) é o total. tipo_pessoa_vazio_sera_preenchido: a migração preenche pelo tamanho do documento (11 = pessoa física, 14 = pessoa jurídica). ie_de_1_digito e documento_com_nao_digito não param a migração: são copiados como estão.'

ROLLBACK;
