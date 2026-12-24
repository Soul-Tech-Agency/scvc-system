SET LOCAL lock_timeout = '5s';

CREATE SCHEMA IF NOT EXISTS upload;

CREATE TABLE upload.sessions (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    user_id UUID NOT NULL,
    purpose TEXT NOT NULL CONSTRAINT sessions_purpose_known CHECK (purpose IN ('finance_document', 'finance_document_replace', 'finance_contract_attachment', 'finance_partner_contract_attachment', 'finance_service_contract_attachment', 'payroll_run_document')),
    target_key BYTEA NOT NULL CONSTRAINT sessions_target_key_length CHECK (octet_length(target_key) = 32),
    size_bytes BIGINT NOT NULL CONSTRAINT sessions_size_range CHECK (size_bytes BETWEEN 1 AND 62914560),
    sha256 BYTEA NOT NULL CONSTRAINT sessions_sha256_length CHECK (octet_length(sha256) = 32),
    part_size INTEGER NOT NULL CONSTRAINT sessions_part_size CHECK (part_size = 1048576),
    parts_total INTEGER NOT NULL CONSTRAINT sessions_parts_total CHECK (parts_total BETWEEN 1 AND 60),
    media_type TEXT NULL CONSTRAINT sessions_media_type_known CHECK (media_type IN ('image/jpeg', 'image/png', 'image/webp', 'video/mp4', 'video/quicktime', 'video/webm', 'application/pdf', 'application/xml', 'application/zip')),
    state TEXT NOT NULL CONSTRAINT sessions_state_known CHECK (state IN ('open', 'complete', 'claimed', 'settled', 'expired', 'canceled', 'failed')),
    lease_id UUID NULL,
    leased_until TIMESTAMPTZ NULL,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    settled_at TIMESTAMPTZ NULL,
    ended_at TIMESTAMPTZ NULL,
    cleaned_at TIMESTAMPTZ NULL,
    CONSTRAINT sessions_parts_total_from_size CHECK (parts_total = (size_bytes + part_size - 1) / part_size),
    CONSTRAINT sessions_media_type_when_staged CHECK (state NOT IN ('complete', 'claimed', 'settled') OR media_type IS NOT NULL),
    CONSTRAINT sessions_lease_when_claimed CHECK ((state = 'claimed') = (lease_id IS NOT NULL AND leased_until IS NOT NULL)),
    CONSTRAINT sessions_ended_when_final CHECK ((state IN ('settled', 'expired', 'canceled', 'failed')) = (ended_at IS NOT NULL))
);

CREATE TABLE upload.parts (
    session_id UUID NOT NULL REFERENCES upload.sessions (id) ON DELETE CASCADE,
    number INTEGER NOT NULL CONSTRAINT parts_number_range CHECK (number BETWEEN 1 AND 60),
    size_bytes INTEGER NOT NULL CONSTRAINT parts_size_range CHECK (size_bytes BETWEEN 1 AND 1048576),
    sha256 BYTEA NOT NULL CONSTRAINT parts_sha256_length CHECK (octet_length(sha256) = 32),
    received_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (session_id, number)
);

CREATE TABLE upload.inbox (
    event_id UUID NOT NULL,
    subscriber TEXT NOT NULL,
    processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (event_id, subscriber)
);

CREATE INDEX sessions_opens_idx ON upload.sessions (user_id, created_at);
CREATE UNIQUE INDEX sessions_live_file_key ON upload.sessions (user_id, company_id, purpose, target_key, size_bytes, sha256)
    WHERE state IN ('open', 'complete', 'claimed');
CREATE INDEX sessions_in_flight_idx ON upload.sessions (user_id) INCLUDE (size_bytes)
    WHERE state <> 'settled' AND cleaned_at IS NULL;
CREATE INDEX sessions_due_idx ON upload.sessions (expires_at) WHERE state IN ('open', 'complete');
CREATE INDEX sessions_leases_idx ON upload.sessions (leased_until) WHERE state = 'claimed';
CREATE INDEX sessions_cleanup_idx ON upload.sessions (ended_at) WHERE ended_at IS NOT NULL AND cleaned_at IS NULL;
CREATE INDEX sessions_forget_idx ON upload.sessions (cleaned_at) WHERE cleaned_at IS NOT NULL;
CREATE INDEX sessions_company_idx ON upload.sessions (company_id);
