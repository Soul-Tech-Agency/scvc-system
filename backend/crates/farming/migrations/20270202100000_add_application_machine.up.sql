SET LOCAL lock_timeout = '5s';

ALTER TABLE farming.applications ADD COLUMN machine_id UUID REFERENCES farming.machines (id);

CREATE INDEX applications_machine_id_idx ON farming.applications (machine_id)
  WHERE machine_id IS NOT NULL;
