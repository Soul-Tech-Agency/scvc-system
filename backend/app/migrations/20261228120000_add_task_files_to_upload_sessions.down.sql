SET LOCAL lock_timeout = '5s';

DELETE FROM upload.sessions WHERE purpose = 'tasks_task_file';

ALTER TABLE upload.sessions
  DROP CONSTRAINT sessions_purpose_known,
  ADD CONSTRAINT sessions_purpose_known CHECK (purpose IN ('finance_document', 'finance_document_replace', 'finance_contract_attachment', 'finance_partner_contract_attachment', 'finance_service_contract_attachment', 'payroll_run_document'));
