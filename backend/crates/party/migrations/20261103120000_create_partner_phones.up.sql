SET LOCAL lock_timeout = '5s';

CREATE UNIQUE INDEX partners_company_id_id_key ON party.partners (company_id, id);

CREATE TABLE party.partner_phones (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  partner_id  UUID NOT NULL,
  position    SMALLINT NOT NULL CHECK (position BETWEEN 1 AND 5),
  phone       TEXT NOT NULL CHECK (phone ~ '^\+[1-9][0-9]{7,14}$'),
  label       TEXT CHECK (label IS NULL OR (char_length(label) BETWEEN 1 AND 30 AND label !~ '[[:cntrl:]]')),
  is_main     BOOLEAN NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  CONSTRAINT partner_phones_partner_fkey FOREIGN KEY (company_id, partner_id)
    REFERENCES party.partners (company_id, id) ON DELETE CASCADE,
  CONSTRAINT partner_phones_position_key UNIQUE (partner_id, position),
  CONSTRAINT partner_phones_phone_key UNIQUE (partner_id, phone)
);

CREATE UNIQUE INDEX partner_phones_main_key ON party.partner_phones (partner_id) WHERE is_main;
CREATE INDEX partner_phones_company_phone_idx ON party.partner_phones (company_id, phone text_pattern_ops);
