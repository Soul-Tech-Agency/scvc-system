-- #162 (user, 2026-12-29, CON-26): why a contract typed by mistake was removed. NULL while it is not
-- removed, and in one removed before the reason was asked. Only adds; no row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts
  ADD COLUMN removal_reason TEXT
    CONSTRAINT contracts_removal_reason_check
      CHECK (char_length(removal_reason) BETWEEN 10 AND 10000);
