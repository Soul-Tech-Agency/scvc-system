-- Refused while a longer text exists: the narrower check is validated over every row.
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  item record;
  def text;
BEGIN
  FOR item IN
    SELECT * FROM (VALUES
      ('tasks.task_steps', 'task_steps_text_check', '<= 10000)', '<= 200)'),
      ('tasks.task_comments', 'task_comments_text_check', '<= 10000)', '<= 2000)')
    ) AS t(target, name, was, becomes)
  LOOP
    SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
     WHERE conrelid = item.target::regclass AND conname = item.name;
    IF def IS NULL OR position(item.was IN def) = 0 THEN
      RAISE EXCEPTION '% is not in a known shape: %', item.name, def;
    END IF;
    EXECUTE format('ALTER TABLE %s DROP CONSTRAINT %I, ADD CONSTRAINT %I %s',
      item.target, item.name, item.name, replace(def, item.was, item.becomes));
  END LOOP;
END $$;
