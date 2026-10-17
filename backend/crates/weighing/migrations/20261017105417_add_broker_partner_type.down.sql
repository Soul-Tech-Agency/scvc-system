SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM weighing.participant_aliases WHERE partner_type = 'broker')
    OR EXISTS (SELECT 1 FROM weighing.ticket_participants WHERE partner_type = 'broker') THEN
    RAISE EXCEPTION 'weighing has participants of type broker';
  END IF;
END
$$;

ALTER TABLE weighing.participant_aliases
  DROP CONSTRAINT participant_aliases_partner_type_check,
  ADD CONSTRAINT participant_aliases_partner_type_check
    CHECK (partner_type IN ('customer', 'producer', 'carrier', 'grain_merchant', 'driver'));

ALTER TABLE weighing.ticket_participants
  DROP CONSTRAINT ticket_participants_partner_type_check,
  ADD CONSTRAINT ticket_participants_partner_type_check
    CHECK (partner_type IN ('customer', 'producer', 'carrier', 'grain_merchant', 'driver'));
