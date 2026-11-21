SET LOCAL lock_timeout = '5s';

DROP TABLE audit.inbox;
DROP TABLE audit.purged_subjects;
DROP TABLE audit.change_records;
DROP TABLE audit.request_records;
