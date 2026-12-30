SET LOCAL lock_timeout = '5s';

ALTER TABLE fiscal.profiles
  ADD COLUMN IF NOT EXISTS payment_means TEXT NULL
    CONSTRAINT profiles_payment_means_check CHECK (payment_means ~ '^[0-9]{2}$');
