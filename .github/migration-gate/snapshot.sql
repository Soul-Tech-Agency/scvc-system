-- Migration gate snapshot: records the columns and every row of the application tables under a
-- phase name (psql variable :phase), so compare.sql can check what the new migrations changed.

\set ON_ERROR_STOP on

CREATE SCHEMA IF NOT EXISTS ci_gate;

CREATE TABLE IF NOT EXISTS ci_gate.snap_columns (
  phase text NOT NULL,
  tbl text NOT NULL,
  col text NOT NULL,
  col_type text NOT NULL,
  not_null boolean NOT NULL,
  PRIMARY KEY (phase, tbl, col)
);

CREATE TABLE IF NOT EXISTS ci_gate.snap_rows (
  phase text NOT NULL,
  tbl text NOT NULL,
  pk text[] NOT NULL,
  data jsonb NOT NULL
);

CREATE OR REPLACE FUNCTION ci_gate.take(p_phase text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE
  t record;
  pk text[];
BEGIN
  DELETE FROM ci_gate.snap_columns WHERE phase = p_phase;
  DELETE FROM ci_gate.snap_rows WHERE phase = p_phase;
  INSERT INTO ci_gate.snap_columns
  SELECT p_phase, n.nspname || '.' || c.relname, a.attname, format_type(a.atttypid, a.atttypmod), a.attnotnull
  FROM pg_class c
  JOIN pg_namespace n ON n.oid = c.relnamespace
  JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
  WHERE c.relkind IN ('r', 'p') AND NOT c.relispartition
    AND n.nspname NOT IN ('pg_catalog', 'information_schema', 'ci_gate', 'pg_toast')
    AND n.nspname NOT LIKE 'pg_temp%';
  FOR t IN
    SELECT c.oid::regclass AS rel, n.nspname || '.' || c.relname AS tbl
    FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE c.relkind IN ('r', 'p') AND NOT c.relispartition
      AND n.nspname NOT IN ('pg_catalog', 'information_schema', 'ci_gate', 'pg_toast')
      AND n.nspname NOT LIKE 'pg_temp%'
      AND c.relname <> '_sqlx_migrations'
  LOOP
    SELECT coalesce(array_agg(a.attname::text ORDER BY k.o), '{}') INTO pk
    FROM pg_constraint con
    CROSS JOIN LATERAL unnest(con.conkey) WITH ORDINALITY AS k(attnum, o)
    JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.attnum
    WHERE con.conrelid = t.rel AND con.contype = 'p';
    EXECUTE format('INSERT INTO ci_gate.snap_rows SELECT %L, %L, %L, to_jsonb(r) FROM %s r', p_phase, t.tbl, pk, t.rel);
  END LOOP;
END
$$;

SELECT ci_gate.take(:'phase');
