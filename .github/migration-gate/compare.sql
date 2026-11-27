-- Migration gate comparison between the snapshots 'before' (base schema + seed) and 'after' (the
-- new migrations applied). Fills ci_gate.findings; a finding whose object is listed in
-- ci_gate.allow (allow.txt) is marked allowed. The script fails on any finding not allowed.

\set ON_ERROR_STOP on

DROP TABLE IF EXISTS ci_gate.findings;
CREATE TABLE ci_gate.findings (
  kind text NOT NULL,
  object text NOT NULL,
  detail text NOT NULL,
  allowed boolean NOT NULL DEFAULT false
);

INSERT INTO ci_gate.findings (kind, object, detail)
SELECT DISTINCT 'table dropped', b.tbl, 'the table no longer exists'
FROM ci_gate.snap_columns b
WHERE b.phase = 'before'
  AND NOT EXISTS (SELECT 1 FROM ci_gate.snap_columns a WHERE a.phase = 'after' AND a.tbl = b.tbl);

INSERT INTO ci_gate.findings (kind, object, detail)
SELECT 'column dropped or renamed', b.tbl || '.' || b.col, 'type was ' || b.col_type
FROM ci_gate.snap_columns b
WHERE b.phase = 'before'
  AND EXISTS (SELECT 1 FROM ci_gate.snap_columns a WHERE a.phase = 'after' AND a.tbl = b.tbl)
  AND NOT EXISTS (SELECT 1 FROM ci_gate.snap_columns a WHERE a.phase = 'after' AND a.tbl = b.tbl AND a.col = b.col);

INSERT INTO ci_gate.findings (kind, object, detail)
SELECT 'column type changed', b.tbl || '.' || b.col, b.col_type || ' -> ' || a.col_type
FROM ci_gate.snap_columns b
JOIN ci_gate.snap_columns a ON a.phase = 'after' AND a.tbl = b.tbl AND a.col = b.col
WHERE b.phase = 'before' AND a.col_type <> b.col_type;

WITH before_rows AS (
  SELECT b.tbl, b.pk, b.data,
         (SELECT coalesce(jsonb_object_agg(k, b.data -> k), '{}') FROM unnest(b.pk) AS k) AS key
  FROM ci_gate.snap_rows b
  WHERE b.phase = 'before'
    AND EXISTS (SELECT 1 FROM ci_gate.snap_columns a WHERE a.phase = 'after' AND a.tbl = b.tbl)
),
matched AS (
  SELECT br.*,
         (SELECT a.data FROM ci_gate.snap_rows a
           WHERE a.phase = 'after' AND a.tbl = br.tbl
             AND CASE WHEN cardinality(br.pk) > 0 THEN a.data @> br.key ELSE a.data @> br.data END
           LIMIT 1) AS after_data
  FROM before_rows br
)
INSERT INTO ci_gate.findings (kind, object, detail)
SELECT 'row missing', m.tbl,
       CASE WHEN cardinality(m.pk) > 0 THEN 'no row with key ' || m.key::text ELSE 'no row equal to ' || m.data::text END
FROM matched m
WHERE m.after_data IS NULL
UNION ALL
SELECT 'value changed', m.tbl || '.' || e.key, (m.data -> e.key)::text || ' -> ' || (m.after_data -> e.key)::text || ' (key ' || m.key::text || ')'
FROM matched m
CROSS JOIN LATERAL jsonb_each(m.data) AS e
WHERE m.after_data IS NOT NULL
  AND m.after_data ? e.key
  AND (m.after_data -> e.key) IS DISTINCT FROM e.value;

UPDATE ci_gate.findings f SET allowed = true
WHERE EXISTS (
  SELECT 1 FROM ci_gate.allow w
  WHERE f.object = w.object OR f.object LIKE w.object || '.%'
);

\pset footer off
SELECT kind, object, left(detail, 200) AS detail, allowed FROM ci_gate.findings ORDER BY allowed, kind, object;
SELECT count(*) FILTER (WHERE NOT allowed) AS blocking, count(*) FILTER (WHERE allowed) AS allowed FROM ci_gate.findings \gset gate_
\echo migration-gate findings: :gate_blocking blocking, :gate_allowed allowed
