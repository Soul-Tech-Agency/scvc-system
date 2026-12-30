SET LOCAL lock_timeout = '5s';

-- Older tickets keep the default and are never warned about their gross weight.
ALTER TABLE weighing.tickets
  ADD COLUMN warns_heavy_weight BOOLEAN NOT NULL DEFAULT false,
  ADD COLUMN weight_checked_at TIMESTAMPTZ,
  ADD COLUMN weight_checked_by_user_id UUID,
  ADD COLUMN weight_checked_kg INTEGER;
