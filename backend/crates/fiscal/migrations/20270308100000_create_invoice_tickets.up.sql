SET LOCAL lock_timeout = '5s';

-- The scale ticket of a received note (#154, AC-21): one for each note, and one note for each ticket.
-- `ticket_code` is what the note still shows once the ticket is removed at the scale (AC-27).
CREATE TABLE fiscal.invoice_tickets (
  invoice_id  UUID NOT NULL REFERENCES fiscal.invoices (id) ON DELETE CASCADE,
  ticket_id   UUID NOT NULL,
  company_id  UUID NOT NULL,
  ticket_code TEXT NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (invoice_id, ticket_id)
);
CREATE INDEX invoice_tickets_ticket_idx ON fiscal.invoice_tickets (company_id, ticket_id);
