SET LOCAL lock_timeout = '5s';
ALTER TABLE weighing.discount_aliases ADD COLUMN impurity BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE weighing.discount_aliases ADD CONSTRAINT discount_aliases_one_mark_check CHECK (NOT (moisture AND impurity));
