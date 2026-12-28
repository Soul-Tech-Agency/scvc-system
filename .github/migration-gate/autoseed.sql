-- Migration gate seed: fills every application table of the base schema with up to two generated
-- rows, read from the catalog, so it follows whatever schema the base revision has.
-- Row 1 fills every column without a default (nullable ones too); row 2 fills only the NOT NULL
-- columns without a default and leaves the nullable ones NULL. Every column named company_id (and
-- party.companies.id) holds the same company, so the rows look like one tenant.
-- Values come from the column type, the literals in the table's CHECK constraints and a few
-- Brazilian formats (CPF, CNPJ, UF, CEP, NCM, CFOP, e-mail, phone). A CHECK violation moves to the
-- next candidate of that constraint's columns; a missing parent row waits for the next pass. When no pass
-- adds a row, a nullable key to a table that stayed empty is left NULL.
-- A key column with a default takes a parent row that has that value.
-- The second account is a card's, so a credit card finds one.
-- A ticket marked "Não lançar" never has a negative balance, so the seeded one, which has it, isn't marked.
-- What could not be seeded is listed in ci_gate.seed_report (status <> 'seeded').
-- Last, a few domain invariants production data always holds are applied to the generated rows, so the
-- new migrations' guards see data like production's: every note with an issue record is an issued NF-e
-- with a series, and no production note exists yet (ADR 0050 N1, AC-22); a sale's contract is the one of
-- its active whole allocation, or none (ADR 0037 D0).

\set ON_ERROR_STOP on

CREATE SCHEMA IF NOT EXISTS ci_gate;

DROP TABLE IF EXISTS ci_gate.seed_report;
CREATE TABLE ci_gate.seed_report (
  tbl text PRIMARY KEY,
  seeded int NOT NULL DEFAULT 0,
  status text NOT NULL DEFAULT 'pending',
  detail text
);

CREATE OR REPLACE FUNCTION ci_gate.company_id() RETURNS uuid LANGUAGE sql IMMUTABLE AS
$$ SELECT '019a0000-0000-7000-8000-00000000c0de'::uuid $$;

CREATE OR REPLACE FUNCTION ci_gate.app_tables() RETURNS TABLE (rel regclass, tbl text) LANGUAGE sql STABLE AS $$
  SELECT c.oid::regclass, n.nspname || '.' || c.relname
  FROM pg_class c
  JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE c.relkind IN ('r', 'p')
    AND NOT c.relispartition
    AND n.nspname NOT IN ('pg_catalog', 'information_schema', 'ci_gate', 'pg_toast')
    AND n.nspname NOT LIKE 'pg_temp%'
    AND c.relname <> '_sqlx_migrations'
  ORDER BY 2
$$;

CREATE OR REPLACE FUNCTION ci_gate.check_literals(p_rel regclass, p_att int2, p_single boolean) RETURNS text[]
LANGUAGE sql STABLE AS $$
  SELECT coalesce(array_agg(DISTINCT replace(m[1], '''''', '''')), '{}')
  FROM pg_constraint con,
       LATERAL regexp_matches(pg_get_constraintdef(con.oid), '''((?:[^'']|'''')*)''', 'g') AS m
  WHERE con.conrelid = p_rel
    AND con.contype = 'c'
    AND p_att = ANY (con.conkey)
    AND (cardinality(con.conkey) = 1) = p_single
$$;

CREATE OR REPLACE FUNCTION ci_gate.candidates(p_rel regclass, p_att int2, p_n int, p_salt int) RETURNS text[]
LANGUAGE plpgsql VOLATILE AS $$
DECLARE
  a record;
  base_type text;
  type_cat char;
  type_kind char;
  type_oid oid;
  col_type text;
  col text;
  tbl text;
  k int := p_n + p_salt;
  gen text;
  lits text[];
  out text[] := '{}';
  v text;
  chk record;
  kept text[];
  ok boolean;
BEGIN
  SELECT att.attname, att.attnotnull, att.atttypid, format_type(att.atttypid, att.atttypmod) AS ftype
    INTO a FROM pg_attribute att WHERE att.attrelid = p_rel AND att.attnum = p_att;
  col := a.attname;
  col_type := a.ftype;
  tbl := p_rel::text;
  type_oid := a.atttypid;
  SELECT t.typtype INTO type_kind FROM pg_type t WHERE t.oid = type_oid;
  IF type_kind = 'd' THEN
    SELECT t.typbasetype INTO type_oid FROM pg_type t WHERE t.oid = type_oid;
  END IF;
  SELECT t.typname, t.typcategory, t.typtype INTO base_type, type_cat, type_kind FROM pg_type t WHERE t.oid = type_oid;

  IF type_kind = 'e' THEN
    SELECT array_agg(quote_literal(e.enumlabel) ORDER BY e.enumsortorder) INTO out FROM pg_enum e WHERE e.enumtypid = type_oid;
    IF p_n > 1 THEN SELECT array_agg(x ORDER BY o DESC) INTO out FROM unnest(out) WITH ORDINALITY AS u(x, o); END IF;
  ELSIF base_type = 'uuid' THEN
    IF tbl = 'finance.titles' AND col = 'reversed_by_offset_id' THEN
      out := '{}';
    ELSE
      IF col = 'company_id' OR (tbl = 'party.companies' AND col = 'id') THEN
        out := ARRAY[quote_literal(ci_gate.company_id())];
      END IF;
      out := out || quote_literal(md5(tbl || '.' || col || ':' || k)::uuid);
    END IF;
  ELSIF base_type IN ('int2', 'int4', 'int8') THEN
    out := ARRAY[k::text, '0', '1', '100', '2026', (1000 + k)::text, '5000', '10000', '-1'];
  ELSIF base_type IN ('numeric', 'float4', 'float8', 'money') THEN
    out := ARRAY[k::text, '0', '1.5', '100', '-1'];
  ELSIF base_type = 'bool' THEN
    out := CASE WHEN p_n = 1 THEN ARRAY['true', 'false'] ELSE ARRAY['false', 'true'] END;
  ELSIF base_type IN ('timestamptz', 'timestamp') THEN
    out := ARRAY[quote_literal((timestamptz '2026-10-01 12:00:00+00' + make_interval(days => k))::text),
                 'now()', 'now() + interval ''1 day''', quote_literal('2026-01-01 00:00:00+00')];
  ELSIF base_type = 'date' THEN
    out := ARRAY[quote_literal((date '2026-10-01' + (k - 1))::text), quote_literal('2026-10-01'),
                 'current_date', quote_literal('2026-11-01'), 'current_date + 1'];
  ELSIF base_type IN ('time', 'timetz') THEN
    out := ARRAY[quote_literal('12:00'), quote_literal('08:00')];
  ELSIF base_type = 'interval' THEN
    out := ARRAY[quote_literal('1 day'), quote_literal('1 hour')];
  ELSIF base_type IN ('json', 'jsonb') THEN
    out := ARRAY[quote_literal('{}'), quote_literal('[]'), quote_literal('{"ci":1}'), quote_literal('"ci"')];
  ELSIF base_type = 'bytea' THEN
    out := ARRAY[quote_literal('\x' || md5(tbl || col || k))];
  ELSIF base_type IN ('inet', 'cidr') THEN
    out := ARRAY[quote_literal('127.0.0.1'), quote_literal('10.0.0.0/8')];
  ELSIF type_cat = 'A' THEN
    out := ARRAY[quote_literal('{}')];
    FOREACH v IN ARRAY ci_gate.check_literals(p_rel, p_att, true) || ci_gate.check_literals(p_rel, p_att, false) LOOP
      out := out || quote_literal('{' || to_json(v)::text || '}');
    END LOOP;
    out := out || quote_literal('{ci}');
  ELSIF type_cat = 'S' THEN
    gen := 'ci-' || replace(tbl, '.', '-') || '-' || col || '-' || k;
    lits := ci_gate.check_literals(p_rel, p_att, true);
    IF p_n > 1 THEN SELECT coalesce(array_agg(x ORDER BY o DESC), '{}') INTO lits FROM unnest(lits) WITH ORDINALITY AS u(x, o); END IF;
    IF p_n > 1 AND tbl = 'finance.accounts' AND col = 'kind' THEN out := ARRAY[quote_literal('card')]; END IF;
    FOREACH v IN ARRAY lits LOOP out := out || quote_literal(v); END LOOP;
    IF col ~ 'email' THEN out := out || quote_literal('ci' || k || '@example.com'); END IF;
    IF col ~ '(document|cpf|cnpj|tax_id)' THEN out := out || ARRAY[quote_literal('52998224725'), quote_literal('11222333000181')]; END IF;
    IF col ~ '(phone|mobile|whatsapp)' THEN out := out || quote_literal('5511999990' || lpad(k::text, 3, '0')); END IF;
    IF col = 'state_registration' THEN out := out || quote_literal('ISENTO'); END IF;
    IF col ~ '(^uf$|state)' THEN out := out || quote_literal('SP'); END IF;
    out := out || quote_literal(gen);
    FOREACH v IN ARRAY ci_gate.check_literals(p_rel, p_att, false) LOOP out := out || quote_literal(v); END LOOP;
    out := out || ARRAY[quote_literal('52998224725'), quote_literal('11222333000181'), quote_literal('ci' || k || '@example.com'),
                        quote_literal('5511999990' || lpad(k::text, 3, '0')), quote_literal('SP'), quote_literal('01001000'),
                        quote_literal('10059010'), quote_literal('5102'), quote_literal('BRL'), quote_literal('2026-10'),
                        quote_literal('1'), quote_literal('A'), quote_literal('ci'), quote_literal('3550308'), quote_literal('0'),
                        quote_literal(md5(gen)), quote_literal(md5(gen) || md5(gen || '2'))];
  END IF;

  IF tbl = 'weighing.ticket_stock' AND col ~ '^(not_posted|covered)_' THEN out := '{}'; END IF;
  IF out IS NULL THEN out := '{}'; END IF;
  SELECT coalesce(array_agg('(' || x || ')::' || col_type ORDER BY o), '{}') INTO out FROM unnest(out) WITH ORDINALITY AS u(x, o);
  IF NOT a.attnotnull THEN out := out || 'NULL'::text; END IF;
  FOR chk IN
    SELECT regexp_replace(regexp_replace(pg_get_constraintdef(con.oid), '^CHECK ', ''), ' NOT VALID$', '') AS expr
    FROM pg_constraint con
    WHERE con.conrelid = p_rel AND con.contype = 'c' AND con.conkey = ARRAY[p_att]
  LOOP
    kept := '{}';
    FOREACH v IN ARRAY out LOOP
      BEGIN
        EXECUTE format('SELECT coalesce(%s, true) FROM (SELECT %s AS %I) s', chk.expr, v, col) INTO ok;
      EXCEPTION WHEN OTHERS THEN
        ok := false;
      END;
      IF ok THEN kept := kept || v; END IF;
    END LOOP;
    out := kept;
  END LOOP;
  RETURN out;
END
$$;

CREATE OR REPLACE FUNCTION ci_gate.seed_row(p_rel regclass, p_n int, p_skip_empty boolean) RETURNS text
LANGUAGE plpgsql AS $$
DECLARE
  cols int2[];
  names text[];
  cands text[];
  lens int[];
  idx int[];
  fk record;
  parent_vals text[];
  matches text;
  i int;
  j int;
  attempt int;
  salt int := 0;
  sql text;
  st text;
  cname text;
  msg text;
  con_cols int2[];
  advanced boolean;
  ncols int;
  fk_vals jsonb := '{}';
  pos int;
  c text[];
BEGIN
  SELECT coalesce(array_agg(att.attnum ORDER BY att.attnum), '{}'),
         coalesce(array_agg(att.attname::text ORDER BY att.attnum), '{}')
    INTO cols, names
  FROM pg_attribute att
  WHERE att.attrelid = p_rel AND att.attnum > 0 AND NOT att.attisdropped
    AND att.attgenerated = '' AND att.attidentity <> 'a'
    AND NOT att.atthasdef
    AND (p_n = 1 OR att.attnotnull);

  FOR fk IN
    SELECT con.conkey, con.confkey, con.confrelid::regclass AS parent
    FROM pg_constraint con WHERE con.conrelid = p_rel AND con.contype = 'f'
  LOOP
    IF fk.parent = p_rel THEN
      FOR j IN 1 .. cardinality(fk.conkey) LOOP
        IF NOT fk_vals ? fk.conkey[j]::text AND EXISTS (SELECT 1 FROM pg_attribute att
             WHERE att.attrelid = p_rel AND att.attnum = fk.conkey[j] AND NOT att.attnotnull) THEN
          fk_vals := fk_vals || jsonb_build_object(fk.conkey[j]::text, 'NULL'::text);
        END IF;
      END LOOP;
      CONTINUE;
    END IF;
    SELECT coalesce(string_agg(format('%I = %s', parent.attname, pg_get_expr(def.adbin, def.adrelid)), ' AND '), 'true')
      INTO matches
    FROM unnest(fk.conkey, fk.confkey) AS k(own, other)
    JOIN pg_attrdef def ON def.adrelid = p_rel AND def.adnum = k.own
    JOIN pg_attribute parent ON parent.attrelid = fk.parent AND parent.attnum = k.other;
    EXECUTE format('SELECT ARRAY[%s] FROM %s WHERE %s ORDER BY 1 OFFSET %s LIMIT 1',
      (SELECT string_agg(format('quote_literal(%I::text)', att.attname), ', ' ORDER BY k.o)
         FROM unnest(fk.confkey) WITH ORDINALITY AS k(attnum, o)
         JOIN pg_attribute att ON att.attrelid = fk.parent AND att.attnum = k.attnum),
      fk.parent, matches, p_n - 1) INTO parent_vals;
    IF parent_vals IS NULL THEN
      EXECUTE format('SELECT ARRAY[%s] FROM %s WHERE %s ORDER BY 1 LIMIT 1',
        (SELECT string_agg(format('quote_literal(%I::text)', att.attname), ', ' ORDER BY k.o)
           FROM unnest(fk.confkey) WITH ORDINALITY AS k(attnum, o)
           JOIN pg_attribute att ON att.attrelid = fk.parent AND att.attnum = k.attnum),
        fk.parent, matches) INTO parent_vals;
    END IF;
    IF parent_vals IS NULL THEN
      IF p_skip_empty AND EXISTS (SELECT 1 FROM pg_attribute att
           WHERE att.attrelid = p_rel AND att.attnum = ANY (fk.conkey) AND NOT att.attnotnull) THEN
        FOR j IN 1 .. cardinality(fk.conkey) LOOP
          IF NOT fk_vals ? fk.conkey[j]::text AND EXISTS (SELECT 1 FROM pg_attribute att
               WHERE att.attrelid = p_rel AND att.attnum = fk.conkey[j] AND NOT att.attnotnull) THEN
            fk_vals := fk_vals || jsonb_build_object(fk.conkey[j]::text, 'NULL'::text);
          END IF;
        END LOOP;
        CONTINUE;
      END IF;
      IF EXISTS (SELECT 1 FROM pg_attribute att WHERE att.attrelid = p_rel AND att.attnum = ANY (fk.conkey) AND att.attnotnull) THEN
        RETURN 'waiting';
      END IF;
      CONTINUE;
    END IF;
    FOR j IN 1 .. cardinality(fk.conkey) LOOP
      IF NOT fk_vals ? fk.conkey[j]::text THEN
        fk_vals := fk_vals || jsonb_build_object(fk.conkey[j]::text, parent_vals[j]);
      END IF;
    END LOOP;
  END LOOP;

  ncols := cardinality(cols);
  IF ncols = 0 THEN
    sql := format('INSERT INTO %s DEFAULT VALUES', p_rel);
  END IF;

  FOR attempt IN 1 .. 2000 LOOP
    IF ncols > 0 AND (attempt = 1 OR salt > 0 AND idx IS NULL) THEN
      cands := NULL; lens := '{}'; idx := '{}';
      FOR i IN 1 .. ncols LOOP
        c := ci_gate.candidates(p_rel, cols[i], p_n, salt);
        IF fk_vals ? cols[i]::text THEN
          c := ARRAY[(fk_vals ->> cols[i]::text) || '::' || format_type(
                 (SELECT atttypid FROM pg_attribute WHERE attrelid = p_rel AND attnum = cols[i]),
                 (SELECT atttypmod FROM pg_attribute WHERE attrelid = p_rel AND attnum = cols[i]))] || c;
        END IF;
        IF cardinality(c) = 0 THEN
          RETURN format('failed: no value for column %s', names[i]);
        END IF;
        lens := lens || cardinality(c);
        idx := idx || 1;
        cands := coalesce(cands, '{}') || to_jsonb(c)::text;
      END LOOP;
    END IF;
    IF ncols > 0 THEN
      sql := format('INSERT INTO %s (%s) VALUES (%s)', p_rel,
        (SELECT string_agg(quote_ident(x), ', ' ORDER BY o) FROM unnest(names) WITH ORDINALITY AS u(x, o)),
        (SELECT string_agg((cands[o]::jsonb) ->> (idx[o] - 1), ', ' ORDER BY o) FROM generate_series(1, ncols) AS o));
    END IF;
    BEGIN
      EXECUTE sql;
      RETURN 'seeded';
    EXCEPTION WHEN OTHERS THEN
      GET STACKED DIAGNOSTICS st = RETURNED_SQLSTATE, cname = CONSTRAINT_NAME, msg = MESSAGE_TEXT;
    END;
    IF st = '23514' AND ncols > 0 THEN
      con_cols := NULL;
      IF coalesce(cname, '') <> '' THEN
        SELECT con.conkey INTO con_cols FROM pg_constraint con WHERE con.conrelid = p_rel AND con.conname = cname;
      ELSE
        SELECT array_agg(att.attnum) INTO con_cols FROM pg_attribute att
        WHERE att.attrelid = p_rel AND att.attnum > 0 AND att.atttypid IN ('date'::regtype, 'timestamptz'::regtype, 'timestamp'::regtype);
      END IF;
      advanced := false;
      IF con_cols IS NOT NULL THEN
        FOR i IN 1 .. ncols LOOP
          IF cols[i] = ANY (con_cols) THEN
            IF idx[i] < lens[i] THEN
              idx[i] := idx[i] + 1; advanced := true; EXIT;
            ELSE
              idx[i] := 1;
            END IF;
          END IF;
        END LOOP;
      END IF;
      IF NOT advanced THEN RETURN format('failed: check %s (%s)', cname, msg); END IF;
    ELSIF st IN ('23505', '23P01') AND salt < 30 AND ncols > 0 THEN
      salt := salt + 10; idx := NULL;
    ELSIF st = '23503' THEN
      RETURN 'waiting';
    ELSE
      RETURN format('failed: %s %s', st, msg);
    END IF;
  END LOOP;
  RETURN 'failed: no combination of candidates passed the checks';
END
$$;

DO $$
DECLARE
  p record;
BEGIN
  FOR p IN
    SELECT n.nspname, c.relname
    FROM pg_partitioned_table pt
    JOIN pg_class c ON c.oid = pt.partrelid
    JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE pt.partstrat = 'r' AND n.nspname <> 'ci_gate'
      AND NOT EXISTS (SELECT 1 FROM pg_inherits i WHERE i.inhparent = c.oid)
  LOOP
    BEGIN
      EXECUTE format('CREATE TABLE %I.%I PARTITION OF %I.%I FOR VALUES FROM (%L) TO (%L)',
        p.nspname, p.relname || '_2026_10', p.nspname, p.relname, '2026-10-01 03:00:00+00', '2026-11-01 03:00:00+00');
    EXCEPTION WHEN OTHERS THEN
      RAISE NOTICE 'no seed partition for %.%: %', p.nspname, p.relname, SQLERRM;
    END;
  END LOOP;
END
$$;

BEGIN;
SET CONSTRAINTS ALL IMMEDIATE;

DO $$
DECLARE
  t record;
  pass int;
  progress boolean;
  skip_empty boolean := false;
  r text;
  n int;
BEGIN
  INSERT INTO ci_gate.seed_report (tbl) SELECT tbl FROM ci_gate.app_tables();
  FOR pass IN 1 .. 30 LOOP
    progress := false;
    FOR t IN SELECT a.rel, a.tbl, s.seeded FROM ci_gate.app_tables() a JOIN ci_gate.seed_report s USING (tbl)
             WHERE s.status IN ('pending', 'waiting', 'partial') LOOP
      n := t.seeded + 1;
      WHILE n <= 2 LOOP
        r := ci_gate.seed_row(t.rel, n, skip_empty);
        IF r = 'seeded' THEN
          UPDATE ci_gate.seed_report SET seeded = n, status = CASE WHEN n = 2 THEN 'seeded' ELSE 'partial' END, detail = NULL WHERE tbl = t.tbl;
          progress := true;
          n := n + 1;
        ELSIF r = 'waiting' THEN
          UPDATE ci_gate.seed_report SET status = CASE WHEN seeded > 0 THEN 'partial' ELSE 'waiting' END, detail = 'a parent table has no rows' WHERE tbl = t.tbl;
          EXIT;
        ELSE
          UPDATE ci_gate.seed_report SET status = CASE WHEN seeded > 0 THEN 'seeded' ELSE 'failed' END, detail = r WHERE tbl = t.tbl;
          EXIT;
        END IF;
      END LOOP;
    END LOOP;
    EXIT WHEN NOT progress AND skip_empty;
    skip_empty := skip_empty OR NOT progress;
  END LOOP;
  UPDATE ci_gate.seed_report SET status = 'seeded' WHERE status = 'partial' AND seeded > 0;
END
$$;


DO $$
BEGIN
  IF to_regclass('fiscal.issued_invoices') IS NOT NULL THEN
    UPDATE fiscal.issued_invoices SET environment = 'homologation' WHERE environment IS DISTINCT FROM 'homologation';
    IF EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'fiscal.invoices'::regclass AND attname = 'environment' AND NOT attisdropped) THEN
      EXECUTE $q$
        UPDATE fiscal.invoices i
        SET direction = 'issued', kind = 'nfe', series = coalesce(i.series, '1'), deleted_at = NULL, environment = 'homologation'
        WHERE EXISTS (SELECT 1 FROM fiscal.issued_invoices s WHERE s.invoice_id = i.id)
          AND (i.direction <> 'issued' OR i.environment IS DISTINCT FROM 'homologation')
      $q$;
    ELSE
      UPDATE fiscal.invoices i
      SET direction = 'issued', kind = 'nfe', series = coalesce(i.series, '1'), deleted_at = NULL
      WHERE EXISTS (SELECT 1 FROM fiscal.issued_invoices s WHERE s.invoice_id = i.id)
        AND i.direction <> 'issued';
    END IF;
  END IF;
END
$$;

UPDATE finance.sales s
SET contract_id = (SELECT a.contract_id FROM finance.sale_allocations a
                   WHERE a.sale_id = s.id AND a.ended_at IS NULL AND a.quantity = s.quantity);

COMMIT;
