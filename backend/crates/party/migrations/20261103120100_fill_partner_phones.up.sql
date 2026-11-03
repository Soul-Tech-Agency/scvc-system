SET LOCAL lock_timeout = '5s';

LOCK TABLE party.partners IN SHARE MODE;

DO $$
DECLARE
  invalid_phones BIGINT;
  partners_count BIGINT;
  mains_count BIGINT;
  without_main BIGINT;
  mismatched BIGINT;
BEGIN
  SELECT count(*) INTO invalid_phones
  FROM party.partners
  WHERE phone !~ '^\+[1-9][0-9]{7,14}$';
  IF invalid_phones > 0 THEN
    RAISE EXCEPTION 'party.partners has % phones that are not E.164', invalid_phones;
  END IF;

  INSERT INTO party.partner_phones (id, company_id, partner_id, position, phone, label, is_main, created_at)
  SELECT gen_random_uuid(), p.company_id, p.id, 1, p.phone, NULL, TRUE, p.created_at
  FROM party.partners p
  WHERE NOT EXISTS (SELECT 1 FROM party.partner_phones x WHERE x.partner_id = p.id);

  SELECT count(*) INTO partners_count FROM party.partners;
  SELECT count(*) INTO mains_count FROM party.partner_phones WHERE is_main;
  SELECT count(*) INTO without_main
  FROM party.partners p
  WHERE NOT EXISTS (SELECT 1 FROM party.partner_phones x WHERE x.partner_id = p.id AND x.is_main);
  SELECT count(*) INTO mismatched
  FROM party.partners p
  JOIN party.partner_phones x ON x.partner_id = p.id AND x.is_main
  WHERE x.phone <> p.phone OR x.company_id <> p.company_id;

  IF mains_count <> partners_count OR without_main > 0 OR mismatched > 0 THEN
    RAISE EXCEPTION 'party.partner_phones fill check failed: % partners, % main phones, % without main, % mismatched',
      partners_count, mains_count, without_main, mismatched;
  END IF;
END $$;
