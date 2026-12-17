<#
.SYNOPSIS
    One-command Lichess Self-Improvement & RC Verification Loop for Shamata Chess Engine.
.DESCRIPTION
    1. Enforces CPU safety (blocks if shamata_lichess.exe is live on Lichess).
    2. Fetches latest Lichess games & scans telemetry (unless -SkipFetch).
    3. Runs shamata_trainer.exe analyze --sf-top 10.
    4. Optionally runs tools\auto_tune.ps1 (-AutoTune).
    5. Runs tactical/positional regression suite (tools\lichess_cases.epd).
    6. Optionally runs SPRT against the latest release\shamata-*.exe baseline (-RunSprt).
#>
param(
    [switch]$SkipFetch,
    [switch]$AutoTune,
    [switch]$RunSprt,
    [int]$SprtGames = 200,
    [int]$SprtBaseMs = 10000,
    [int]$SprtIncMs = 200,
    [int]$Concurrency = 4
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

if (Get-Process shamata_lichess -ErrorAction SilentlyContinue) {
    Write-Warning "shamata_lichess.exe is currently live on Lichess! Stop the bot first to protect CPU capacity."
    exit 1
}

if (-not $SkipFetch) {
    Write-Host "`n=== [1/5] Fetching Lichess games & scanning telemetry ===" -ForegroundColor Cyan
    & powershell -ExecutionPolicy Bypass -File (Join-Path $RepoRoot ".agents\skills\lichess-rc-loop\scripts\fetch_and_scan.ps1")
}

Write-Host "`n=== [2/5] Running shamata_trainer analyze --sf-top 10 ===" -ForegroundColor Cyan
& (Join-Path $RepoRoot "target\release\shamata_trainer.exe") analyze --sf-top 10
if ($LASTEXITCODE -ne 0) { throw "shamata_trainer analyze failed" }

if ($AutoTune) {
    Write-Host "`n=== [3/5] Running auto_tune.ps1 ===" -ForegroundColor Cyan
    & powershell -ExecutionPolicy Bypass -File (Join-Path $RepoRoot "tools\auto_tune.ps1")
    if ($LASTEXITCODE -ne 0) { throw "auto_tune.ps1 failed" }
}

$epdPath = Join-Path $RepoRoot "tools\lichess_cases.epd"
if (Test-Path $epdPath) {
    Write-Host "`n=== [4/5] Running lichess_cases.epd tactics check ===" -ForegroundColor Cyan
    & (Join-Path $RepoRoot "target\release\shamata_arena.exe") tactics (Join-Path $RepoRoot "target\release\shamata.exe") 600 $epdPath
}

if ($RunSprt) {
    $baseline = Get-ChildItem -Path "release" -Filter "shamata-*.exe" -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending | Select-Object -First 1
    if (-not $baseline) {
        $baseline = Get-ChildItem -Path "baselines" -Filter "shamata-*.exe" -ErrorAction SilentlyContinue |
            Sort-Object Name -Descending | Select-Object -First 1
    }
    if (-not $baseline) {
        throw "No baseline shamata-*.exe found in release\ or baselines\"
    }
    Write-Host "`n=== [5/5] Running SPRT vs $($baseline.Name) ===" -ForegroundColor Cyan
    & (Join-Path $RepoRoot "target\release\shamata_arena.exe") sprt `
        (Join-Path $RepoRoot "target\release\shamata.exe") `
        $baseline.FullName `
        0 15 $SprtGames $SprtBaseMs $SprtIncMs $Concurrency `
        (Join-Path $RepoRoot "tools\openings.epd") false
}

Write-Host "`nRC loop complete." -ForegroundColor Green
