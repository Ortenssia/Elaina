[CmdletBinding()]
param(
    [string]$ProjectRoot = "E:\Elaina",
    [string]$InstallRoot = "D:\PostgreSQL\18",
    [int]$Port = 5432
)

$ErrorActionPreference = "Stop"
$service = Get-Service -Name "postgresql-x64-18" -ErrorAction Stop
$pgIsReady = Join-Path $InstallRoot "bin\pg_isready.exe"
$psql = Join-Path $InstallRoot "bin\psql.exe"

if ($service.Status -ne "Running") {
    throw "postgresql-x64-18 is $($service.Status), not Running."
}
& $pgIsReady -h 127.0.0.1 -p $Port -d elaina
if ($LASTEXITCODE -ne 0) {
    throw "PostgreSQL is not accepting loopback connections."
}

$envLine = Get-Content -LiteralPath (Join-Path $ProjectRoot ".env") |
    Where-Object { $_ -match '^ELAINA_DATABASE_URL=' } |
    Select-Object -Last 1
if (-not $envLine) {
    throw "ELAINA_DATABASE_URL is missing from the project .env file."
}
$databaseUrl = ($envLine -split '=', 2)[1]
$databaseUri = [Uri]$databaseUrl
$userInfo = $databaseUri.UserInfo -split ':', 2
if ($databaseUri.Scheme -notin @('postgres', 'postgresql') -or $userInfo.Count -ne 2) {
    throw "ELAINA_DATABASE_URL is not a supported PostgreSQL URL."
}
try {
    $env:PGHOST = $databaseUri.Host
    $env:PGPORT = if ($databaseUri.Port -gt 0) { [string]$databaseUri.Port } else { [string]$Port }
    $env:PGDATABASE = $databaseUri.AbsolutePath.TrimStart('/')
    $env:PGUSER = [Uri]::UnescapeDataString($userInfo[0])
    $env:PGPASSWORD = [Uri]::UnescapeDataString($userInfo[1])
    & $psql -X -v ON_ERROR_STOP=1 -c "SELECT current_database(), current_user, current_setting('server_version');"
    if ($LASTEXITCODE -ne 0) {
        throw "The Elaina application role cannot query PostgreSQL."
    }
} finally {
    Remove-Item Env:PGHOST,Env:PGPORT,Env:PGDATABASE,Env:PGUSER,Env:PGPASSWORD -ErrorAction SilentlyContinue
}
