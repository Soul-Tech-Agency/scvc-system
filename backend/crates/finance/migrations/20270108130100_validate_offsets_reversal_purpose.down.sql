SET LOCAL lock_timeout = '5s';

SELECT finance.assert_offsets_checks_known();
