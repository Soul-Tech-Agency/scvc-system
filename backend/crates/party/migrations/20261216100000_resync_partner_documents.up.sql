SET LOCAL lock_timeout = '5s';

LOCK TABLE party.partners, party.partner_addresses, party.partner_documents, party.partner_document_addresses
  IN EXCLUSIVE MODE;

DO $$
DECLARE
  bad_documents BIGINT;
  without_kind BIGINT;
  active_missing BIGINT;
  active_extra BIGINT;
  removed_without_row BIGINT;
  addresses_missing BIGINT;
  addresses_extra BIGINT;
  bad_roots BIGINT;
BEGIN
  SELECT count(*) INTO bad_documents
  FROM party.partners
  WHERE document IS NOT NULL AND length(document) NOT IN (11, 14);
  IF bad_documents > 0 THEN
    RAISE EXCEPTION 'party.partners has % documents that are neither a CPF nor a CNPJ', bad_documents;
  END IF;

  UPDATE party.partners
  SET person_kind = CASE length(document) WHEN 11 THEN 'individual' WHEN 14 THEN 'company' END
  WHERE person_kind IS NULL AND document IS NOT NULL;

  CREATE TEMPORARY TABLE mirrored ON COMMIT DROP AS
  SELECT d.id, d.company_id, d.partner_id
  FROM party.partner_documents d
  WHERE d.removed_at IS NULL AND d.version = 0 AND d.unit_name IS NULL
    AND (SELECT count(*) FROM party.partner_documents o
         WHERE o.company_id = d.company_id AND o.partner_id = d.partner_id AND o.removed_at IS NULL) = 1;

  UPDATE party.partner_documents d
  SET removed_at = COALESCE(p.deleted_at, now()), version = d.version + 1
  FROM mirrored m, party.partners p
  WHERE d.id = m.id AND p.company_id = m.company_id AND p.id = m.partner_id
    AND (p.document IS NULL OR p.deleted_at IS NOT NULL);

  CREATE TEMPORARY TABLE changing ON COMMIT DROP AS
  SELECT d.id, p.document, p.state_registration
  FROM party.partner_documents d
  JOIN mirrored m ON m.id = d.id
  JOIN party.partners p ON p.company_id = m.company_id AND p.id = m.partner_id
  WHERE d.removed_at IS NULL
    AND p.document IS NOT NULL AND p.deleted_at IS NULL
    AND (d.document <> p.document OR d.state_registration IS DISTINCT FROM p.state_registration);

  UPDATE party.partner_documents d
  SET removed_at = now()
  FROM changing c
  WHERE d.id = c.id;

  UPDATE party.partner_documents d
  SET document = c.document, state_registration = c.state_registration, removed_at = NULL,
      version = d.version + 1
  FROM changing c
  WHERE d.id = c.id;

  INSERT INTO party.partner_documents
    (id, company_id, partner_id, unit_name, document, state_registration, created_at, removed_at, version)
  SELECT gen_random_uuid(), p.company_id, p.id, NULL, p.document, p.state_registration, p.created_at, p.deleted_at, 0
  FROM party.partners p
  WHERE p.document IS NOT NULL
    AND NOT EXISTS (
      SELECT 1 FROM party.partner_documents d
      WHERE d.company_id = p.company_id AND d.partner_id = p.id
        AND (d.removed_at IS NULL OR (p.deleted_at IS NOT NULL AND d.document = p.document)));

  DELETE FROM mirrored;
  INSERT INTO mirrored
  SELECT d.id, d.company_id, d.partner_id
  FROM party.partner_documents d
  JOIN party.partners p ON p.company_id = d.company_id AND p.id = d.partner_id
  WHERE d.removed_at IS NULL AND d.unit_name IS NULL
    AND p.deleted_at IS NULL AND p.document = d.document
    AND p.state_registration IS NOT DISTINCT FROM d.state_registration
    AND (SELECT count(*) FROM party.partner_documents o
         WHERE o.company_id = d.company_id AND o.partner_id = d.partner_id AND o.removed_at IS NULL) = 1;

  DELETE FROM party.partner_document_addresses x
  USING mirrored m
  WHERE x.document_id = m.id
    AND NOT EXISTS (
      SELECT 1 FROM party.partner_addresses a
      WHERE a.partner_id = m.partner_id
        AND a.street = x.street AND a.number = x.number
        AND a.complement IS NOT DISTINCT FROM x.complement
        AND a.district = x.district AND a.city = x.city AND a.city_code = x.city_code
        AND a.state = x.state AND a.zip = x.zip);

  INSERT INTO party.partner_document_addresses
    (document_id, company_id, street, number, complement, district, city, city_code, state, zip)
  SELECT m.id, m.company_id, a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
  FROM mirrored m
  JOIN party.partner_addresses a ON a.partner_id = m.partner_id
  WHERE NOT EXISTS (SELECT 1 FROM party.partner_document_addresses x WHERE x.document_id = m.id);

  UPDATE party.partners p
  SET document_root = r.root
  FROM (
    SELECT q.id,
      COALESCE(
        (SELECT CASE WHEN length(d.document) = 14 THEN left(d.document, 8) ELSE d.document END
         FROM party.partner_documents d
         WHERE d.company_id = q.company_id AND d.partner_id = q.id AND d.removed_at IS NULL
         LIMIT 1),
        CASE WHEN length(q.document) = 14 THEN left(q.document, 8) ELSE q.document END) AS root
    FROM party.partners q
  ) r
  WHERE r.id = p.id AND p.document_root IS DISTINCT FROM r.root;

  SELECT count(*) INTO without_kind
  FROM party.partners
  WHERE document IS NOT NULL AND person_kind IS NULL;

  SELECT count(*) INTO active_missing FROM (
    SELECT company_id, id, document, state_registration
    FROM party.partners WHERE document IS NOT NULL AND deleted_at IS NULL
    EXCEPT ALL
    SELECT company_id, partner_id, document, state_registration
    FROM party.partner_documents WHERE removed_at IS NULL
  ) missing;
  SELECT count(*) INTO active_extra FROM (
    SELECT company_id, partner_id, document, state_registration
    FROM party.partner_documents WHERE removed_at IS NULL
    EXCEPT ALL
    SELECT company_id, id, document, state_registration
    FROM party.partners WHERE document IS NOT NULL AND deleted_at IS NULL
  ) extra;

  SELECT count(*) INTO removed_without_row
  FROM party.partners p
  WHERE p.document IS NOT NULL AND p.deleted_at IS NOT NULL
    AND NOT EXISTS (
      SELECT 1 FROM party.partner_documents d
      WHERE d.company_id = p.company_id AND d.partner_id = p.id AND d.document = p.document);

  SELECT count(*) INTO addresses_missing FROM (
    SELECT p.company_id, p.id, a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
    FROM party.partner_addresses a
    JOIN party.partners p ON p.id = a.partner_id
    WHERE p.document IS NOT NULL AND p.deleted_at IS NULL
    EXCEPT ALL
    SELECT d.company_id, d.partner_id, x.street, x.number, x.complement, x.district, x.city, x.city_code, x.state, x.zip
    FROM party.partner_document_addresses x
    JOIN party.partner_documents d ON d.id = x.document_id
    WHERE d.removed_at IS NULL
  ) missing;
  SELECT count(*) INTO addresses_extra FROM (
    SELECT d.company_id, d.partner_id, x.street, x.number, x.complement, x.district, x.city, x.city_code, x.state, x.zip
    FROM party.partner_document_addresses x
    JOIN party.partner_documents d ON d.id = x.document_id
    WHERE d.removed_at IS NULL
    EXCEPT ALL
    SELECT p.company_id, p.id, a.street, a.number, a.complement, a.district, a.city, a.city_code, a.state, a.zip
    FROM party.partner_addresses a
    JOIN party.partners p ON p.id = a.partner_id
    WHERE p.document IS NOT NULL AND p.deleted_at IS NULL
  ) extra;

  SELECT count(*) INTO bad_roots
  FROM party.partners p
  WHERE p.document_root IS DISTINCT FROM COALESCE(
    (SELECT CASE WHEN length(d.document) = 14 THEN left(d.document, 8) ELSE d.document END
     FROM party.partner_documents d
     WHERE d.company_id = p.company_id AND d.partner_id = p.id AND d.removed_at IS NULL
     LIMIT 1),
    CASE WHEN length(p.document) = 14 THEN left(p.document, 8) ELSE p.document END);

  IF without_kind > 0
     OR active_missing > 0
     OR active_extra > 0
     OR removed_without_row > 0
     OR addresses_missing > 0
     OR addresses_extra > 0
     OR bad_roots > 0 THEN
    RAISE EXCEPTION 'party.partner_documents re-sync check failed: % without person_kind, % active missing, % active extra, % removed without row, % addresses missing, % addresses extra, % bad roots',
      without_kind, active_missing, active_extra, removed_without_row, addresses_missing, addresses_extra, bad_roots;
  END IF;
END $$;
