#!/usr/bin/env bash
# Starts SQL Server in Docker and loads the BJ fixtures. Usage: ./load.sh [up|down]
set -euo pipefail
cd "$(dirname "$0")"
if [ "${1:-up}" = "down" ]; then docker compose down -v; exit 0; fi
docker compose up -d --wait
SQLCMD='/opt/mssql-tools18/bin/sqlcmd -C'
docker compose exec -T sqlserver test -x /opt/mssql-tools18/bin/sqlcmd || SQLCMD='/opt/mssql-tools/bin/sqlcmd'
run() { docker compose exec -T sqlserver $SQLCMD -S localhost -U sa -P 'Fixture#Pass123' -b "$@"; }
export READER_PASSWORD='Reader#Pass123'
run -i /fixtures/schema.sql -v DB_NAME=bj
run -i /fixtures/seed.sql -v DB_NAME=bj
docker compose exec -T -e READER_PASSWORD sqlserver $SQLCMD -S localhost -U sa -P 'Fixture#Pass123' -b -i /fixtures/create-readonly-login.sql -v DB_NAME=bj READER_LOGIN=scvc_leitura
echo "ready: 127.0.0.1,14333 database bj, login scvc_leitura / Reader#Pass123"
