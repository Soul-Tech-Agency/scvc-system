-- When a discount code was marked or unmarked as moisture ("É umidade"), and what the mark was before:
-- it counts only for the tickets received afterwards (user, 2026-12-16). Additive only: one empty
-- table. No row is written, and until a code changes every ticket reads its mark as it does today.
SET LOCAL lock_timeout = '5s';

CREATE TABLE weighing.discount_moisture_changes (
  alias_id        UUID NOT NULL REFERENCES weighing.discount_aliases (id) ON DELETE CASCADE,
  changed_at      TIMESTAMPTZ NOT NULL,
  moisture_before BOOLEAN NOT NULL,
  PRIMARY KEY (alias_id, changed_at)
);
