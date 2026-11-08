SET LOCAL lock_timeout = '5s';

-- titles_id_company_key belongs to 20261105130000_add_documents; its own down drops it.
ALTER TABLE finance.installments DROP CONSTRAINT installments_title_company_fkey;
