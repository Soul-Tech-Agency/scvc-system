SET LOCAL lock_timeout = '5s';

CREATE TABLE IF NOT EXISTS fiscal.invoice_corrections (
    id             UUID PRIMARY KEY,
    invoice_id     UUID NOT NULL REFERENCES fiscal.invoices (id) ON DELETE CASCADE,
    sequence       SMALLINT NOT NULL CHECK (sequence BETWEEN 1 AND 20),
    company_id     UUID NOT NULL,
    text           TEXT NOT NULL CHECK (char_length(text) BETWEEN 15 AND 1000),
    status         TEXT NOT NULL CHECK (status IN ('sending', 'registered', 'rejected')),
    sent_by        UUID,
    sent_at        TIMESTAMPTZ NOT NULL,
    failed_queries INTEGER NOT NULL DEFAULT 0 CHECK (failed_queries >= 0),
    queried_at     TIMESTAMPTZ,
    code           TEXT,
    message        TEXT,
    protocol       TEXT,
    registered_at  TIMESTAMPTZ,
    event_xml      BYTEA,
    CONSTRAINT invoice_corrections_answer_check CHECK (
        (status = 'sending') = (code IS NULL) AND (code IS NULL) = (message IS NULL)
    ),
    CONSTRAINT invoice_corrections_registered_check CHECK (
        (status = 'registered') = (protocol IS NOT NULL)
        AND (protocol IS NULL) = (registered_at IS NULL)
        AND (protocol IS NULL) = (event_xml IS NULL)
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS invoice_corrections_sequence_key
    ON fiscal.invoice_corrections (invoice_id, sequence) WHERE status <> 'rejected';

CREATE UNIQUE INDEX IF NOT EXISTS invoice_corrections_sending_key
    ON fiscal.invoice_corrections (invoice_id) WHERE status = 'sending';

CREATE INDEX IF NOT EXISTS invoice_corrections_sending_idx
    ON fiscal.invoice_corrections (company_id, sent_at) WHERE status = 'sending';

CREATE INDEX IF NOT EXISTS invoice_corrections_company_idx
    ON fiscal.invoice_corrections (company_id, invoice_id, sequence, id);
