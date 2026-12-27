SET LOCAL lock_timeout = '5s';

ALTER TABLE data_export.company_exports DROP COLUMN other_downloader_ids;
