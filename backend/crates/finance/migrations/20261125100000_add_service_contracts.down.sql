SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.service_contracts, finance.service_lines, finance.service_statements,
  finance.service_statement_items, finance.service_ticket_links,
  finance.service_contract_attachments IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.service_contracts)
     OR EXISTS (SELECT 1 FROM finance.service_lines)
     OR EXISTS (SELECT 1 FROM finance.service_statements)
     OR EXISTS (SELECT 1 FROM finance.service_statement_items)
     OR EXISTS (SELECT 1 FROM finance.service_ticket_links)
     OR EXISTS (SELECT 1 FROM finance.service_contract_attachments) THEN
    RAISE EXCEPTION 'service contracts exist: the service contracts migration cannot be reverted';
  END IF;
END $$;

DROP TABLE finance.service_contract_attachments;
DROP TABLE finance.service_ticket_links;
DROP TABLE finance.service_statement_items;
DROP TABLE finance.service_statements;
DROP TABLE finance.service_lines;
DROP TABLE finance.service_contracts;
