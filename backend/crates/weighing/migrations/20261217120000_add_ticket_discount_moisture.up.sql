-- ADR 0049 D6 as changed by the user (2026-12-16, D-2): a manual ticket's
-- discount keeps the moisture mark its kind had when the ticket was written,
-- so a later change of the mark never moves a ticket already posted.
-- Additive only: a nullable column with no default; every existing row stays
-- NULL, which keeps reading the code's current mark as before.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_discounts ADD COLUMN moisture BOOLEAN;
