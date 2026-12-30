SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM fiscal.profiles WHERE payment_means IS NOT NULL) THEN
        RAISE EXCEPTION 'fiscal.profiles has payment means the owners filled in; keep the column';
    END IF;
END $$;

ALTER TABLE fiscal.profiles DROP COLUMN payment_means;
