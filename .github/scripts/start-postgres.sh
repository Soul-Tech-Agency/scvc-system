#!/usr/bin/env bash
# Starts a throwaway PostgreSQL for CI (POSTGRES_IMAGE, default postgres:16, as production) and waits
# until it answers. fsync is off: the data lives only for the job.
# Usage: start-postgres.sh <container name> <host port>
set -euo pipefail

name="${1:?container name}"
port="${2:?host port}"
image="${POSTGRES_IMAGE:-postgres:16}"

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
