SET LOCAL lock_timeout = '5s';

ALTER TABLE fiscal.issued_invoices DROP CONSTRAINT IF EXISTS issued_invoices_status_check;
ALTER TABLE fiscal.issued_invoices ADD CONSTRAINT issued_invoices_status_check
    CHECK (status IN ('processing', 'authorized', 'rejected', 'denied', 'canceled', 'voided'));

CREATE TABLE IF NOT EXISTS fiscal.number_voidings (
    id             UUID PRIMARY KEY,
    company_id     UUID NOT NULL,
    environment    TEXT NOT NULL CHECK (environment IN ('homologation', 'production')),
    series         INTEGER NOT NULL CHECK (series BETWEEN 0 AND 999),
    first_number   BIGINT NOT NULL CHECK (first_number >= 1),
    last_number    BIGINT NOT NULL CHECK (last_number <= 999999999),
    year           SMALLINT NOT NULL CHECK (year BETWEEN 2006 AND 2099),
    reason         TEXT NOT NULL CHECK (char_length(reason) BETWEEN 15 AND 255),
    status         TEXT NOT NULL CHECK (status IN ('sending', 'registered', 'rejected')),
    sent_by        UUID,
    sent_at        TIMESTAMPTZ NOT NULL,
    failed_queries INTEGER NOT NULL DEFAULT 0 CHECK (failed_queries >= 0),
    queried_at     TIMESTAMPTZ,
    code           TEXT,
    message        TEXT,
    protocol       TEXT,
    registered_at  TIMESTAMPTZ,
    xml            BYTEA,
    CONSTRAINT number_voidings_range_check CHECK (last_number BETWEEN first_number AND first_number + 9999),
    CONSTRAINT number_voidings_answer_check CHECK (
        (status = 'sending') = (code IS NULL) AND (code IS NULL) = (message IS NULL)
    ),
    CONSTRAINT number_voidings_registered_check CHECK (
        (status = 'registered') = (protocol IS NOT NULL)
        AND (protocol IS NULL) = (registered_at IS NULL)
        AND (protocol IS NULL) = (xml IS NULL)
    )
);

CREATE INDEX IF NOT EXISTS number_voidings_numbers_idx
    ON fiscal.number_voidings (company_id, environment, series, first_number)
    WHERE status <> 'rejected';

CREATE INDEX IF NOT EXISTS number_voidings_company_idx
    ON fiscal.number_voidings (company_id, sent_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS number_voidings_sending_idx
    ON fiscal.number_voidings (company_id, sent_at) WHERE status = 'sending';
