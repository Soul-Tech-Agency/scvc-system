-- ADR 0021 Erratum 2 (E4): a sector caretaker is a member (user_id) or an employee (partner_id).
-- Same shape and order as 20261108200000 (Delta 1 C1): add the column, the partial uniques, then
-- drop the primary key and NOT NULL, then require exactly one person per row.
SET LOCAL lock_timeout = '5s';

ALTER TABLE tasks.sector_caretakers ADD COLUMN partner_id UUID NULL;

-- Not partial: it keeps the sector_id prefix that every lookup by sector uses once the primary key
-- is gone (NULL user_ids are distinct, so employee rows never collide). Same as 20261108200000.
CREATE UNIQUE INDEX sector_caretakers_sector_user_key
  ON tasks.sector_caretakers (sector_id, user_id);

CREATE UNIQUE INDEX sector_caretakers_sector_partner_key
  ON tasks.sector_caretakers (sector_id, partner_id) WHERE partner_id IS NOT NULL;

CREATE INDEX sector_caretakers_partner_id_idx
  ON tasks.sector_caretakers (partner_id) WHERE partner_id IS NOT NULL;

ALTER TABLE tasks.sector_caretakers DROP CONSTRAINT sector_caretakers_pkey;

ALTER TABLE tasks.sector_caretakers ALTER COLUMN user_id DROP NOT NULL;

ALTER TABLE tasks.sector_caretakers
  ADD CONSTRAINT sector_caretakers_one_person CHECK (num_nonnulls(user_id, partner_id) = 1);
