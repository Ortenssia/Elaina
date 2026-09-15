param(
    [string]$PostgresRoot = 'D:\PostgreSQL\18',
    [string]$AdminUser = 'postgres',
    [string]$AppUser = 'elaina_app',
    [string]$Database = 'elaina',
    [int]$Port = 5432,
    [string]$AdminPasswordEnvironmentVariable = 'ELAINA_POSTGRES_ADMIN_PASSWORD'
)

$ErrorActionPreference = 'Stop'

foreach ($identifier in @($AdminUser, $AppUser, $Database)) {
    if ($identifier -notmatch '^[A-Za-z_][A-Za-z0-9_]{0,62}$') {
        throw "Invalid PostgreSQL identifier: $identifier"
    }
}

$psql = Join-Path $PostgresRoot 'bin\psql.exe'
$pgIsReady = Join-Path $PostgresRoot 'bin\pg_isready.exe'
if (-not (Test-Path -LiteralPath $psql) -or -not (Test-Path -LiteralPath $pgIsReady)) {
    throw "PostgreSQL client tools were not found under $PostgresRoot"
}

& $pgIsReady -h 127.0.0.1 -p $Port | Out-Host
if ($LASTEXITCODE -ne 0) {
    throw "PostgreSQL is not ready on 127.0.0.1:$Port"
}

$adminPassword = [Environment]::GetEnvironmentVariable($AdminPasswordEnvironmentVariable)
if ([string]::IsNullOrEmpty($adminPassword)) {
    $secureAdminPassword = Read-Host "Password for PostgreSQL administrator '$AdminUser'" -AsSecureString
    $adminPassword = [System.Net.NetworkCredential]::new('', $secureAdminPassword).Password
}
$randomBytes = [byte[]]::new(32)
[System.Security.Cryptography.RandomNumberGenerator]::Fill($randomBytes)
$appPassword = [Convert]::ToBase64String($randomBytes).TrimEnd('=').Replace('+', '-').Replace('/', '_')

$sqlTemplate = @'
DO $elaina$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = '__APP_USER__') THEN
        ALTER ROLE __APP_USER__ WITH LOGIN PASSWORD '__APP_PASSWORD__';
    ELSE
        CREATE ROLE __APP_USER__ WITH LOGIN PASSWORD '__APP_PASSWORD__';
    END IF;
END
$elaina$;
SELECT 'CREATE DATABASE __DATABASE__ OWNER __APP_USER__'
WHERE NOT EXISTS (SELECT 1 FROM pg_database WHERE datname = '__DATABASE__')\gexec
ALTER DATABASE __DATABASE__ OWNER TO __APP_USER__;
'@
$sql = $sqlTemplate.Replace('__APP_USER__', $AppUser).Replace('__DATABASE__', $Database).Replace('__APP_PASSWORD__', $appPassword)

try {
    $env:PGPASSWORD = $adminPassword
    $sql | & $psql -v ON_ERROR_STOP=1 -h 127.0.0.1 -p $Port -U $AdminUser -d postgres
    if ($LASTEXITCODE -ne 0) {
        throw 'PostgreSQL role/database initialization failed'
    }

    $env:PGPASSWORD = $appPassword
    & $psql -v ON_ERROR_STOP=1 -h 127.0.0.1 -p $Port -U $AppUser -d $Database -tAc 'SELECT 1' | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw 'The Elaina application role could not connect to its database'
    }

    $workspaceRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
    $envPath = Join-Path $workspaceRoot '.env'
    $escapedPassword = [Uri]::EscapeDataString($appPassword)
    $databaseUrl = "postgresql://${AppUser}:${escapedPassword}@127.0.0.1:${Port}/${Database}"
    $content = if (Test-Path -LiteralPath $envPath) {
        Get-Content -LiteralPath $envPath -Raw
    } else {
        ''
    }
    if ($content -match '(?m)^ELAINA_DATABASE_URL=.*$') {
        $content = [regex]::Replace($content, '(?m)^ELAINA_DATABASE_URL=.*$', "ELAINA_DATABASE_URL=$databaseUrl")
    } else {
        if ($content.Length -gt 0 -and -not $content.EndsWith("`n")) {
            $content += "`r`n"
        }
        $content += "ELAINA_DATABASE_URL=$databaseUrl`r`n"
    }
    [System.IO.File]::WriteAllText($envPath, $content, [System.Text.UTF8Encoding]::new($false))
    Write-Host 'Elaina PostgreSQL role/database initialized; the ignored .env was updated.'
} finally {
    Remove-Item Env:PGPASSWORD -ErrorAction SilentlyContinue
    $adminPassword = $null
    $appPassword = $null
}
