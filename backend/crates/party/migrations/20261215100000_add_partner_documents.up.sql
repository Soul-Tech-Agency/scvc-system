SET LOCAL lock_timeout = '5s';

ALTER TABLE party.partners ADD COLUMN document_root VARCHAR(14);
ALTER TABLE party.partners ADD COLUMN merged_into_partner_id UUID;

ALTER TABLE party.partners
  ADD CONSTRAINT partners_merged_into_fkey FOREIGN KEY (company_id, merged_into_partner_id)
  REFERENCES party.partners (company_id, id) NOT VALID;

ALTER TABLE party.partners
  ADD CONSTRAINT partners_merged_into_check
  CHECK (merged_into_partner_id IS NULL OR (merged_into_partner_id <> id AND deleted_at IS NOT NULL)) NOT VALID;

LOCK TABLE party.partner_addresses IN SHARE MODE;

CREATE TABLE party.partner_documents (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  partner_id         UUID NOT NULL,
  unit_name          TEXT,
  document           VARCHAR(14) NOT NULL,
  state_registration TEXT,
  created_at         TIMESTAMPTZ NOT NULL,
  removed_at         TIMESTAMPTZ,
  version            BIGINT NOT NULL DEFAULT 0,
  CONSTRAINT partner_documents_partner_fk FOREIGN KEY (company_id, partner_id)
    REFERENCES party.partners (company_id, id),
  CONSTRAINT partner_documents_id_company_key UNIQUE (id, company_id),
  CONSTRAINT partner_documents_document_check CHECK (document <> ''),
  CONSTRAINT partner_documents_unit_name_check CHECK (unit_name IS NULL OR length(unit_name) BETWEEN 1 AND 200),
  CONSTRAINT partner_documents_ie_check
    CHECK (state_registration IS NULL OR state_registration = 'ISENTO' OR state_registration ~ '^[0-9]{1,14}$')
);

CREATE UNIQUE INDEX partner_documents_cnpj_key ON party.partner_documents (company_id, document)
  WHERE removed_at IS NULL AND length(document) = 14;
CREATE UNIQUE INDEX partner_documents_cpf_ie_key
  ON party.partner_documents (company_id, document, COALESCE(NULLIF(state_registration, 'ISENTO'), ''))
  WHERE removed_at IS NULL AND length(document) = 11;
CREATE INDEX partner_documents_cpf_idx ON party.partner_documents (company_id, document)
  WHERE removed_at IS NULL AND length(document) = 11;
CREATE INDEX partner_documents_partner_idx ON party.partner_documents (company_id, partner_id);
CREATE INDEX partners_document_root_idx ON party.partners (company_id, document_root)
  WHERE document_root IS NOT NULL;
CREATE INDEX partners_merged_into_idx ON party.partners (company_id, merged_into_partner_id)
  WHERE merged_into_partner_id IS NOT NULL;

CREATE TABLE party.partner_document_addresses (
  document_id UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  street      TEXT NOT NULL,
  number      TEXT NOT NULL,
  complement  TEXT,
  district    TEXT NOT NULL,
  city        TEXT NOT NULL,
  city_code   VARCHAR(7) NOT NULL,
  state       VARCHAR(2) NOT NULL,
  zip         VARCHAR(8) NOT NULL,
  CONSTRAINT partner_document_addresses_document_fk FOREIGN KEY (document_id, company_id)
    REFERENCES party.partner_documents (id, company_id) ON DELETE CASCADE
);

DO $$
DECLARE
  bad_documents BIGINT;
  bad_registrations BIGINT;
  without_kind BIGINT;
  partners_with_document BIGINT;
  documents_count BIGINT;
  documents_missing BIGINT;
  documents_extra BIGINT;
  bad_roots BIGINT;
  addresses_expected BIGINT;
  addresses_count BIGINT;
  addresses_missing BIGINT;
  addresses_extra BIGINT;
BEGIN
  SELECT count(*) INTO bad_documents
  FROM party.partners
  WHERE document IS NOT NULL AND length(document) NOT IN (11, 14);
  IF bad_documents > 0 THEN
    RAISE EXCEPTION 'party.partners has % documents that are neither a CPF nor a CNPJ', bad_documents;
  END IF;

  SELECT count(*) INTO bad_registrations
  FROM party.partners
  WHERE document IS NOT NULL
    AND state_registration IS NOT NULL
    AND state_registration <> 'ISENTO'
    AND state_registration !~ '^[0-9]{1,14}$';
  IF bad_registrations > 0 THEN
    RAISE EXCEPTION 'party.partners has % state registrations that are not 1 to 14 digits or ISENTO', bad_registrations;
  END IF;

  UPDATE party.partners
  SET person_kind = COALESCE(person_kind, CASE length(document) WHEN 11 THEN 'individual' WHEN 14 THEN 'company' END),
      document_root = CASE WHEN length(document) = 14 THEN left(document, 8) ELSE document END
  WHERE document IS NOT NULL;

  INSERT INTO party.partner_documents
    (id, company_id, partner_id, unit_name, document, state_registration, created_at, removed_at, version)
  SELECT gen_random_uuid(), p.company_id, p.id, NULL, p.document, p.state_registration, p.created_at, p.deleted_at, 0
  FROM party.partners p
  WHERE p.document IS NOT NULL;

  INSERT INTO party.partner_document_addresses
    (document_id, company_id, street, number, complement, district, city, city_code, state, zip)
  SELECT d.id, d.company_id, a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
  FROM party.partner_documents d
  JOIN party.partner_addresses a ON a.partner_id = d.partner_id;

  SELECT count(*) INTO without_kind
  FROM party.partners
  WHERE document IS NOT NULL AND person_kind IS NULL;

  SELECT count(*) INTO partners_with_document FROM party.partners WHERE document IS NOT NULL;
  SELECT count(*) INTO documents_count FROM party.partner_documents;

  SELECT count(*) INTO documents_missing FROM (
    SELECT company_id, id, document, state_registration, created_at, deleted_at
    FROM party.partners WHERE document IS NOT NULL
    EXCEPT ALL
    SELECT company_id, partner_id, document, state_registration, created_at, removed_at
    FROM party.partner_documents
  ) missing;
  SELECT count(*) INTO documents_extra FROM (
    SELECT company_id, partner_id, document, state_registration, created_at, removed_at
    FROM party.partner_documents
    EXCEPT ALL
    SELECT company_id, id, document, state_registration, created_at, deleted_at
    FROM party.partners WHERE document IS NOT NULL
  ) extra;

  SELECT count(*) INTO bad_roots
  FROM party.partners
  WHERE (document IS NULL AND document_root IS NOT NULL)
     OR (document IS NOT NULL AND document_root IS DISTINCT FROM
         CASE WHEN length(document) = 14 THEN left(document, 8) ELSE document END);

  SELECT count(*) INTO addresses_expected
  FROM party.partner_addresses a
  JOIN party.partners p ON p.id = a.partner_id
  WHERE p.document IS NOT NULL;
  SELECT count(*) INTO addresses_count FROM party.partner_document_addresses;

  SELECT count(*) INTO addresses_missing FROM (
    SELECT p.company_id, p.id, a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
    FROM party.partner_addresses a
    JOIN party.partners p ON p.id = a.partner_id
    WHERE p.document IS NOT NULL
    EXCEPT ALL
    SELECT d.company_id, d.partner_id, x.street, x.number, x.complement, x.district, x.city, x.city_code, x.state, x.zip
    FROM party.partner_document_addresses x
    JOIN party.partner_documents d ON d.id = x.document_id
  ) missing;
  SELECT count(*) INTO addresses_extra FROM (
    SELECT d.company_id, d.partner_id, x.street, x.number, x.complement, x.district, x.city, x.city_code, x.state, x.zip
    FROM party.partner_document_addresses x
    JOIN party.partner_documents d ON d.id = x.document_id
    EXCEPT ALL
    SELECT p.company_id, p.id, a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
    FROM party.partner_addresses a
    JOIN party.partners p ON p.id = a.partner_id
    WHERE p.document IS NOT NULL
  ) extra;

  IF without_kind > 0
     OR documents_count <> partners_with_document
     OR documents_missing > 0
     OR documents_extra > 0
     OR bad_roots > 0
     OR addresses_count <> addresses_expected
     OR addresses_missing > 0
     OR addresses_extra > 0 THEN
    RAISE EXCEPTION 'party.partner_documents fill check failed: % without person_kind, % partners with a document, % documents, % missing, % extra, % bad roots, % addresses expected, % addresses, % missing, % extra',
      without_kind, partners_with_document, documents_count, documents_missing, documents_extra, bad_roots,
      addresses_expected, addresses_count, addresses_missing, addresses_extra;
  END IF;
END $$;
