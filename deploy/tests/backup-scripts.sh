#!/bin/sh
# Tests of the backup services in deploy/docker-compose.yml, without Docker, R2 or production:
# the scripts are taken from the rendered compose and run against a throwaway PostgreSQL cluster,
# an "aws s3" test double over a local folder and rclone local remotes.
# Needs: docker compose (only "config"), jq, openssl, curl, busybox (the shell of both images), rclone 1.75, and PG_BIN with initdb, pg_ctl,
# postgres, psql and pg_dump (PostgreSQL 16). ITBM_DIR holds backup.sh and hooks.sh of
# itbm/postgresql-backup-s3 v1.4.0 (downloaded when unset).
# date, awk, grep, sed and the other text tools are busybox applets, as in the images: the rclone image is
# busybox only; the itbm image adds GNU coreutils, so only its awk, grep, sed and gzip are busybox.
# Usage: PG_BIN=/usr/lib/postgresql/16/bin RCLONE=rclone sh deploy/tests/backup-scripts.sh
set -eu

here=$(cd "$(dirname "$0")" && pwd)
deploy=$(dirname "$here")
rclone_bin=${RCLONE:-rclone}
pg_bin=${PG_BIN:?set PG_BIN to a folder with initdb, pg_ctl, postgres, psql and pg_dump}
tmp=$(mktemp -d)
port=${PG_TEST_PORT:-55499}
failures=0

cleanup() {
  "$pg_bin/pg_ctl" -D "$tmp/pgdata" -m immediate stop > /dev/null 2>&1 || true
  rm -rf "$tmp"
}
trap cleanup EXIT

ok() { echo "ok   - $1"; }
not_ok() { echo "FAIL - $1"; failures=$((failures + 1)); }
check() { name=$1; shift; if "$@" > "$tmp/last" 2>&1; then ok "$name"; else not_ok "$name"; sed 's/^/       /' "$tmp/last"; fi; }
check_fails() { name=$1; shift; if "$@" > "$tmp/last" 2>&1; then not_ok "$name (it succeeded)"; sed 's/^/       /' "$tmp/last"; else ok "$name"; fi; }
has() { grep -q -- "$1" "$tmp/last"; }

# --- the compose renders and the scripts come out of it ---------------------------------------------
sed -E 's/^([A-Z0-9_]+)=$/\1=test-\1/' "$deploy/env.example" > "$tmp/env"
docker compose --env-file "$tmp/env" -f "$deploy/docker-compose.yml" config --format json > "$tmp/compose.json"
for name in backup-db-script backup-files-script backup-role-sql; do
  jq -r --arg n "$name" '.configs[$n].content' "$tmp/compose.json" | sed 's/\$\$/$/g' > "$tmp/$name"
done
compose_service() { jq --arg s "$1" '.services[$s]' "$tmp/compose.json"; }

# --- static contract ------------------------------------------------------------------------------------
for service in backup backup-files backup-role; do
  for name in BACKUP_FILE DROP_DATABASE CREATE_DATABASE HOOK_ S3_SSL_VERIFY POSTGRES_EXTRA_OPTS POSTGRES_EXTRA_DUMP_OPTS DELETE_OLDER_THAN; do
    if compose_service "$service" | jq -e --arg n "$name" '.environment // {} | keys | any(startswith($n))' > /dev/null; then
      not_ok "$service does not map $name"
    else
      ok "$service does not map $name"
    fi
  done
done
check "backup dumps as the read-only role backup" jq -e '.services.backup.environment.POSTGRES_USER == "backup"' "$tmp/compose.json"
# the backup before each deploy: the api waits for it, it needs the role and the database, and it is the same dump as the scheduled one
check "the api waits for a completed pre-deploy backup" jq -e '.services.api.depends_on["backup-predeploy"] == {condition: "service_completed_successfully", required: true}' "$tmp/compose.json"
check "the pre-deploy backup waits for postgres and for backup-role" jq -e '.services["backup-predeploy"].depends_on == {postgres: {condition: "service_healthy", required: true}, "backup-role": {condition: "service_completed_successfully", required: true}}' "$tmp/compose.json"
check "the pre-deploy backup runs once and is not restarted" jq -e '.services["backup-predeploy"].restart == "no"' "$tmp/compose.json"
check "the pre-deploy backup has a time limit" jq -e '.services["backup-predeploy"].entrypoint[0:3] == ["timeout", "-k", "30"] and .services["backup-predeploy"].entrypoint[3] == "900"' "$tmp/compose.json"
check "the pre-deploy backup uses the same image, script and read-only role as backup" jq -e '.services["backup-predeploy"] as $p | .services.backup as $b | $p.image == $b.image and $p.configs == $b.configs and $p.environment.POSTGRES_USER == "backup" and $p.environment.S3_BUCKET == $b.environment.S3_BUCKET and $p.command[0] == "predeploy"' "$tmp/compose.json"
check "the pre-deploy backup does not ping the schedule monitor" jq -e '.services["backup-predeploy"].environment.HEARTBEAT_URL == ""' "$tmp/compose.json"
check "the pre-deploy backup never gets the database owner password" jq -e '.services["backup-predeploy"].environment | to_entries | all(.value != "test-POSTGRES_PASSWORD")' "$tmp/compose.json"
check "the pre-deploy backup has no fixed container name (no clash with scvc-backup)" jq -e '.services["backup-predeploy"].container_name == null' "$tmp/compose.json"
for service in backup backup-files; do
  check "$service never gets the database owner password" jq -e --arg s "$service" '.services[$s].environment | to_entries | all(.value != "test-POSTGRES_PASSWORD")' "$tmp/compose.json"
done
missing=$(grep -v '^ *#' "$deploy/docker-compose.yml" | grep -o '\${[A-Z0-9_]*:?' | sed 's/^\${//; s/:?$//' | sort -u | while read -r name; do grep -q "^$name=" "$deploy/env.example" || echo "$name"; done)
if [ -z "$missing" ]; then ok "every required variable is in env.example"; else not_ok "required variables missing from env.example: $missing"; fi
for script in backup-db-script backup-files-script; do
  if command -v shellcheck > /dev/null; then check "shellcheck $script" shellcheck -s sh "$tmp/$script"; fi
  check "sh -n $script" sh -n "$tmp/$script"
done

# --- postgres: role, backup, guards, prune and restore --------------------------------------------------
mkdir -p "$tmp/bin" "$tmp/s3/bucket/scvc" "$tmp/img"
printf 'owner-pw\n' > "$tmp/pw"
"$pg_bin/initdb" -D "$tmp/pgdata" -U scvc --pwfile="$tmp/pw" --auth=scram-sha-256 > /dev/null
"$pg_bin/pg_ctl" -D "$tmp/pgdata" -o "-p $port -k $tmp -c listen_addresses=127.0.0.1" -l "$tmp/pg.log" -w start > /dev/null
busybox=$(command -v busybox)
for applet in sh awk grep sed gzip gunzip; do ln -s "$busybox" "$tmp/bin/$applet"; done
mkdir -p "$tmp/bb" "$tmp/run-db" "$tmp/run-files"
for applet in sh date awk grep sed sort wc head tail cut cat mkdir rm tr basename dirname sleep printf wget; do ln -s "$busybox" "$tmp/bb/$applet"; done
for applet in date awk grep sed sort wc head cut; do
  [ "$(readlink "$tmp/bb/$applet")" = "$busybox" ] || { echo "busybox has no $applet"; exit 1; }
done
export PATH="$tmp/bin:$pg_bin:$PATH"
owner() { PGHOST=127.0.0.1 PGPORT=$port PGUSER=scvc PGPASSWORD=owner-pw psql -X -q -v ON_ERROR_STOP=1 "$@"; }
owner -d postgres -c "CREATE DATABASE scvc"
owner -d scvc -c "CREATE SCHEMA app; CREATE TABLE app.item (id bigserial PRIMARY KEY, v text); INSERT INTO app.item (v) SELECT md5(g::text) FROM generate_series(1, 3000) g; CREATE TABLE public.ref (id int PRIMARY KEY, item bigint REFERENCES app.item (id)); INSERT INTO public.ref VALUES (1, 1), (2, 2); CREATE VIEW app.v AS SELECT * FROM app.item"

role() { PGHOST=127.0.0.1 PGPORT=$port PGUSER=scvc PGDATABASE=scvc PGPASSWORD=owner-pw BACKUP_POSTGRES_PASSWORD=$1 psql -X -q -v ON_ERROR_STOP=1 -f "$tmp/backup-role-sql"; }
check "backup-role creates the role" role first-pw
check "backup-role runs again and changes the password" role reader-pw
reader() { PGHOST=127.0.0.1 PGPORT=$port PGUSER=backup PGPASSWORD=reader-pw psql -X -q -v ON_ERROR_STOP=1 "$@"; }
check "the role backup reads every table" reader -d scvc -Atc "SELECT count(*) FROM app.item"
check_fails "the role backup cannot write" reader -d scvc -c "SET default_transaction_read_only = off" -c "INSERT INTO public.ref VALUES (3, 3)"
check_fails "the role backup cannot create a database" reader -d postgres -c "SET default_transaction_read_only = off" -c "CREATE DATABASE x"

cat > "$tmp/bin/aws" <<'EOF'
#!/bin/sh
while [ $# -gt 0 ]; do case "$1" in --endpoint-url) shift 2 ;; s3) shift; break ;; *) shift ;; esac; done
cmd=$1; shift
path() { echo "$FAKE_S3/${1#s3://}"; }
case "$cmd" in
  cp) case "$1" in
        s3://*) cp "$(path "$1")" "$2" ;;
        *) mkdir -p "$(dirname "$(path "$2")")"; cp "$1" "$(path "$2")" ;;
      esac ;;
  ls) d=$(path "$1"); found=1
      for f in "$d"*; do
        [ -f "$f" ] || continue
        case "$f" in *.locked) continue ;; esac
        found=0; printf '%s %10s %s\n' "$(date -r "$f" '+%Y-%m-%d %H:%M:%S')" "$(stat -c %s "$f")" "$(basename "$f")"
      done
      exit $found ;;
  rm) f=$(path "$1"); if [ -e "$f.locked" ]; then echo "AccessDenied: object locked" >&2; exit 1; fi; rm "$f" ;;
esac
EOF
chmod +x "$tmp/bin/aws"
if [ -n "${ITBM_DIR:-}" ]; then
  cp "$ITBM_DIR/backup.sh" "$ITBM_DIR/hooks.sh" "$tmp/img/"
else
  for f in backup.sh hooks.sh; do curl -fsSL "https://raw.githubusercontent.com/itbm/postgresql-backup-s3/v1.4.0/$f" -o "$tmp/img/$f"; done
fi
# The image's backup.sh writes to fixed paths under /tmp (dump.sql.gz, s3-listing). In the container that is private; on a shared host
# two test runs (or another user's file) would collide, so the test copy points them at this run's own folder.
mkdir -p "$tmp/imgtmp"
sed -i "s|/tmp/|$tmp/imgtmp/|g" "$tmp/img/backup.sh"

printf '#!/bin/sh\nfor a in "$@"; do last=$a; done\necho "$last" >> "$HEARTBEAT_LOG"\n' > "$tmp/bin/curl"
chmod +x "$tmp/bin/curl"
export HEARTBEAT_LOG="$tmp/heartbeats"

db_env() {
  env FAKE_S3="$tmp/s3" BACKUP_IMAGE_DIR="$tmp/img/" BACKUP_TMP="$tmp/run-db" \
    POSTGRES_HOST=127.0.0.1 POSTGRES_PORT=$port POSTGRES_DATABASE=scvc POSTGRES_USER=backup POSTGRES_PASSWORD=reader-pw \
    POSTGRES_EXTRA_OPTS= POSTGRES_EXTRA_DUMP_OPTS= USE_CUSTOM_FORMAT=no COMPRESSION_CMD=gzip S3_SSL_VERIFY=yes HOOKS_DIR="$tmp/hooks" \
    HOOK_PRE_BACKUP_URL='**None**' HOOK_POST_BACKUP_URL='**None**' HOOK_BACKUP_ERROR_URL='**None**' HOOK_ALLOW_HTTP=no HOOK_INHERIT_ENV=no \
    S3_ENDPOINT=https://r2.invalid S3_REGION=auto S3_BUCKET=bucket S3_PREFIX=scvc S3_ACCESS_KEY_ID=k S3_SECRET_ACCESS_KEY=s \
    ENCRYPTION_PASSWORD=db-passphrase SCHEDULE='0 6 * * *' KEEP_DAYS=30 KEEP_MIN=2 MIN_SIZE_PERCENT=50 HEARTBEAT_URL=https://hc.invalid/db "$@"
}
db() { db_env sh "$tmp/backup-db-script" "$@"; }
dumps() { find "$tmp/s3/bucket/scvc" -name 'scvc_*.enc' | sort; }
markers() { find "$tmp/s3/bucket/scvc" -name '*.rejected' | wc -l; }

check "postgres backup once" db once
check "a good run pings the heartbeat" grep -qx 'https://hc.invalid/db' "$HEARTBEAT_LOG"
newest=$(dumps | tail -n 1)
check "the dump decrypts with the passphrase and has the data" sh -c "openssl enc -aes-256-cbc -d -pbkdf2 -iter 100000 -in '$newest' -pass pass:db-passphrase | gunzip -c | grep -q 'COPY app.item'"

old() { head -c "$2" /dev/urandom > "$tmp/s3/bucket/scvc/scvc_$1.sql.gz.enc"; }
size=$(stat -c %s "$newest")
old 2020-01-01T06:00:00Z 1000; old 2020-01-02T06:00:00Z 1000; old 2020-01-03T06:00:00Z 1000
old 2020-01-04T06:00:00Z 1000; old 2020-01-05T06:00:00Z $((size * 3)); old 2020-01-06T06:00:00Z "$size"
: > "$tmp/s3/bucket/scvc/scvc_2020-01-03T06:00:00Z.sql.gz.enc.locked"
printf x > "$tmp/s3/bucket/scvc/unrelated.txt"
sleep 1
check_fails "an old dump much bigger than the new one is kept and the run fails" db once
has "kept scvc_2020-01-05T06:00:00Z" && ok "the log names the kept dump" || not_ok "the log names the kept dump"
has "could not delete scvc_2020-01-03T06:00:00Z" && ok "a locked dump is reported" || not_ok "a locked dump is reported"
check "a failed run pings the heartbeat with /fail" grep -qx 'https://hc.invalid/db/fail' "$HEARTBEAT_LOG"
[ ! -e "$tmp/s3/bucket/scvc/scvc_2020-01-01T06:00:00Z.sql.gz.enc" ] && ok "dumps older than KEEP_DAYS are removed" || not_ok "dumps older than KEEP_DAYS are removed"
[ -e "$tmp/s3/bucket/scvc/unrelated.txt" ] && ok "files that are not dumps are never removed" || not_ok "files that are not dumps are never removed"
rm "$tmp/s3/bucket/scvc/scvc_2020-01-03T06:00:00Z.sql.gz.enc.locked"
sleep 1
check "once force removes the big old dump" db once force
[ ! -e "$tmp/s3/bucket/scvc/scvc_2020-01-05T06:00:00Z.sql.gz.enc" ] && ok "the big old dump is gone after force" || not_ok "the big old dump is gone after force"
sleep 1
check "a run with every dump past KEEP_DAYS" db_env KEEP_DAYS=0 sh "$tmp/backup-db-script" once
[ "$(dumps | wc -l)" -eq 2 ] && ok "the KEEP_MIN newest dumps are never removed by age" || not_ok "the KEEP_MIN newest dumps are never removed by age"

owner -d scvc -c "TRUNCATE app.item CASCADE"
sleep 1
before=$(dumps | wc -l)
check_fails "a dump under MIN_SIZE_PERCENT of the previous one fails" db once
has "under 50% of the previous good one" && ok "the shrink is explained in the log" || not_ok "the shrink is explained in the log"
[ "$(dumps | wc -l)" -eq $((before + 1)) ] && ok "the shrunk dump is kept and nothing is removed" || not_ok "the shrunk dump is kept and nothing is removed"
small=$(dumps | tail -n 1)
rm "$small"
owner -d scvc -c "INSERT INTO app.item (v) SELECT md5(g::text) FROM generate_series(1, 3000) g; INSERT INTO public.ref VALUES (1, (SELECT min(id) FROM app.item))"

sleep 30 & sleeper=$!
mkdir "$tmp/run-db/backup-db.lock"; echo "$sleeper" > "$tmp/run-db/backup-db.lock/pid"
: > "$HEARTBEAT_LOG"
check_fails "a second run while one is going refuses to start" db once
has "another backup or restore is running" && ok "the lock is explained" || not_ok "the lock is explained"
check "a run refused by the lock pings the heartbeat with /fail" grep -qx 'https://hc.invalid/db/fail' "$HEARTBEAT_LOG"
kill "$sleeper" 2> /dev/null || true; wait "$sleeper" 2> /dev/null || true
check "a stale lock is taken over" db once
mkdir "$tmp/run-db/backup-db.lock"; echo 999999 > "$tmp/run-db/backup-db.lock/pid"
sleep 1
check "a lock held by the script's own pid is taken over" db_env sh -c 'echo $$ > "$BACKUP_TMP/backup-db.lock/pid"; exec sh "$0" once' "$tmp/backup-db-script"
[ ! -e "$tmp/run-db/backup-db.lock" ] && ok "the lock is released after the run" || not_ok "the lock is released after the run"

# --- the backup before each deploy: ok lets the api start, any failure stops it --------------------------
# (what Compose then does with the exit code is service_completed_successfully, checked in the static contract)
before=$(dumps | wc -l)
: > "$HEARTBEAT_LOG"
sleep 1
check "pre-deploy backup ok" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" predeploy
has "pre-deploy backup: start" && has "postgres backup: ok" && has "pre-deploy backup: ok, dump scvc_" && ok "the ok run says so in the log" || not_ok "the ok run says so in the log"
[ "$(dumps | wc -l)" -eq $((before + 1)) ] && ok "the pre-deploy backup stored one new dump" || not_ok "the pre-deploy backup stored one new dump"
[ ! -s "$HEARTBEAT_LOG" ] && ok "the pre-deploy backup pings no monitor" || not_ok "the pre-deploy backup pings no monitor"
newest_pre=$(dumps | tail -n 1)
check "the pre-deploy dump decrypts and has the data" sh -c "openssl enc -aes-256-cbc -d -pbkdf2 -iter 100000 -in '$newest_pre' -pass pass:db-passphrase | gunzip | grep -q 'CREATE TABLE app.item'"
before=$(dumps | wc -l)
check_fails "pre-deploy backup fails when the database refuses the role" db_env HEARTBEAT_URL= POSTGRES_PASSWORD=wrong sh "$tmp/backup-db-script" predeploy
has "pre-deploy backup: FAILED" && has "NOT started" && ok "a failed run says the api is not started" || not_ok "a failed run says the api is not started"
[ "$(dumps | wc -l)" -eq "$before" ] && ok "a failed pre-deploy backup stores nothing" || not_ok "a failed pre-deploy backup stores nothing"
check_fails "pre-deploy backup fails when the bucket cannot be written" db_env HEARTBEAT_URL= FAKE_S3=/dev/null/nope sh "$tmp/backup-db-script" predeploy
has "pre-deploy backup: FAILED" && ok "an upload failure is a failure" || not_ok "an upload failure is a failure"
mkdir "$tmp/slowbin"; printf '#!/bin/sh\nsleep 30\n' > "$tmp/slowbin/pg_dump"; chmod +x "$tmp/slowbin/pg_dump"
check_fails "pre-deploy backup that outlives its time limit fails" db_env HEARTBEAT_URL= PATH="$tmp/slowbin:$PATH" timeout -k 5 3 sh "$tmp/backup-db-script" predeploy
[ "$(dumps | wc -l)" -eq "$before" ] && ok "a timed out pre-deploy backup stores nothing" || not_ok "a timed out pre-deploy backup stores nothing"
# the stopped container keeps its /tmp: a lock left by a killed run must not block the next deploy
check "the next pre-deploy backup takes over the lock a timeout left behind" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" predeploy
before=$(dumps | wc -l)
today_utc=$(date -u +%Y-%m-%d)
: > "$HEARTBEAT_LOG"
check "the emergency escape (today's UTC date) skips the backup, loudly" db_env HEARTBEAT_URL= PREDEPLOY_ALERT_URL=https://hc.invalid/db BACKUP_PREDEPLOY_SKIP="$today_utc" sh "$tmp/backup-db-script" predeploy
has "SKIPPED by escape ($today_utc)" && has "NO fresh backup" && ok "the skip is logged as such" || not_ok "the skip is logged as such"
check "using the skip escape pings /fail on the monitor" grep -qx 'https://hc.invalid/db/fail' "$HEARTBEAT_LOG"
[ "$(dumps | wc -l)" -eq "$before" ] && ok "a skipped pre-deploy backup stores nothing" || not_ok "a skipped pre-deploy backup stores nothing"
check_fails "an ignored skip value runs the backup (and fails here: wrong password)" db_env HEARTBEAT_URL= BACKUP_PREDEPLOY_SKIP=true POSTGRES_PASSWORD=wrong sh "$tmp/backup-db-script" predeploy
has "BACKUP_PREDEPLOY_SKIP escape ignored: value must be today's UTC date" && has "pre-deploy backup: FAILED" && ok "yes/true are logged as ignored and the backup still runs" || not_ok "yes/true are logged as ignored and the backup still runs"
check_fails "the old value yes no longer skips" db_env HEARTBEAT_URL= BACKUP_PREDEPLOY_SKIP=yes POSTGRES_PASSWORD=wrong sh "$tmp/backup-db-script" predeploy
check_fails "a stale date does not skip" db_env HEARTBEAT_URL= BACKUP_PREDEPLOY_SKIP=2020-01-01 POSTGRES_PASSWORD=wrong sh "$tmp/backup-db-script" predeploy
# the scheduled run holds its lock in its own container: a pre-deploy backup does not wait for it nor fail because of it
mkdir -p "$tmp/run-other/backup-db.lock"; sleep 30 & other=$!; echo "$other" > "$tmp/run-other/backup-db.lock/pid"
check "a scheduled run in another container does not block the pre-deploy backup" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" predeploy
kill "$other" 2> /dev/null || true; wait "$other" 2> /dev/null || true
# the size guard bars the deploy; "predeploy force" accepts the smaller dump once
check "timeout -k works in busybox (the applet of the pinned image's shell, same flags as GNU)" sh -c "'$busybox' timeout -k 1 1 true && ! '$busybox' timeout -k 1 1 sleep 5"
# the guard compares the two newest dumps by name: the big "previous" one is stamped now, the new dump a few seconds later
bigstamp=$(date -u +%Y-%m-%dT%H:%M:%SZ)
bigdump="$tmp/s3/bucket/scvc/scvc_$bigstamp.sql.gz.enc"
sleep 2
head -c 20000000 /dev/zero > "$bigdump"
before=$(dumps | wc -l)
check_fails "pre-deploy backup is barred by the size guard" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" predeploy
has "is under 50% of the previous good one" && has "pre-deploy backup: FAILED" && has "NOT started" && ok "the guard is explained and the api is not started" || not_ok "the guard is explained and the api is not started"
has "could not be validated" && ok "the failure says the uploaded dump is not trusted" || not_ok "the failure says the uploaded dump is not trusted"
has "is marked rejected" && ok "the log says the dump is marked rejected" || not_ok "the log says the dump is marked rejected"
check "the barred dump got a .rejected marker beside it" test "$(markers)" -ge 1
check "the marker says why" sh -c "cat \"\$(find \"$tmp/s3/bucket/scvc\" -name '*.rejected' | head -n 1)\" | grep -q 'under 50%'"
m_before=$(markers)
# the escapes count only with today's UTC date: "force" or another date is ignored (the guard still bars), today's date works
sleep 1
check_fails "a literal 'force' no longer counts as the escape" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" predeploy force
has "escape ignored: value must be today's UTC date" && has "pre-deploy backup: FAILED" && ok "the ignored escape is logged and the guard still bars" || not_ok "the ignored escape is logged and the guard still bars"
[ "$(markers)" -eq $((m_before + 1)) ] && ok "a second try with the same small database is barred again and marked too (the first small dump is not the reference)" || not_ok "a second try with the same small database is barred again and marked too"
sleep 1
check_fails "another date does not count as the escape" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" predeploy 2020-01-01
has "escape ignored: value must be today's UTC date" && ok "a stale date is logged as ignored" || not_ok "a stale date is logged as ignored"
m_force=$(markers)
: > "$HEARTBEAT_LOG"
sleep 1
check "predeploy with today's date accepts the smaller dump once" db_env HEARTBEAT_URL= PREDEPLOY_ALERT_URL=https://hc.invalid/db sh "$tmp/backup-db-script" predeploy "$today_utc"
has "pre-deploy backup: FORCED by escape ($today_utc)" && has "pre-deploy backup: ok, dump scvc_" && ok "the forced run is loud and says the update goes on" || not_ok "the forced run is loud and says the update goes on"
check "using the force escape pings /fail on the monitor" grep -qx 'https://hc.invalid/db/fail' "$HEARTBEAT_LOG"
[ "$(markers)" -eq "$m_force" ] && ok "a forced run is not marked rejected" || not_ok "a forced run is not marked rejected"
rm -f "$bigdump"
: > "$HEARTBEAT_LOG"
check "a normal pre-deploy run pings no monitor even with the monitor URL set" db_env HEARTBEAT_URL= PREDEPLOY_ALERT_URL=https://hc.invalid/db sh "$tmp/backup-db-script" predeploy
[ ! -s "$HEARTBEAT_LOG" ] && ok "no ping without an escape" || not_ok "no ping without an escape"
# a dump of another run (the scheduled container) that is newer than this run's: the run judges ITS OWN file
other="$tmp/s3/bucket/scvc/scvc_2099-01-01T00:00:00Z.sql.gz.enc"
printf 'x' > "$other"
check "a newer 1-byte dump of another run does not fail this pre-deploy backup" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" predeploy
grep -q 'dump scvc_2099' "$tmp/last" && not_ok "the run names its own dump, not the other run's" || ok "the run names its own dump, not the other run's"
check "a newer 1-byte dump of another run does not fail the scheduled run either" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" once
head -c 20000000 /dev/zero > "$other"
bigstamp=$(date -u +%Y-%m-%dT%H:%M:%SZ); bigdump="$tmp/s3/bucket/scvc/scvc_$bigstamp.sql.gz.enc"; sleep 2; head -c 20000000 /dev/zero > "$bigdump"
check_fails "the size guard judges this run's dump even when a newer big dump of another run exists" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" predeploy
has "is under 50% of the previous good one" && ok "the guard compared this run's dump with the one before it" || not_ok "the guard compared this run's dump with the one before it"
m_once=$(markers)
check_fails "the scheduled run is barred by the guard too" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" once
[ "$(markers)" -eq $((m_once + 1)) ] && ok "the scheduled run marks the rejected dump too" || not_ok "the scheduled run marks the rejected dump too"
rm -f "$other" "$bigdump"
# only the retention cleanup fails (the old dump is under a bucket lock): the dump of this deploy is stored, so the deploy goes on
old="$tmp/s3/bucket/scvc/scvc_2025-01-01T00:00:00Z.sql.gz.enc"
printf 'old' > "$old"; : > "$old.locked"
check "pre-deploy backup with only the retention cleanup failing exits 0" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" predeploy
has "pre-deploy backup: WARNING: dump stored (scvc_" && has "retention cleanup failed: could not delete scvc_2025-01-01T00:00:00Z" && ok "the warning names the stored dump and the cleanup failure" || not_ok "the warning names the stored dump and the cleanup failure"
has "pre-deploy backup: FAILED" && not_ok "a retention-only failure is not reported as FAILED" || ok "a retention-only failure is not reported as FAILED"
check_fails "the scheduled run still fails on the same retention problem" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" once
check_fails "a pre-deploy run whose dump never got stored still fails (upload)" db_env HEARTBEAT_URL= FAKE_S3=/dev/null/nope sh "$tmp/backup-db-script" predeploy
has "no dump of this deploy was stored" && ok "the failure says no dump was stored" || not_ok "the failure says no dump was stored"
rm -f "$old" "$old.locked"
# a rejected dump past KEEP_DAYS goes by age together with its marker
oldrej="$tmp/s3/bucket/scvc/scvc_2025-02-02T00:00:00Z.sql.gz.enc"
printf 'old' > "$oldrej"; printf 'rejected' > "$oldrej.rejected"
check "a run removes a rejected dump past KEEP_DAYS" db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" predeploy
[ ! -e "$oldrej" ] && [ ! -e "$oldrej.rejected" ] && ok "the rejected dump and its marker are removed together" || not_ok "the rejected dump and its marker are removed together"
# the lock of the same container is busy (a run going on): FAILED with exit 1, not "parameter not set" (exit 2)
sleep 30 & busy=$!
rm -rf "$tmp/run-db/backup-db.lock"; mkdir "$tmp/run-db/backup-db.lock"; echo "$busy" > "$tmp/run-db/backup-db.lock/pid"
before=$(dumps | wc -l)
rc=0; db_env HEARTBEAT_URL= sh "$tmp/backup-db-script" predeploy > "$tmp/last" 2>&1 || rc=$?
[ "$rc" -eq 1 ] && ok "pre-deploy backup with the lock busy exits 1" || { not_ok "pre-deploy backup with the lock busy exits 1 (got $rc)"; sed 's/^/       /' "$tmp/last"; }
has "another backup or restore is running" && has "pre-deploy backup: FAILED" && has "no dump of this deploy was stored" && ok "the busy lock is reported as a failed pre-deploy backup" || not_ok "the busy lock is reported as a failed pre-deploy backup"
grep -q 'parameter not set' "$tmp/last" && not_ok "no unset-variable error on the busy lock path" || ok "no unset-variable error on the busy lock path"
[ "$(dumps | wc -l)" -eq "$before" ] && ok "a pre-deploy backup refused by the lock stores nothing" || not_ok "a pre-deploy backup refused by the lock stores nothing"
kill "$busy" 2> /dev/null || true; wait "$busy" 2> /dev/null || true
rm -rf "$tmp/run-db/backup-db.lock"

dump=$(basename "$(dumps | tail -n 1)")
check_fails "restore without the owner password refuses" db restore "$dump" scvc_teste
check "restore into a new database" db_env RESTORE_POSTGRES_PASSWORD=owner-pw sh "$tmp/backup-db-script" restore "scvc/$dump" scvc_teste
db counts scvc > "$tmp/counts-live"; db counts scvc_teste > "$tmp/counts-test"
check "the restored row counts match the live database" cmp "$tmp/counts-live" "$tmp/counts-test"
check "counts lists every table" grep -q '^app.item 3000$' "$tmp/counts-live"
check_fails "restore refuses an existing database" db_env RESTORE_POSTGRES_PASSWORD=owner-pw sh "$tmp/backup-db-script" restore "$dump" scvc
check_fails "replace without CONFIRM_REPLACE refuses" db_env RESTORE_POSTGRES_PASSWORD=owner-pw sh "$tmp/backup-db-script" restore "$dump" scvc_teste replace
check_fails "a malformed name is refused" db_env RESTORE_POSTGRES_PASSWORD=owner-pw sh "$tmp/backup-db-script" restore "../x" scvc_teste
for name in postgres template1 scvc_restoring scvc_replaced; do
  check_fails "$name is refused as a restore target" db_env RESTORE_POSTGRES_PASSWORD=owner-pw CONFIRM_REPLACE=$name sh "$tmp/backup-db-script" restore "$dump" $name replace
done
check_fails "a malformed database name is refused" db_env RESTORE_POSTGRES_PASSWORD=owner-pw sh "$tmp/backup-db-script" restore "$dump" 'x"; DROP'

broken=scvc_2030-01-01T06:00:00Z.sql.gz.enc
printf 'CREATE TABLE app.extra (id int);\nSELECT * FROM missing_table;\n' | gzip | openssl enc -aes-256-cbc -pbkdf2 -iter 100000 -salt -pass pass:db-passphrase -out "$tmp/s3/bucket/scvc/$broken"
check_fails "a dump with an SQL error fails the restore" db_env RESTORE_POSTGRES_PASSWORD=owner-pw CONFIRM_REPLACE=scvc_teste sh "$tmp/backup-db-script" restore "$broken" scvc_teste replace
db counts scvc_teste > "$tmp/counts-after"
check "a failed replace leaves the database as it was" cmp "$tmp/counts-test" "$tmp/counts-after"
printf 'SET transaction_timeout = 0;\nCREATE TABLE only_one (id int);\n' | gzip | openssl enc -aes-256-cbc -pbkdf2 -iter 100000 -salt -pass pass:db-passphrase -out "$tmp/s3/bucket/scvc/scvc_2030-01-02T06:00:00Z.sql.gz.enc"
check "replace with CONFIRM_REPLACE swaps the database (transaction_timeout is skipped)" db_env RESTORE_POSTGRES_PASSWORD=owner-pw CONFIRM_REPLACE=scvc_teste sh "$tmp/backup-db-script" restore scvc_2030-01-02T06:00:00Z.sql.gz.enc scvc_teste replace
pg_has_db() { PGHOST=127.0.0.1 PGPORT=$port PGUSER=scvc PGPASSWORD=owner-pw psql -X -At -d postgres -c "SELECT count(*) FROM pg_database WHERE datname = '$1'" | grep -qx "$2"; }
pg_has_db scvc_teste_replaced 0 && pg_has_db scvc_teste_restoring 0 && ok "no _replaced or _restoring database is left after a replace" || not_ok "no _replaced or _restoring database is left after a replace"
owner -d postgres -c "CREATE DATABASE scvc_teste_replaced"
check_fails "a replace left halfway (target present) blocks a new replace" db_env RESTORE_POSTGRES_PASSWORD=owner-pw CONFIRM_REPLACE=scvc_teste sh "$tmp/backup-db-script" restore "$dump" scvc_teste replace
has "drop scvc_teste_replaced" && ok "the message says to check and drop _replaced" || not_ok "the message says to check and drop _replaced"
owner -d postgres -c "ALTER DATABASE scvc_teste RENAME TO scvc_teste_keep"
check_fails "a replace left halfway (target missing) refuses and keeps the old data" db_env RESTORE_POSTGRES_PASSWORD=owner-pw CONFIRM_REPLACE=scvc_teste sh "$tmp/backup-db-script" restore "$dump" scvc_teste replace
has "RENAME TO scvc_teste" && pg_has_db scvc_teste_replaced 1 && ok "the message says how to put the old data back" || not_ok "the message says how to put the old data back"
owner -d postgres -c "DROP DATABASE scvc_teste_replaced" -c "ALTER DATABASE scvc_teste_keep RENAME TO scvc_teste"
check "the replaced database has the new content" sh -c "$(printf '%s' "PGHOST=127.0.0.1 PGPORT=$port PGUSER=scvc PGPASSWORD=owner-pw psql -X -At -d scvc_teste -c \"SELECT to_regclass('public.only_one') IS NOT NULL AND to_regclass('app.item') IS NULL\" | grep -qx t")"
check_fails "a wrong passphrase fails the restore" db_env RESTORE_POSTGRES_PASSWORD=owner-pw ENCRYPTION_PASSWORD=wrong sh "$tmp/backup-db-script" restore "$dump" scvc_other

# --- files: sync, guards, prune --------------------------------------------------------------------------
mkdir -p "$tmp/src/scvc/tasks/c1" "$tmp/r2" "$tmp/www"
hc_port=${HC_TEST_PORT:-55498}
python3 -I -m http.server "$hc_port" --bind 127.0.0.1 --directory "$tmp/www" 2> "$tmp/hc.log" > /dev/null &
hc=$!
i=1; while [ $i -le 40 ]; do printf 'file %s\n' "$i" > "$tmp/src/scvc/tasks/c1/f$i"; i=$((i + 1)); done
files_self() { files_env sh -c 'echo $$ > "$BACKUP_TMP/backup-files.lock/pid"; exec sh "$0" once' "$tmp/backup-files-script"; }
files() { files_env sh "$tmp/backup-files-script" "$@"; }
files_env() {
  env RCLONE_CONFIG=/notfound RCLONE_CONFIG_SOURCE_TYPE=local RCLONE_CONFIG_R2_TYPE=local \
    RCLONE_CONFIG_ENC_TYPE=crypt RCLONE_CONFIG_ENC_REMOTE="r2:$tmp/r2/files" RCLONE_CONFIG_ENC_FILENAME_ENCRYPTION=off RCLONE_CONFIG_ENC_DIRECTORY_NAME_ENCRYPTION=false \
    SOURCE_BUCKET="$tmp/src/scvc" BACKUP_BUCKET="$tmp/r2" BACKUP_PREFIX=files ENCRYPTION_PASSPHRASE=files-passphrase \
    BACKUP_TIME=06:30 KEEP_DAYS=30 MAX_DELETE_PERCENT=10 HEARTBEAT_URL=http://127.0.0.1:$hc_port/files BACKUP_TMP="$tmp/run-files" \
    PATH="$tmp/bb:$(dirname "$(command -v "$rclone_bin")"):$PATH" "$@"
}
check "files: first run" files once
[ "$(find "$tmp/r2/files/current" -name '*.bin' | wc -l)" -eq 40 ] && ok "files: 40 encrypted copies" || not_ok "files: 40 encrypted copies"
ls "$tmp/r2/files/runs/" | grep -q '\.ok$' && ok "files: an .ok marker" || not_ok "files: an .ok marker"
rm "$tmp/src/scvc/tasks/c1/f1" "$tmp/src/scvc/tasks/c1/f2"; sleep 1
check "files: a few deletions are moved to deleted/" files once
[ "$(find "$tmp/r2/files/deleted" -name '*.bin' | wc -l)" -eq 2 ] && ok "files: 2 versions kept in deleted/" || not_ok "files: 2 versions kept in deleted/"
i=3; while [ $i -le 20 ]; do rm "$tmp/src/scvc/tasks/c1/f$i"; i=$((i + 1)); done; sleep 1
check_fails "files: a mass deletion (18 of 38) is refused" files once
has "nothing was changed" && ok "files: the refusal is explained" || not_ok "files: the refusal is explained"
[ "$(find "$tmp/r2/files/current" -name '*.bin' | wc -l)" -eq 38 ] && ok "files: the copy is untouched" || not_ok "files: the copy is untouched"
[ "$(find "$tmp/r2/files/runs" -name '*.failed' | wc -l)" -eq 1 ] && ok "files: a real failure writes a .failed marker" || not_ok "files: a real failure writes a .failed marker"
[ "$(find "$tmp/r2/files/runs" -name '*.locked' | wc -l)" -eq 0 ] && ok "files: a real failure writes no .locked marker" || not_ok "files: a real failure writes no .locked marker"
sleep 1
check "files: once force accepts the deletion" files once force
mkdir -p "$tmp/r2/files/deleted/2020-01-01T000000Z" "$tmp/r2/files/deleted/not-a-stamp"
printf x > "$tmp/r2/files/deleted/2020-01-01T000000Z/a.bin"; printf x > "$tmp/r2/files/deleted/not-a-stamp/a.bin"
printf x > "$tmp/r2/files/runs/2020-01-01T000000Z.ok"; printf x > "$tmp/r2/files/runs/2020-01-01T000001Z.locked"; printf x > "$tmp/r2/files/runs/strange.ok"
printf x > "$tmp/r2/files/runs/2020-01-01T000002Z.other"
sleep 1
check "files: prune run" files once
[ ! -e "$tmp/r2/files/deleted/2020-01-01T000000Z" ] && [ ! -e "$tmp/r2/files/runs/2020-01-01T000000Z.ok" ] && [ ! -e "$tmp/r2/files/runs/2020-01-01T000001Z.locked" ] && ok "files: old versions and markers are pruned" || not_ok "files: old versions and markers are pruned"
[ -e "$tmp/r2/files/deleted/not-a-stamp/a.bin" ] && [ -e "$tmp/r2/files/runs/strange.ok" ] && [ -e "$tmp/r2/files/runs/2020-01-01T000002Z.other" ] && ok "files: names that are not run stamps are never pruned" || not_ok "files: names that are not run stamps are never pruned"
mv "$tmp/src/scvc" "$tmp/src/gone"; sleep 1
check_fails "files: a missing source bucket fails" files once
has "could not list the source bucket" && ok "files: the listing failure is explained" || not_ok "files: the listing failure is explained"
mkdir "$tmp/src/scvc"; sleep 1
check_fails "files: an empty source fails" files once
has "is empty but the backup is not" && ok "files: the empty source is explained" || not_ok "files: the empty source is explained"
files rclone cat enc:current/tasks/c1/f40 > "$tmp/restored" 2> /dev/null || true
check "files: a file restores with the passphrase" grep -qx 'file 40' "$tmp/restored"
files rclone cat "enc:deleted/$(ls "$tmp/r2/files/deleted" | grep -E '^[0-9]' | sort | tail -n 1)/tasks/c1/f3" > "$tmp/restored" 2> /dev/null || true
check "files: a deleted version restores" grep -qx 'file 3' "$tmp/restored"
sleep 30 & sleeper=$!
mkdir "$tmp/run-files/backup-files.lock"; echo "$sleeper" > "$tmp/run-files/backup-files.lock/pid"
failed_before=$(find "$tmp/r2/files/runs" -name '*.failed' | wc -l)
locked_before=$(find "$tmp/r2/files/runs" -name '*.locked' | wc -l)
: > "$tmp/hc.log"
check_fails "files: a run while another holds the lock is refused" files once
[ "$(find "$tmp/r2/files/runs" -name '*.locked' | wc -l)" -eq $((locked_before + 1)) ] && ok "files: the refused run writes a .locked marker" || not_ok "files: the refused run writes a .locked marker"
[ "$(find "$tmp/r2/files/runs" -name '*.failed' | wc -l)" -eq "$failed_before" ] && ok "files: the refused run writes no .failed marker" || not_ok "files: the refused run writes no .failed marker"
has "files backup .*: locked" && ok "files: the log says locked" || not_ok "files: the log says locked"
grep -q 'GET /files/fail ' "$tmp/hc.log" && ok "files: the refused run pings /fail" || not_ok "files: the refused run pings /fail"
kill "$sleeper" 2> /dev/null || true; wait "$sleeper" 2> /dev/null || true
rm -rf "$tmp/src/scvc"; mv "$tmp/src/gone" "$tmp/src/scvc"
echo 999999 > "$tmp/run-files/backup-files.lock/pid"
sleep 1
check "files: a lock held by the script's own pid (PID 1 after a restart) is taken over" files_self
[ ! -e "$tmp/run-files/backup-files.lock" ] && ok "files: the lock is released after the run" || not_ok "files: the lock is released after the run"
mkdir "$tmp/run-files/backup-files.lock"; echo 1 > "$tmp/run-files/backup-files.lock/pid"
files_env timeout -s TERM 3 sh "$tmp/backup-files-script" schedule > "$tmp/sched.log" 2>&1 || true
[ ! -e "$tmp/run-files/backup-files.lock" ] && ok "files: schedule clears a lock left by an earlier container run" || not_ok "files: schedule clears a lock left by an earlier container run"
fixture="$here/fixtures/run-markers.txt"
suffixes=$(grep -v '^#' "$fixture" | cut -d ' ' -f 1 | sort | tr '\n' ' ')
[ "$suffixes" = "failed locked ok " ] && ok "fixture: the marker suffixes are ok, failed and locked" || not_ok "fixture: the marker suffixes are ok, failed and locked (got $suffixes)"
for suffix in ok failed locked; do
  grep -q "\*\.$suffix" "$tmp/backup-files-script" && ok "fixture: the prune accepts .$suffix" || not_ok "fixture: the prune accepts .$suffix"
done
bad=0
for marker in "$tmp/r2/files/runs/"*; do
  name=$(basename "$marker")
  stamp=${name%.*}; suffix=${name##*.}
  printf '%s\n' "$stamp" | grep -Eq '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{6}Z$' || continue
  [ "$stamp" != 2020-01-01T000002Z ] || continue
  grep -v '^#' "$fixture" | cut -d ' ' -f 1 | grep -qx "$suffix" || { echo "       $name: suffix not in the fixture"; bad=1; continue; }
  expected=$(printf 'started=%s\nfinished=X\nstatus=%s' "$stamp" "$suffix")
  got=$(sed -E 's/^finished=[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{6}Z$/finished=X/' "$marker")
  [ "$got" = "$expected" ] || { echo "       $name: body does not match the fixture"; bad=1; }
done
[ "$bad" = 0 ] && ok "fixture: every marker written matches its name and body format" || not_ok "fixture: every marker written matches its name and body format"
check "files: failed runs ping the heartbeat with /fail" grep -q 'GET /files/fail ' "$tmp/hc.log"
check "files: good runs ping the heartbeat" grep -q 'GET /files ' "$tmp/hc.log"
kill "$hc" 2> /dev/null || true

echo
if [ "$failures" -eq 0 ]; then echo "all backup tests passed"; else echo "$failures backup test(s) failed"; exit 1; fi
