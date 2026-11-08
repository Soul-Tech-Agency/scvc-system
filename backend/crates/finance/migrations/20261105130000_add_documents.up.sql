-- ADR 0016 (document attachments), slices S1 + S2, with Amendment 3 (database rules),
-- Amendment 5 (signature, signed digest) and Amendment 6 (alphanumeric CNPJ in access keys).
-- Purely additive: new tables and views, one nullable column on contract_attachments, one
-- defaulted column on categories, one partial index on settlements, and the company-scoped
-- unique keys on titles and settlements.
SET LOCAL lock_timeout = '5s';

-- M3: company-scoped composite FK targets. Both are supersets of the primary key, so they
-- cannot reject an existing row; the production-data DO-block proof is trivially satisfied.
ALTER TABLE finance.titles ADD CONSTRAINT titles_id_company_key UNIQUE (id, company_id);
ALTER TABLE finance.settlements ADD CONSTRAINT settlements_id_company_key UNIQUE (id, company_id);

-- Decision 9: the payroll-category flag (metadata only in PG16). L8: only expense categories.
ALTER TABLE finance.categories ADD COLUMN is_payroll BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE finance.categories
  ADD CONSTRAINT categories_payroll_kind_check CHECK (NOT is_payroll OR kind = 'expense');

-- Decision 3 (speed): the active payments of a title. settlements is not on the large-tables
-- list, so a plain CREATE INDEX within lock_timeout is right (L8).
CREATE INDEX settlements_active_payment_idx ON finance.settlements (title_id)
  WHERE deleted_at IS NULL AND kind = 'payment';

-- Decision 14 / L11: the original file name of new contract attachments, no backfill.
ALTER TABLE finance.contract_attachments ADD COLUMN original_name TEXT;
ALTER TABLE finance.contract_attachments
  ADD CONSTRAINT contract_attachments_original_name_check
    CHECK (original_name IS NULL OR char_length(original_name) BETWEEN 1 AND 255),
  ADD CONSTRAINT contract_attachments_removed_name_check
    CHECK (removed_at IS NULL OR original_name IS NULL);

CREATE TABLE finance.documents (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  doc_type    TEXT NOT NULL CHECK (doc_type IN (
                'nota_fiscal', 'boleto', 'cupom', 'contrato', 'pedido', 'comprovante', 'recibo', 'outro')),
  description TEXT CHECK (description IS NULL OR char_length(description) BETWEEN 1 AND 200),
  -- AC-53: searchable like original_name, normalized by the app (L1).
  description_search TEXT,
  version     BIGINT NOT NULL DEFAULT 0,
  -- DBA N-M1 / review S-3: set by the hard title purge before it deletes the link rows, so
  -- the sticky restriction (M7) and the retention floor (L5) survive them. Never cleared.
  restricted_sticky BOOLEAN NOT NULL DEFAULT false,
  detached_at TIMESTAMPTZ,
  created_by  UUID NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  updated_at  TIMESTAMPTZ NOT NULL,
  purged_at   TIMESTAMPTZ,
  CONSTRAINT documents_id_company_key UNIQUE (id, company_id),
  CONSTRAINT documents_id_company_type_key UNIQUE (id, company_id, doc_type),
  CONSTRAINT documents_description_type_check
    CHECK (description IS NULL OR doc_type IN ('contrato', 'pedido', 'outro')),
  CONSTRAINT documents_purged_description_check CHECK (purged_at IS NULL OR description IS NULL),
  CONSTRAINT documents_description_search_check
    CHECK ((description IS NULL) = (description_search IS NULL))
);

-- The sticky branch of restricted_documents, for a company-wide set (recheck L-B).
CREATE INDEX documents_restricted_sticky_idx ON finance.documents (company_id, id)
  WHERE restricted_sticky;

CREATE INDEX documents_company_created_idx
  ON finance.documents (company_id, created_at DESC, id DESC);

CREATE TABLE finance.document_versions (
  id                   UUID PRIMARY KEY,
  company_id           UUID NOT NULL,
  document_id          UUID NOT NULL,
  number               SMALLINT NOT NULL CHECK (number > 0),
  media                TEXT NOT NULL CHECK (media IN ('photo', 'pdf', 'xml')),
  content_type         TEXT NOT NULL,
  size_bytes           BIGINT NOT NULL CHECK (size_bytes > 0),
  sha256               TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  uploaded_by          UUID NOT NULL,
  uploaded_at          TIMESTAMPTZ NOT NULL,
  original_name        TEXT CHECK (original_name IS NULL OR char_length(original_name) BETWEEN 1 AND 255),
  original_name_search TEXT,
  captured_at          TIMESTAMPTZ,
  superseded_by        UUID,
  superseded_at        TIMESTAMPTZ,
  purged_at            TIMESTAMPTZ,
  objects_deleted_at   TIMESTAMPTZ,
  CONSTRAINT document_versions_document_fkey
    FOREIGN KEY (document_id, company_id) REFERENCES finance.documents (id, company_id),
  CONSTRAINT document_versions_document_number_key UNIQUE (document_id, number),
  -- DBA L-7: a version is superseded only by a version of the same document.
  CONSTRAINT document_versions_id_document_key UNIQUE (id, document_id),
  CONSTRAINT document_versions_superseded_fkey FOREIGN KEY (superseded_by, document_id)
    REFERENCES finance.document_versions (id, document_id) DEFERRABLE INITIALLY DEFERRED,
  CONSTRAINT document_versions_type_check CHECK (
    (media = 'photo' AND content_type IN ('image/jpeg', 'image/png'))
    OR (media = 'pdf' AND content_type = 'application/pdf')
    OR (media = 'xml' AND content_type = 'application/xml')
  ),
  CONSTRAINT document_versions_name_search_check
    CHECK ((original_name IS NULL) = (original_name_search IS NULL)),
  CONSTRAINT document_versions_captured_media_check CHECK (captured_at IS NULL OR media = 'photo'),
  CONSTRAINT document_versions_captured_floor_check
    CHECK (captured_at IS NULL OR captured_at >= '2000-01-01T00:00:00Z'),
  CONSTRAINT document_versions_purged_name_check
    CHECK (purged_at IS NULL OR (original_name IS NULL AND original_name_search IS NULL)),
  CONSTRAINT document_versions_superseded_check
    CHECK ((superseded_by IS NULL) = (superseded_at IS NULL)),
  CONSTRAINT document_versions_objects_check CHECK (objects_deleted_at IS NULL OR purged_at IS NOT NULL)
);

CREATE UNIQUE INDEX document_versions_current_key ON finance.document_versions (document_id)
  WHERE superseded_at IS NULL;
CREATE INDEX document_versions_sha256_idx ON finance.document_versions (company_id, sha256)
  WHERE superseded_at IS NULL AND purged_at IS NULL;
CREATE INDEX document_versions_superseded_by_idx ON finance.document_versions (superseded_by);
CREATE INDEX document_versions_objects_pending_idx ON finance.document_versions (id)
  WHERE purged_at IS NOT NULL AND objects_deleted_at IS NULL;

CREATE TABLE finance.document_links (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  document_id   UUID NOT NULL,
  doc_type      TEXT NOT NULL,
  target        TEXT NOT NULL CHECK (target IN ('title', 'settlement')),
  title_id      UUID,
  settlement_id UUID,
  linked_by     UUID NOT NULL,
  linked_at     TIMESTAMPTZ NOT NULL,
  unlinked_by   UUID,
  unlinked_at   TIMESTAMPTZ,
  -- M1: NO ACTION, never CASCADE: every link deletion is an explicit, audited statement.
  CONSTRAINT document_links_document_fkey FOREIGN KEY (document_id, company_id, doc_type)
    REFERENCES finance.documents (id, company_id, doc_type),
  CONSTRAINT document_links_title_fkey FOREIGN KEY (title_id, company_id)
    REFERENCES finance.titles (id, company_id),
  CONSTRAINT document_links_settlement_fkey FOREIGN KEY (settlement_id, company_id)
    REFERENCES finance.settlements (id, company_id),
  CONSTRAINT document_links_target_shape_check CHECK (
    (target = 'title' AND title_id IS NOT NULL AND settlement_id IS NULL)
    OR (target = 'settlement' AND settlement_id IS NOT NULL AND title_id IS NULL)
  ),
  CONSTRAINT document_links_type_target_check CHECK (
    (target = 'title' AND doc_type IN ('nota_fiscal', 'boleto', 'cupom', 'contrato', 'pedido', 'outro'))
    OR (target = 'settlement' AND doc_type IN ('comprovante', 'recibo', 'outro'))
  ),
  CONSTRAINT document_links_unlink_check CHECK ((unlinked_by IS NULL) = (unlinked_at IS NULL))
);

-- M1: plain indexes for the FK checks (a partial index cannot serve them).
CREATE INDEX document_links_title_idx ON finance.document_links (title_id);
CREATE INDEX document_links_settlement_idx ON finance.document_links (settlement_id);
CREATE INDEX document_links_document_idx ON finance.document_links (document_id, company_id, doc_type);
-- M4: company-scoped probes for the set-shaped indicator views (the company qual reaches
-- the anti-join's inner side), so the list filters never scan every company's links.
CREATE INDEX document_links_company_settlement_idx
  ON finance.document_links (company_id, settlement_id, doc_type)
  WHERE unlinked_at IS NULL AND settlement_id IS NOT NULL;
CREATE INDEX document_links_company_title_idx
  ON finance.document_links (company_id, title_id, doc_type)
  WHERE unlinked_at IS NULL AND title_id IS NOT NULL;
-- M1: hot-path partial indexes, covering the type.
CREATE INDEX document_links_live_title_idx ON finance.document_links (title_id, doc_type)
  WHERE unlinked_at IS NULL AND title_id IS NOT NULL;
CREATE INDEX document_links_live_settlement_idx ON finance.document_links (settlement_id, doc_type)
  WHERE unlinked_at IS NULL AND settlement_id IS NOT NULL;
-- Decision 2: one live link per document and target.
CREATE UNIQUE INDEX document_links_live_title_key ON finance.document_links (document_id, title_id)
  WHERE unlinked_at IS NULL AND title_id IS NOT NULL;
CREATE UNIQUE INDEX document_links_live_settlement_key
  ON finance.document_links (document_id, settlement_id)
  WHERE unlinked_at IS NULL AND settlement_id IS NOT NULL;

CREATE TABLE finance.document_invoices (
  document_id        UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  doc_type           TEXT NOT NULL CHECK (doc_type = 'nota_fiscal'),
  source             TEXT NOT NULL CHECK (source IN ('manual', 'xml', 'digitable_line', 'extracted')),
  confirmed_by       UUID,
  confirmed_at       TIMESTAMPTZ,
  -- Amendment 6 (NT Conjunta 2025.001): the issuer's CNPJ root may hold letters.
  access_key         TEXT CHECK (access_key ~ '^[0-9]{6}[0-9A-Z]{12}[0-9]{26}$'),
  number             TEXT,
  series             TEXT,
  issuer_document    TEXT,
  issuer_name        TEXT,
  recipient_document TEXT,
  issued_on          DATE,
  total              BIGINT CHECK (total >= 0),
  fiscal_invoice_id  UUID,
  -- ADR 0018 Erratum 3: valid_legacy_chain (old Raiz v1 notes, opt-in) counts as verified.
  signature          TEXT CHECK (signature IN ('valid', 'valid_legacy_chain', 'valid_unchained', 'invalid', 'absent')),
  -- The stored form of the kernel's ContentDigest (S0b delta 5): the algorithm, then the
  -- canonical base64 of a digest of that algorithm's length (the last character before the
  -- padding carries two zero bits).
  content_digest     TEXT CHECK (content_digest ~ '^(sha1:[A-Za-z0-9+/]{26}[AEIMQUYcgkosw048]=|sha256:[A-Za-z0-9+/]{42}[AEIMQUYcgkosw048]=)$'),
  CONSTRAINT document_invoices_document_fkey FOREIGN KEY (document_id, company_id, doc_type)
    REFERENCES finance.documents (id, company_id, doc_type),
  CONSTRAINT document_invoices_confirmed_check CHECK ((confirmed_by IS NULL) = (confirmed_at IS NULL)),
  CONSTRAINT document_invoices_signature_source_check CHECK ((signature IS NULL) = (source <> 'xml')),
  CONSTRAINT document_invoices_digest_check CHECK (content_digest IS NULL OR source = 'xml')
);

-- Decision 6: finance keeps one nota fiscal document per key (the satellite goes at purge).
CREATE UNIQUE INDEX document_invoices_access_key ON finance.document_invoices (company_id, access_key)
  WHERE access_key IS NOT NULL;
CREATE INDEX document_invoices_issuer_idx
  ON finance.document_invoices (company_id, issuer_document, issued_on);

CREATE TABLE finance.document_boletos (
  document_id          UUID PRIMARY KEY,
  company_id           UUID NOT NULL,
  doc_type             TEXT NOT NULL CHECK (doc_type = 'boleto'),
  source               TEXT NOT NULL CHECK (source IN ('manual', 'xml', 'digitable_line', 'extracted')),
  confirmed_by         UUID,
  confirmed_at         TIMESTAMPTZ,
  digitable_line       TEXT CHECK (digitable_line ~ '^[0-9]{47}$' OR digitable_line ~ '^8[0-9]{47}$'),
  due_on               DATE,
  amount               BIGINT CHECK (amount >= 0),
  beneficiary_name     TEXT,
  beneficiary_document TEXT,
  CONSTRAINT document_boletos_document_fkey FOREIGN KEY (document_id, company_id, doc_type)
    REFERENCES finance.documents (id, company_id, doc_type),
  CONSTRAINT document_boletos_confirmed_check CHECK ((confirmed_by IS NULL) = (confirmed_at IS NULL)),
  CONSTRAINT document_boletos_line_source_check
    CHECK (source <> 'digitable_line' OR digitable_line IS NOT NULL)
);

CREATE TABLE finance.document_payment_proofs (
  document_id    UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  doc_type       TEXT NOT NULL CHECK (doc_type IN ('comprovante', 'recibo')),
  source         TEXT NOT NULL CHECK (source IN ('manual', 'xml', 'digitable_line', 'extracted')),
  confirmed_by   UUID,
  confirmed_at   TIMESTAMPTZ,
  paid_on        DATE,
  amount         BIGINT CHECK (amount > 0),
  bank           TEXT,
  transaction_id TEXT CHECK (transaction_id ~ '^[A-Z0-9]{1,64}$'),
  CONSTRAINT document_payment_proofs_document_fkey FOREIGN KEY (document_id, company_id, doc_type)
    REFERENCES finance.documents (id, company_id, doc_type),
  CONSTRAINT document_payment_proofs_confirmed_check
    CHECK ((confirmed_by IS NULL) = (confirmed_at IS NULL))
);

CREATE INDEX document_payment_proofs_transaction_idx
  ON finance.document_payment_proofs (company_id, transaction_id)
  WHERE transaction_id IS NOT NULL;

CREATE TABLE finance.document_receipts (
  document_id            UUID PRIMARY KEY,
  company_id             UUID NOT NULL,
  doc_type               TEXT NOT NULL CHECK (doc_type = 'cupom'),
  source                 TEXT NOT NULL CHECK (source IN ('manual', 'xml', 'digitable_line', 'extracted')),
  confirmed_by           UUID,
  confirmed_at           TIMESTAMPTZ,
  issued_on              DATE,
  amount                 BIGINT CHECK (amount >= 0),
  establishment_name     TEXT,
  establishment_document TEXT,
  nfce_access_key        TEXT CHECK (nfce_access_key ~ '^[0-9]{6}[0-9A-Z]{12}[0-9]{26}$'),
  CONSTRAINT document_receipts_document_fkey FOREIGN KEY (document_id, company_id, doc_type)
    REFERENCES finance.documents (id, company_id, doc_type),
  CONSTRAINT document_receipts_confirmed_check CHECK ((confirmed_by IS NULL) = (confirmed_at IS NULL))
);

-- Decision 6 / M5: the projection of fiscal's notes, fed by FiscalNoteChanged. No UNIQUE on
-- the key (events of two invoices may arrive out of order); no FK (a replicated fact).
CREATE TABLE finance.fiscal_notes (
  invoice_id     UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  access_key     TEXT,
  direction      TEXT NOT NULL CHECK (direction IN ('issued', 'received')),
  status         TEXT NOT NULL CHECK (status IN ('active', 'inactive')),
  operation      TEXT CHECK (operation IN ('sale', 'purchase', 'freight', 'input_purchase')),
  operation_id   UUID,
  title_id       UUID,
  source_version BIGINT NOT NULL,
  updated_at     TIMESTAMPTZ NOT NULL,
  CONSTRAINT fiscal_notes_operation_pair_check CHECK ((operation IS NULL) = (operation_id IS NULL)),
  CONSTRAINT fiscal_notes_operation_or_title_check
    CHECK (NOT (operation IS NOT NULL AND title_id IS NOT NULL))
);

CREATE INDEX fiscal_notes_operation_idx ON finance.fiscal_notes (company_id, operation, operation_id)
  WHERE status = 'active';
CREATE INDEX fiscal_notes_title_idx ON finance.fiscal_notes (company_id, title_id)
  WHERE status = 'active' AND title_id IS NOT NULL;
CREATE INDEX fiscal_notes_access_key_idx ON finance.fiscal_notes (company_id, access_key)
  WHERE status = 'active' AND access_key IS NOT NULL;

-- API sketch "Idempotency-Key" / L10: no FK to documents; first in the company purge.
-- ADR 0018 G-7: an integration key also calls POST /documents; its id may equal a user's.
CREATE TABLE finance.document_idempotency (
  company_id   UUID NOT NULL,
  caller_kind  TEXT NOT NULL CHECK (caller_kind IN ('user', 'integration')),
  caller_id    UUID NOT NULL,
  key          UUID NOT NULL,
  request_hash TEXT NOT NULL CHECK (request_hash ~ '^[0-9a-f]{64}$'),
  document_id  UUID NOT NULL,
  version_id   UUID NOT NULL,
  created_at   TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (company_id, caller_kind, caller_id, key)
);

CREATE INDEX document_idempotency_created_idx ON finance.document_idempotency (created_at);

-- Decision 9: the single SQL definition of a payroll title (Title::is_payroll in the domain).
CREATE VIEW finance.payroll_titles AS
SELECT t.company_id, t.id AS title_id
FROM finance.titles t
JOIN finance.categories c ON c.id = t.category_id
WHERE t.origin = 'employee_payment' OR c.is_payroll;

-- H1: a visible link drives the UI, "last link", retention and purge eligibility, and the limit.
-- A reversed settlement stays visible. owner_title_id is the title, direct or the settlement's.
CREATE VIEW finance.document_visible_links AS
SELECT l.id, l.company_id, l.document_id, l.doc_type, l.target, l.title_id, l.settlement_id,
       t.id AS owner_title_id,
       s.deleted_at IS NOT NULL AS settlement_reversed,
       s.kind AS settlement_kind,
       l.linked_by, l.linked_at
FROM finance.document_links l
JOIN finance.documents d ON d.id = l.document_id AND d.company_id = l.company_id
LEFT JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
JOIN finance.titles t ON t.id = COALESCE(l.title_id, s.title_id) AND t.company_id = l.company_id
WHERE l.unlinked_at IS NULL AND d.purged_at IS NULL AND t.deleted_at IS NULL;

-- H1: a counting link drives the indicators: a visible title link, or a visible link to an
-- active payment (reversed settlements and barter offsets never count).
CREATE VIEW finance.document_counting_links AS
SELECT v.*
FROM finance.document_visible_links v
WHERE v.target = 'title' OR (NOT v.settlement_reversed AND v.settlement_kind = 'payment');

-- M7: restriction is sticky over every link row ever made (unlinked_at ignored, reversed and
-- removed targets included). Only the owner's is_payroll toggle declassifies, retroactively.
CREATE VIEW finance.restricted_documents AS
SELECT DISTINCT l.company_id, l.document_id
FROM finance.document_links l
LEFT JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
JOIN finance.payroll_titles p
  ON p.title_id = COALESCE(l.title_id, s.title_id) AND p.company_id = l.company_id
UNION
SELECT d.company_id, d.id AS document_id
FROM finance.documents d
WHERE d.restricted_sticky;

-- M4: set-shaped. A receipt's effective total over its counting links to active payments.
CREATE VIEW finance.payment_proof_balances AS
SELECT l.company_id, l.document_id,
       SUM(s.amount + s.interest - s.discount)::bigint AS linked_net_total,
       count(*) AS active_settlements
FROM finance.document_links l
JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
WHERE l.unlinked_at IS NULL AND l.doc_type IN ('comprovante', 'recibo')
  AND s.deleted_at IS NULL AND s.kind = 'payment'
GROUP BY l.company_id, l.document_id;

-- "sem comprovante": an active payment of the title has no counting comprovante/recibo.
-- Consumers already restrict to titles not removed (a title with active payments cannot be).
-- DISTINCT is deliberate here and in titles_receipt_mismatch: it stops the planner flattening a
-- consumer's `IN` into a nested-loop semi join, which under a generic plan probes the view once
-- per title of the company (2 to 3x slower, see the M4 EXPLAIN test).
CREATE VIEW finance.titles_missing_receipt AS
SELECT DISTINCT s.company_id, s.title_id
FROM finance.settlements s
WHERE s.deleted_at IS NULL AND s.kind = 'payment'
  AND NOT EXISTS (
    SELECT 1 FROM finance.document_links l
    JOIN finance.documents d ON d.id = l.document_id AND d.company_id = l.company_id
    WHERE l.company_id = s.company_id AND l.settlement_id = s.id AND l.unlinked_at IS NULL
      AND l.doc_type IN ('comprovante', 'recibo') AND d.purged_at IS NULL
  );

-- "sem nota fiscal" (user Q-5): no counting nota fiscal link, no active fiscal note for the
-- operation, none linked to the title. Written as separate NOT EXISTS (M4). ADR 0018's finance
-- M2 migration adds `AND t.fiscal_invoice_id IS NULL` (plus its third NOT EXISTS) with
-- CREATE OR REPLACE VIEW when it adds titles.fiscal_invoice_id (Amendment 4).
CREATE VIEW finance.titles_missing_invoice AS
SELECT t.company_id, t.id AS title_id
FROM finance.titles t
WHERE t.deleted_at IS NULL
  AND NOT EXISTS (
    SELECT 1 FROM finance.document_links l
    JOIN finance.documents d ON d.id = l.document_id AND d.company_id = l.company_id
    WHERE l.company_id = t.company_id AND l.title_id = t.id AND l.unlinked_at IS NULL
      AND l.doc_type = 'nota_fiscal' AND d.purged_at IS NULL
  )
  AND NOT EXISTS (
    SELECT 1 FROM finance.fiscal_notes fn
    WHERE fn.company_id = t.company_id AND fn.status = 'active'
      AND fn.operation = t.origin AND fn.operation_id = t.origin_id
  )
  AND NOT EXISTS (
    SELECT 1 FROM finance.fiscal_notes fn
    WHERE fn.company_id = t.company_id AND fn.status = 'active' AND fn.title_id = t.id
  );

-- "com divergência": a receipt linked to an active payment of the title whose amount differs
-- from the effective total of its active payments (the same sum as payment_proof_balances).
CREATE VIEW finance.titles_receipt_mismatch AS
SELECT DISTINCT s.company_id, s.title_id
FROM finance.settlements s
JOIN finance.document_links l
  ON l.settlement_id = s.id AND l.company_id = s.company_id AND l.unlinked_at IS NULL
 AND l.doc_type IN ('comprovante', 'recibo')
JOIN finance.document_payment_proofs p
  ON p.document_id = l.document_id AND p.company_id = l.company_id AND p.amount IS NOT NULL
WHERE s.deleted_at IS NULL AND s.kind = 'payment'
  AND p.amount <> (
    SELECT SUM(s2.amount + s2.interest - s2.discount)::bigint
    FROM finance.document_links l2
    JOIN finance.settlements s2 ON s2.id = l2.settlement_id AND s2.company_id = l2.company_id
    WHERE l2.document_id = l.document_id AND l2.unlinked_at IS NULL
      AND s2.deleted_at IS NULL AND s2.kind = 'payment'
  );

-- Decision 4 retention / L5: the document date (fallback the upload day in Brasília) and the
-- last unlink day. The purge job compares document_date with the kernel's
-- retention::purgeable_through(today) and keeps a floor of last_unlinked_on + 30 days
-- (last_unlinked_on includes detached_at).
CREATE VIEW finance.document_retention AS
SELECT d.company_id, d.id AS document_id, d.doc_type,
       COALESCE(i.issued_on, b.due_on, p.paid_on, r.issued_on,
                (d.created_at AT TIME ZONE 'America/Sao_Paulo')::date) AS document_date,
       -- The last unlink, or the hard title purge that removed the link rows (DBA N-M1);
       -- GREATEST ignores a NULL.
       (GREATEST(
          (SELECT max(l.unlinked_at) FROM finance.document_links l WHERE l.document_id = d.id),
          d.detached_at) AT TIME ZONE 'America/Sao_Paulo')::date AS last_unlinked_on
FROM finance.documents d
LEFT JOIN finance.document_invoices i ON i.document_id = d.id
LEFT JOIN finance.document_boletos b ON b.document_id = d.id
LEFT JOIN finance.document_payment_proofs p ON p.document_id = d.id
LEFT JOIN finance.document_receipts r ON r.document_id = d.id;
