SET LOCAL lock_timeout = '5s';

-- The role the employee picked against the system's suggestion, and the office's check of it (FOL F10).
-- NULL: the pairs decide, as for every punch before this.
ALTER TABLE staff.time_punches
  ADD COLUMN chosen_role     TEXT NULL,
  ADD COLUMN role_accepted   BOOLEAN NULL,
  ADD COLUMN role_checked_by UUID NULL,
  ADD COLUMN role_checked_at TIMESTAMPTZ NULL,
  ADD COLUMN role_reason     TEXT NULL,
  ADD CONSTRAINT time_punches_chosen_role_check CHECK (chosen_role IN ('entrada', 'saida')),
  ADD CONSTRAINT time_punches_role_checked_check CHECK (
    (role_accepted IS NULL AND role_checked_by IS NULL AND role_checked_at IS NULL AND role_reason IS NULL)
    OR (chosen_role IS NOT NULL AND role_accepted IS NOT NULL
        AND role_checked_by IS NOT NULL AND role_checked_at IS NOT NULL
        AND (role_accepted OR role_reason IS NOT NULL))
  );
