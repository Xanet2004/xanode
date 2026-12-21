param([Parameter(Mandatory)][string]$DbHost,[int]$Port=5432,[Parameter(Mandatory)][string]$CaFile)
$ErrorActionPreference='Stop'
$env:PGSSLMODE='verify-full'
$env:PGSSLROOTCERT=(Resolve-Path -LiteralPath $CaFile).Path
& psql -h $DbHost -p $Port -U xanode_app -d xanode -v ON_ERROR_STOP=1 -c "SELECT version FROM xanode.schema_version; SELECT ssl FROM pg_stat_ssl WHERE pid=pg_backend_pid(); SELECT count(*) FROM xanode.records;"
if($LASTEXITCODE -ne 0){throw 'Database validation failed'}
