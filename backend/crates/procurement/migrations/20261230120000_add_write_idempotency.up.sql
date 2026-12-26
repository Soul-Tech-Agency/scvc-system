SET LOCAL lock_timeout = '5s';

CREATE TABLE procurement.write_idempotency (
    company_id   UUID NOT NULL,
    caller_kind  TEXT NOT NULL CHECK (caller_kind IN ('user', 'integration')),
    caller_id    UUID NOT NULL,
    key          UUID NOT NULL,
    request_hash TEXT NOT NULL CHECK (request_hash ~ '^[0-9a-f]{64}$'),
    record_id    UUID NOT NULL,
    created_at   TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (company_id, caller_kind, caller_id, key)
);

CREATE INDEX write_idempotency_created_idx ON procurement.write_idempotency (created_at);
