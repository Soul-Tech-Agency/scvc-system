-- COR K10 (user, 2026-12-29): a percentage commission on the gross or on the net value. Only adds;
-- every brokerage there is stays on the gross.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.brokerages ADD COLUMN on_net BOOLEAN NOT NULL DEFAULT false;
