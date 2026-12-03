#!/usr/bin/env bash
# Starts a throwaway PostgreSQL for CI (POSTGRES_IMAGE, default postgres:16-bookworm pinned by digest, PostgreSQL 16.16, the image production runs) and waits
# until it answers. fsync is off: the data lives only for the job.
# Usage: start-postgres.sh <container name> <host port>
set -euo pipefail

name="${1:?container name}"
port="${2:?host port}"
image="${POSTGRES_IMAGE:-postgres:16-bookworm@sha256:cd0e9518bda5f2ea667ff84d22795d089720c883f288e215d97ce57437e8ef37}"

docker rm --force "$name" > /dev/null 2>&1 || true

docker run --detach --name "$name" \
  --env POSTGRES_PASSWORD=ci-only \
  --publish "127.0.0.1:$port:5432" \
  "$image" \
  -c fsync=off -c synchronous_commit=off -c full_page_writes=off -c max_connections=300 > /dev/null

for attempt in $(seq 1 60); do
  if docker exec "$name" pg_isready -U postgres -h 127.0.0.1 > /dev/null 2>&1 \
    && docker exec "$name" psql -U postgres -h 127.0.0.1 -tAc 'SELECT 1' > /dev/null 2>&1; then
    echo "Postgres ($image) is ready on port $port after $attempt attempt(s)."
    exit 0
  fi
  sleep 2
done
echo "::error::Postgres did not answer in 120 s."
docker logs --tail 50 "$name"
exit 1
