-- ADR 0049: manual tickets. A company's manual tickets live on one hidden
-- scale of kind 'manual', with aliases created already linked; the manual
-- data in its own 1:1 table, and a per-company counter for the M-{n} number.
-- Additive only: a new column with a constant default on the small table
-- weighing.scales (its check is validated: every existing row takes 'scale'),
-- a partial unique index that holds no existing row (kind = 'manual'), and
-- two new tables. No existing row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.scales
  ADD COLUMN kind TEXT NOT NULL DEFAULT 'scale',
  ADD CONSTRAINT scales_kind_check CHECK (kind IN ('scale', 'manual'));

CREATE UNIQUE INDEX scales_manual_key ON weighing.scales (company_id) WHERE kind = 'manual';

CREATE TABLE weighing.manual_ticket_counters (
  company_id  UUID PRIMARY KEY,
  last_number BIGINT NOT NULL CHECK (last_number > 0)
);

CREATE TABLE weighing.manual_tickets (
  ticket_id           UUID PRIMARY KEY REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  company_id          UUID NOT NULL,
  number              BIGINT NOT NULL CHECK (number > 0),
  reason              TEXT NOT NULL
                      CHECK (reason IN ('scale_down', 'other_scale', 'paper_ticket', 'other')),
  reason_text         TEXT CONSTRAINT manual_tickets_reason_text_length_check
                      CHECK (char_length(reason_text) <= 200),
  source_document     TEXT CONSTRAINT manual_tickets_source_document_length_check
                      CHECK (char_length(source_document) <= 200),
  source_document_key TEXT CHECK (source_document_key <> ''),
  created_by_user_id  UUID NOT NULL,
  via_assistant       BOOLEAN NOT NULL DEFAULT false,
  CONSTRAINT manual_tickets_number_key UNIQUE (company_id, number),
  CONSTRAINT manual_tickets_reason_text_check
    CHECK ((reason = 'other') = (reason_text IS NOT NULL)),
  CONSTRAINT manual_tickets_source_document_check
    CHECK ((source_document IS NULL) = (source_document_key IS NULL))
);
