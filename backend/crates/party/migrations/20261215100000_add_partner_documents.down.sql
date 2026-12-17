SET LOCAL lock_timeout = '5s';

LOCK TABLE party.partners IN SHARE MODE;

DO $$
DECLARE
  merged BIGINT;
  beyond BIGINT;
  repeated BIGINT;
  addresses_beyond BIGINT;
BEGIN
  SELECT count(*) INTO merged FROM party.partners WHERE merged_into_partner_id IS NOT NULL;

  SELECT count(*) INTO beyond
  FROM party.partner_documents d
  WHERE d.unit_name IS NOT NULL
     OR d.version <> 0
     OR NOT EXISTS (
       SELECT 1 FROM party.partners p
       WHERE p.company_id = d.company_id
         AND p.id = d.partner_id
         AND p.document = d.document
         AND p.state_registration IS NOT DISTINCT FROM d.state_registration
         AND p.created_at = d.created_at
         AND p.deleted_at IS NOT DISTINCT FROM d.removed_at);

  SELECT count(*) - count(DISTINCT partner_id) INTO repeated FROM party.partner_documents;

  SELECT count(*) INTO addresses_beyond
  FROM party.partner_document_addresses x
  JOIN party.partner_documents d ON d.id = x.document_id
  WHERE NOT EXISTS (
    SELECT 1 FROM party.partner_addresses a
    WHERE a.partner_id = d.partner_id
      AND a.street = x.street
      AND a.number = x.number
      AND a.complement IS NOT DISTINCT FROM x.complement
      AND a.district = x.district
      AND a.city = x.city
      AND a.city_code = x.city_code
      AND a.state = x.state
      AND a.zip = x.zip);

  IF merged > 0 OR beyond > 0 OR repeated > 0 OR addresses_beyond > 0 THEN
    RAISE EXCEPTION 'party.partner_documents holds data beyond the fill: % merged partners, % documents, % repeated, % addresses',
      merged, beyond, repeated, addresses_beyond;
  END IF;
END $$;

DROP TABLE party.partner_document_addresses;
DROP TABLE party.partner_documents;
DROP INDEX party.partners_document_root_idx;
DROP INDEX party.partners_merged_into_idx;

ALTER TABLE party.partners
  DROP CONSTRAINT partners_merged_into_check,
  DROP CONSTRAINT partners_merged_into_fkey,
  DROP COLUMN merged_into_partner_id,
  DROP COLUMN document_root;
