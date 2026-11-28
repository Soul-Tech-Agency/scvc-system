#!/usr/bin/env bash
# Migration gate (docs/deploy/ci.md, "Migration gate").
#   1. Static rules for the migrations added since the base revision (backend/docs/production-data.md):
#      no committed migration edited or deleted, every new up has its down, every new up starts with
#      SET LOCAL lock_timeout (or is a lone -- no-transaction CONCURRENTLY statement); destructive
#      statements are flagged as warnings.
#   2. Upgrade: a fresh database gets the base revision's migrations (sqlx-cli, per crate, in the
#      order app's migrate() runs them), the generated seed (.github/migration-gate/autoseed.sql),
#      then this revision's migrations. Every seeded row and column must survive with the same
#      values, unless listed in .github/migration-gate/allow.txt. sqlx also refuses an applied
#      migration that was changed or removed, as at startup in production.
#   3. Down/up: on another fresh database (no seed), base then new migrations, revert the new ones
#      with their down files, apply them again: the schema must be identical.
# Usage: migration-gate.sh <base revision>
# Needs: DATABASE_SERVER_URL (postgres://user:pass@host:port, a superuser), SQLX (sqlx-cli built with
# the sqlx-toml feature), PG_CONTAINER (the Postgres container, for pg_dump of the same version),
# psql, git. Writes its report to migration-gate-out/.
set -euo pipefail

base="${1:?base revision}"
server="${DATABASE_SERVER_URL:?DATABASE_SERVER_URL}"
sqlx="${SQLX:-sqlx}"
container="${PG_CONTAINER:?PG_CONTAINER}"
root="$(git rev-parse --show-toplevel)"
gate="$root/.github/migration-gate"
out="$root/migration-gate-out"
summary="${GITHUB_STEP_SUMMARY:-/dev/null}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"
errors=0

err() { echo "::error${2:+ file=$2}::$1"; errors=$((errors + 1)); }
warn() { echo "::warning${2:+ file=$2}::$1"; }
psql_db() { psql -X -q -v ON_ERROR_STOP=1 "$server/$1" "${@:2}"; }

migration_order() {
  awk '/^async fn migrate\(/{f=1;next} f&&/^}/{exit} f' "$1/app/src/main.rs" \
    | sed -nE 's/.*sqlx::migrate!\(\).*/app/p; s/^ *([a-z_]+)::migrate\(.*/\1/p'
}

crate_dir() { if [ "$2" = app ]; then echo "$1/app"; else echo "$1/crates/$2"; fi; }

migrate_all() {
  local backend="$1" db="$2" crate dir
  for crate in $(migration_order "$backend"); do
    dir="$(crate_dir "$backend" "$crate")"
    [ -d "$dir/migrations" ] || continue
    (cd "$dir" && "$sqlx" migrate run --no-dotenv -D "$server/$db") > "$tmp/sqlx.log" 2>&1 || {
      cat "$tmp/sqlx.log"
      echo "::error::sqlx migrate run failed for $crate (${backend#"$tmp/"}) on $db."
      return 1
    }
  done
}

latest_version() {
  local dir="$1/migrations"
  if [ -d "$dir" ] && ls "$dir"/*.up.sql > /dev/null 2>&1; then
    ls "$dir"/*.up.sql | sed -E 's|.*/([0-9]+)_.*|\1|' | sort -n | tail -n 1
  else
    echo 0
  fi
}

recreate_db() {
  psql_db postgres -c "DROP DATABASE IF EXISTS $1 WITH (FORCE)" -c "CREATE DATABASE $1"
}

mkdir -p "$tmp/base"
git archive "$base" backend | tar -x -C "$tmp/base"
base_backend="$tmp/base/backend"
head_backend="$root/backend"
[ -n "$(migration_order "$base_backend")" ] || { echo "::error::Could not read the migration order from the base's backend/app/src/main.rs."; exit 1; }
[ -n "$(migration_order "$head_backend")" ] || { echo "::error::Could not read the migration order from backend/app/src/main.rs."; exit 1; }

echo "== 0. Every migrations folder is run by app's migrate()"
head_order=" $(migration_order "$head_backend" | tr '\n' ' ') "
for dir in "$head_backend"/app/migrations "$head_backend"/crates/*/migrations; do
  ls "$dir"/*.up.sql > /dev/null 2>&1 || continue
  crate_path="${dir%/migrations}"
  if [ "$crate_path" = "$head_backend/app" ]; then crate=app; else crate="${crate_path##*/}"; fi
  case "$head_order" in
    *" $crate "*) ;;
    *) err "backend/${dir#"$head_backend/"} has migrations but app/src/main.rs migrate() does not run them: the gate and production would skip them." ;;
  esac
done

echo "== 1. Static rules for the migrations added since $base"
mig_paths=(':(glob)backend/app/migrations/**' ':(glob)backend/crates/*/migrations/**')
git diff --name-status --no-renames "$base" HEAD -- "${mig_paths[@]}" > "$out/changed-migrations.txt"
new_ups=()
while IFS=$'\t' read -r status path; do
  case "$status" in
    M) err "Committed migration edited: $path. A migration is never changed once committed; write a new one." "$path" ;;
    D) err "Committed migration deleted: $path. sqlx refuses to start when an applied migration is missing." "$path" ;;
    A) case "$path" in
         *.up.sql) new_ups+=("$path") ;;
         *.down.sql | */.gitkeep) ;;
         *) err "File in a migrations folder that is not a migration (*.up.sql, *.down.sql or .gitkeep): $path. sqlx would read or reject it." "$path" ;;
       esac ;;
  esac
done < "$out/changed-migrations.txt"

for path in "${new_ups[@]}"; do
  down="${path%.up.sql}.down.sql"
  [ -f "$root/$down" ] || err "New migration without its down file: $down." "$path"
  version="$(basename "$path" | sed -nE 's/^([0-9]+)_.*/\1/p')"
  base_latest="$(latest_version "$tmp/base/${path%/migrations/*}")"
  rel_crate="${path%/migrations/*}"
  if [ -z "$version" ]; then
    err "Migration file name does not start with a version number: $path." "$path"
  elif [ "$version" -le "$base_latest" ]; then
    err "New migration $version is not newer than the base's latest migration of ${rel_crate#backend/} ($base_latest): give it a version after $base_latest." "$path"
  fi
  first="$(awk 'NF{print; exit}' "$root/$path")"
  if [ "$first" = "-- no-transaction" ]; then
    grep -qi 'CONCURRENTLY' "$root/$path" || err "A -- no-transaction migration holds only a CREATE/DROP INDEX CONCURRENTLY statement." "$path"
    ! grep -qiE '^[[:space:]]*SET ' "$root/$path" || err "A -- no-transaction migration has no SET (one statement only)." "$path"
  else
    first_stmt="$(awk '!/^[[:space:]]*(--.*)?$/{print; exit}' "$root/$path")"
    echo "$first_stmt" | grep -qiE "^SET LOCAL lock_timeout" || err "New migration does not start with SET LOCAL lock_timeout = '5s'." "$path"
  fi
  lines="$(grep -niE '\b(DROP[[:space:]]+(TABLE|COLUMN|SCHEMA|TYPE)|RENAME[[:space:]]+(TO|COLUMN)|ALTER[[:space:]]+COLUMN[^;]*[[:space:]]TYPE[[:space:]]|SET[[:space:]]+NOT[[:space:]]+NULL|TRUNCATE|DELETE[[:space:]]+FROM|UPDATE[[:space:]]+[a-z_]+\.[a-z_]+[[:space:]]+SET|CREATE[[:space:]]+UNIQUE[[:space:]]+INDEX|ADD[[:space:]]+CONSTRAINT[^;]*UNIQUE)' "$root/$path" | grep -vE '^[0-9]+:[[:space:]]*--' | cut -d: -f1 | paste -sd, - || true)"
  if [ -n "$lines" ]; then
    warn "Possibly destructive or narrowing statements on lines $lines: they need the user's approval when they touch existing rows (backend/docs/production-data.md)." "$path"
  fi
done
echo "New migrations since the base: ${#new_ups[@]}."
{
  echo "### Migration gate"
  echo "- Base revision: \`$base\`; new migrations: ${#new_ups[@]}."
} >> "$summary"

echo "== 2. Upgrade a seeded database from the base revision"
recreate_db gate_upgrade
migrate_all "$base_backend" gate_upgrade
psql_db gate_upgrade -f "$gate/autoseed.sql" > "$out/autoseed.log" 2>&1 || { cat "$out/autoseed.log"; echo "::error::The seed failed."; exit 1; }
psql_db gate_upgrade -v phase=before -f "$gate/snapshot.sql" > /dev/null
psql_db gate_upgrade -c "\\copy (SELECT tbl, seeded, status, coalesce(detail, '') FROM ci_gate.seed_report ORDER BY tbl) TO '$out/seed-report.tsv'"
seeded_tables="$(awk -F'\t' '$3=="seeded"' "$out/seed-report.tsv" | wc -l)"
all_tables="$(wc -l < "$out/seed-report.tsv")"
seeded_rows="$(awk -F'\t' '{s+=$2} END {print s+0}' "$out/seed-report.tsv")"
echo "Seed: $seeded_tables of $all_tables tables, $seeded_rows rows (unseeded tables in seed-report.tsv)."
echo "- Seed (base schema): $seeded_tables of $all_tables tables seeded, $seeded_rows rows; the tables not seeded are in the artifact (seed-report.tsv)." >> "$summary"
awk -F'\t' '$1=="party.companies" && $3=="seeded"' "$out/seed-report.tsv" | grep -q . \
  || err "The seed did not fill party.companies on the base schema: the upgrade check would run on an empty tenant."

if ! migrate_all "$head_backend" gate_upgrade; then
  err "This revision's migrations failed on the seeded base database (see the sqlx output above)."
  exit 1
fi
psql_db gate_upgrade -v phase=after -f "$gate/snapshot.sql" > /dev/null

psql_db gate_upgrade -c "DROP TABLE IF EXISTS ci_gate.allow" -c "CREATE TABLE ci_gate.allow (object text PRIMARY KEY)"
grep -vE '^[[:space:]]*(#|$)' "$gate/allow.txt" 2>/dev/null | awk '{print $1}' | sort -u > "$tmp/allow" || true
psql_db gate_upgrade -c "\\copy ci_gate.allow FROM '$tmp/allow'"
psql_db gate_upgrade -f "$gate/compare.sql" | tee "$out/findings.txt"
blocking="$(psql -X -tA "$server/gate_upgrade" -c "SELECT count(*) FROM ci_gate.findings WHERE blocking AND NOT allowed")"
psql -X -tA -F ' ' "$server/gate_upgrade" -c "SELECT object, detail FROM ci_gate.findings WHERE NOT blocking AND NOT allowed ORDER BY object" > "$tmp/widened"
while IFS=' ' read -r object detail; do
  [ -n "$object" ] && warn "Column type widened (no approval needed, backend/docs/production-data.md): $object $detail"
done < "$tmp/widened"
if [ "$blocking" != "0" ]; then
  err "$blocking seeded row(s) or column(s) were lost or changed by the new migrations (findings above). If the user approved it, list the object in .github/migration-gate/allow.txt in the same change."
  echo "- Upgrade: **$blocking blocking finding(s)** (findings.txt)." >> "$summary"
else
  echo "- Upgrade: every seeded row and column kept its values." >> "$summary"
fi

echo "== 3. Down/up of the new migrations"
if [ "${#new_ups[@]}" -eq 0 ]; then
  echo "No new migrations: nothing to revert."
  echo "- Down/up: no new migrations." >> "$summary"
else
  recreate_db gate_downup
  migrate_all "$base_backend" gate_downup
  migrate_all "$head_backend" gate_downup
  dump() { docker exec "$container" pg_dump -U postgres --schema-only --no-owner --no-privileges -d gate_downup | grep -vE '^(--|SET |SELECT pg_catalog.set_config|\\(un)?restrict )'; }
  dump > "$out/schema-up.sql"
  order="$(migration_order "$head_backend" | tac)"
  for crate in $order; do
    dir="$(crate_dir "$head_backend" "$crate")"
    [ -d "$dir/migrations" ] || continue
    target="$(latest_version "$(crate_dir "$base_backend" "$crate")")"
    if [ "$(latest_version "$dir")" != "$target" ]; then
      (cd "$dir" && "$sqlx" migrate revert --no-dotenv -D "$server/gate_downup" --target-version "$target") > "$tmp/sqlx.log" 2>&1 || {
        cat "$tmp/sqlx.log"; err "Reverting the new migrations of $crate failed (their down files)."
      }
    fi
  done
  migrate_all "$head_backend" gate_downup
  dump > "$out/schema-down-up.sql"
  if diff -u "$out/schema-up.sql" "$out/schema-down-up.sql" > "$out/schema-down-up.diff"; then
    echo "- Down/up: reverting and reapplying the new migrations gives the same schema." >> "$summary"
  else
    head -n 80 "$out/schema-down-up.diff"
    err "Reverting and reapplying the new migrations changes the schema (schema-down-up.diff): a down file does not undo its up."
    echo "- Down/up: **schema differs** (schema-down-up.diff)." >> "$summary"
  fi
fi

echo "== 4. Seed coverage of this revision's schema"
recreate_db gate_head
migrate_all "$head_backend" gate_head
psql_db gate_head -f "$gate/autoseed.sql" > "$out/autoseed-head.log" 2>&1 || { cat "$out/autoseed-head.log"; echo "::error::The seed failed on this revision's schema."; exit 1; }
psql_db gate_head -c "\\copy (SELECT tbl, seeded, status, coalesce(detail, '') FROM ci_gate.seed_report ORDER BY tbl) TO '$out/seed-report-head.tsv'"
head_seeded="$(awk -F'\t' '$3=="seeded"' "$out/seed-report-head.tsv" | wc -l)"
head_tables="$(wc -l < "$out/seed-report-head.tsv")"
floor="$(grep -vE '^[[:space:]]*(#|$)' "$gate/seed-floor" | head -n 1 | tr -d '[:space:]')"
echo "Seed (this revision): $head_seeded of $head_tables tables; floor $floor."
echo "- Seed (this revision's schema): $head_seeded of $head_tables tables seeded; committed floor $floor (.github/migration-gate/seed-floor)." >> "$summary"
[ "$head_seeded" -ge "$floor" ] || err "The seed fills $head_seeded tables on this revision's schema, below the committed floor of $floor (.github/migration-gate/seed-floor)."
awk -F'\t' '$1=="party.companies" && $3=="seeded"' "$out/seed-report-head.tsv" | grep -q . \
  || err "The seed did not fill party.companies on this revision's schema."
awk -F'\t' 'NR==FNR { if ($3=="seeded") base[$1]=1; next } ($1 in base) && $3!="seeded" { print $1 "\t" $4 }' \
  "$out/seed-report.tsv" "$out/seed-report-head.tsv" > "$out/seed-lost.tsv"
while IFS=$'\t' read -r tbl why; do
  err "Table $tbl is seeded on the base schema but no longer on this revision's ($why): the new migrations made it unseedable, so its data is no longer checked. Adjust .github/migration-gate/autoseed.sql."
done < "$out/seed-lost.tsv"

if [ "$errors" -gt 0 ]; then
  echo "Migration gate: $errors error(s)."
  exit 1
fi
echo "Migration gate: passed."
