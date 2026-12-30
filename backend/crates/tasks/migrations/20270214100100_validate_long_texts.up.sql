SET LOCAL lock_timeout = '5s';

ALTER TABLE tasks.task_steps VALIDATE CONSTRAINT task_steps_text_check;
ALTER TABLE tasks.task_comments VALIDATE CONSTRAINT task_comments_text_check;
