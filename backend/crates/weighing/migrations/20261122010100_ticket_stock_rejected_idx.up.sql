-- no-transaction
CREATE INDEX CONCURRENTLY ticket_stock_rejected_idx ON weighing.ticket_stock (company_id, ticket_id) WHERE stock_status = 'rejected';
