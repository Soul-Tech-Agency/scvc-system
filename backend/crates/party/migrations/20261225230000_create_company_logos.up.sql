SET LOCAL lock_timeout = '5s';

CREATE TABLE party.company_logos (
    company_id UUID PRIMARY KEY REFERENCES party.companies (id),
    file_id    UUID NOT NULL,
    media_type TEXT NOT NULL CHECK (media_type IN ('image/png', 'image/jpeg')),
    width_px   INT NOT NULL CHECK (width_px > 0),
    height_px  INT NOT NULL CHECK (height_px > 0),
    size_bytes INT NOT NULL CHECK (size_bytes > 0),
    sha256     BYTEA NOT NULL CHECK (octet_length(sha256) = 32),
    updated_by UUID NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);
