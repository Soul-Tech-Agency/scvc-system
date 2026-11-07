SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.installments DROP CONSTRAINT installments_title_company_fkey;
ALTER TABLE finance.titles DROP CONSTRAINT titles_id_company_key;
