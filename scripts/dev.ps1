param(
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$AppArgs
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot
try {
    cargo build -p lolping-app
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $runDir = Join-Path $env:LOCALAPPDATA "Temp\lolping-dev"
    New-Item -ItemType Directory -Force -Path $runDir | Out-Null
    $exeDst = Join-Path $runDir "lolping-app.exe"
    Copy-Item (Join-Path $repoRoot "target\debug\lolping-app.exe") $exeDst -Force

    & $exeDst @AppArgs
} finally {
    Pop-Location
}
