SET LOCAL lock_timeout = '5s';

ALTER TABLE data_export.company_exports
  ADD COLUMN other_downloader_ids UUID[] NOT NULL DEFAULT '{}';
