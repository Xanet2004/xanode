#!/bin/bash
set -euo pipefail
umask 077
target=${1:?Specify a new backup file path}
[[ ! -e "$target" && ! -e "$target.sha256" && ! -e "$target.partial" ]] || { echo 'Backup target already exists' >&2; exit 1; }
docker compose exec -T --user postgres db pg_dump -U postgres -d xanode -Fc > "$target.partial"
mv "$target.partial" "$target"
( cd -- "$(dirname -- "$target")"; name=$(basename -- "$target"); sha256sum "$name" > "$name.sha256" )
