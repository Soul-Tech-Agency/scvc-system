SET LOCAL lock_timeout = '5s';

CREATE UNIQUE INDEX partners_company_id_id_key ON party.partners (company_id, id);

CREATE TABLE party.partner_phones (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  partner_id  UUID NOT NULL,
  position    SMALLINT NOT NULL CHECK (position BETWEEN 1 AND 5),
  phone       TEXT NOT NULL CHECK (phone ~ '^\+[1-9][0-9]{7,14}$'),
  label       TEXT CHECK (label IS NULL OR (char_length(label) BETWEEN 1 AND 30 AND label !~ '[[:cntrl:]]' AND label !~ '[\u00AD\u0600-\u0605\u061C\u06DD\u070F\u0890-\u0891\u08E2\u180E\u200B-\u200F\u202A-\u202E\u2060-\u2064\u2066-\u206F\uFEFF\uFFF9-\uFFFB\U000110BD\U000110CD\U00013430-\U0001343F\U0001BCA0-\U0001BCA3\U0001D173-\U0001D17A\U000E0001\U000E0020-\U000E007F]')),
  is_main     BOOLEAN NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  CONSTRAINT partner_phones_partner_fkey FOREIGN KEY (company_id, partner_id)
    REFERENCES party.partners (company_id, id) ON DELETE CASCADE,
  CONSTRAINT partner_phones_position_key UNIQUE (partner_id, position),
  CONSTRAINT partner_phones_phone_key UNIQUE (partner_id, phone)
);

CREATE UNIQUE INDEX partner_phones_main_key ON party.partner_phones (partner_id) WHERE is_main;
CREATE INDEX partner_phones_company_phone_idx ON party.partner_phones (company_id, phone text_pattern_ops);
