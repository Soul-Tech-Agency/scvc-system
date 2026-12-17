-- A validated CHECK stays valid; nothing to undo.
SET LOCAL lock_timeout = '5s';

SELECT 1;
