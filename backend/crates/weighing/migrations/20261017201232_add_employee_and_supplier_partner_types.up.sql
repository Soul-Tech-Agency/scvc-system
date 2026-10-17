SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.participant_aliases
  DROP CONSTRAINT participant_aliases_partner_type_check,
  ADD CONSTRAINT participant_aliases_partner_type_check
    CHECK (partner_type IN ('customer', 'producer', 'carrier', 'grain_merchant', 'driver', 'broker', 'employee', 'supplier'));

ALTER TABLE weighing.ticket_participants
  DROP CONSTRAINT ticket_participants_partner_type_check,
  ADD CONSTRAINT ticket_participants_partner_type_check
    CHECK (partner_type IN ('customer', 'producer', 'carrier', 'grain_merchant', 'driver', 'broker', 'employee', 'supplier'));
