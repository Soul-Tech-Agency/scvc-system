SET LOCAL lock_timeout = '5s';

CREATE TABLE party.company_logos (
  company_id UUID PRIMARY KEY REFERENCES party.companies (id),
  file_id    UUID NOT NULL,
  media_type TEXT NOT NULL,
  width_px   INT NOT NULL,
  height_px  INT NOT NULL,
  size_bytes INT NOT NULL,
  sha256     BYTEA NOT NULL,
  updated_by UUID NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL,
  CONSTRAINT company_logos_media_type_check CHECK (media_type IN ('image/png', 'image/jpeg')),
  CONSTRAINT company_logos_width_px_check CHECK (width_px > 0),
  CONSTRAINT company_logos_height_px_check CHECK (height_px > 0),
  CONSTRAINT company_logos_size_bytes_check CHECK (size_bytes > 0),
  CONSTRAINT company_logos_sha256_check CHECK (octet_length(sha256) = 32)
);
