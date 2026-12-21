#!/bin/bash
set -euo pipefail
host=${1:?Specify NAS hostname matching its certificate}
ca=${2:?Specify CA certificate path}
port=${3:-5432}
PGSSLMODE=verify-full PGSSLROOTCERT="$ca" psql -h "$host" -p "$port" -U xanode_app -d xanode -v ON_ERROR_STOP=1 -c 'SELECT version FROM xanode.schema_version; SELECT ssl FROM pg_stat_ssl WHERE pid=pg_backend_pid(); SELECT count(*) FROM xanode.records;'
