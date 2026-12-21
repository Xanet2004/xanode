#!/bin/bash
set -euo pipefail
app_password=$(cat /run/secrets/app_password)
[[ ${#app_password} -ge 24 ]] || { echo 'Application password must have at least 24 characters' >&2; exit 1; }
export XANODE_BOOTSTRAP_APP_PASSWORD="$app_password"
psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" <<'SQL'
\getenv app_password XANODE_BOOTSTRAP_APP_PASSWORD
CREATE ROLE xanode_app LOGIN PASSWORD :'app_password' NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS;
REVOKE ALL ON DATABASE xanode FROM PUBLIC;
GRANT CONNECT ON DATABASE xanode TO xanode_app;
\i /opt/xanode/001-schema.sql
SQL
unset XANODE_BOOTSTRAP_APP_PASSWORD app_password
