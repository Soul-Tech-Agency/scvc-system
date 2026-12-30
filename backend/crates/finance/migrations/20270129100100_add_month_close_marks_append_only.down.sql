SET LOCAL lock_timeout = '5s';

DROP TRIGGER month_close_marks_append_only_truncate ON finance.month_close_marks;
DROP TRIGGER month_close_marks_append_only ON finance.month_close_marks;
DROP FUNCTION finance.month_mark_append_only();
