#!/bin/bash
set -euo pipefail
source_file=${1:?Specify the backup file}
target=${2:?Specify a new recovery database name}
[[ "$target" =~ ^xanode_recovery_[a-z0-9_]+$ ]] || { echo 'Use a new xanode_recovery_ database' >&2; exit 1; }
( cd -- "$(dirname -- "$source_file")"; name=$(basename -- "$source_file"); sha256sum --check "$name.sha256" )
docker compose exec -T --user postgres db createdb -U postgres "$target"
docker compose exec -T --user postgres db pg_restore -U postgres -d "$target" --exit-on-error < "$source_file"
docker compose exec -T --user postgres db psql -U postgres -d "$target" -v ON_ERROR_STOP=1 -c 'SELECT version FROM xanode.schema_version; SELECT count(*) FROM xanode.records;'
