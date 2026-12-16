<#
.SYNOPSIS
    Automated Lichess -> Texel Auto-Tuner Loop for Shamata Chess Engine.
.DESCRIPTION
    1. Fetches latest Lichess games into data/lichess_games/ShamataBot.pgn & scans telemetry.jsonl.
    2. Detects whether new game/telemetry data arrived since the last tune (unless -Force is passed).
    3. Runs target/release/texel_tuner.exe to recalibrate evaluation weights.
    4. If src/eval_weights.rs improved and changed, runs cargo test & build (--features lichess).
#>
param(
    [switch]$Force,
    [int]$MinElo = 2600,
    [int]$MaxPositions = 120000,
    [int]$Epochs = 300
)

$ErrorActionPreference = "Stop"
$repoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $repoRoot

if (Get-Process shamata_lichess -ErrorAction SilentlyContinue) {
    Write-Warning "shamata_lichess.exe draait momenteel op Lichess! Stop eerst de bot voordat auto_tune.ps1 CPU-intensieve tuning/rebuilds start."
    exit 1
}

$dataDir = Join-Path $repoRoot "data\lichess_games"
New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
$stateFile = Join-Path $dataDir ".last_autotune_hash"
$logFile = Join-Path $dataDir "autotune.log"

Write-Host "=== [1/4] Fetching latest Lichess games & scanning telemetry ===" -ForegroundColor Cyan
& powershell -ExecutionPolicy Bypass -File (Join-Path $repoRoot ".agents\skills\lichess-rc-loop\scripts\fetch_and_scan.ps1")

$pgnPath = Join-Path $dataDir "ShamataBot.pgn"
$jsonlPath = Join-Path $dataDir "telemetry.jsonl"
$uciLogPath = Join-Path $repoRoot "data\engine_logs\uci_telemetry.jsonl"
$matchesPgnPath = Join-Path $repoRoot "tools\all_matches.pgn"

$hashParts = @()
if (Test-Path $pgnPath) { $hashParts += (Get-FileHash $pgnPath -Algorithm SHA256).Hash }
if (Test-Path $jsonlPath) { $hashParts += (Get-FileHash $jsonlPath -Algorithm SHA256).Hash }
if (Test-Path $uciLogPath) { $hashParts += (Get-FileHash $uciLogPath -Algorithm SHA256).Hash }
if (Test-Path $matchesPgnPath) { $hashParts += (Get-FileHash $matchesPgnPath -Algorithm SHA256).Hash }
$currentHash = ($hashParts -join ":")

if (-not $Force -and (Test-Path $stateFile)) {
    $prevHash = (Get-Content $stateFile -Raw).Trim()
    if ($prevHash -eq $currentHash -and $currentHash -ne "") {
        Write-Host "No new Lichess PGN/telemetry data since last auto-tune. Skipping (use -Force to override)." -ForegroundColor Yellow
        exit 0
    }
}

Write-Host "`n=== [2/4] Building texel_tuner.exe ===" -ForegroundColor Cyan
cargo build --release --bin texel_tuner
if ($LASTEXITCODE -ne 0) { throw "Failed to build texel_tuner" }

$weightsPath = Join-Path $repoRoot "src\eval_weights.rs"
$weightsBefore = (Get-FileHash $weightsPath -Algorithm SHA256).Hash

Write-Host "`n=== [3/4] Running texel_tuner.exe ($MinElo Elo, $MaxPositions pos, $Epochs epochs) ===" -ForegroundColor Cyan
$tunerExe = Join-Path $repoRoot "target\release\texel_tuner.exe"
$tunerOutput = & $tunerExe $MinElo $MaxPositions $Epochs | Tee-Object -Variable captured
if ($LASTEXITCODE -ne 0) { throw "texel_tuner.exe failed with exit code $LASTEXITCODE" }

$weightsAfter = (Get-FileHash $weightsPath -Algorithm SHA256).Hash
$weightsChanged = ($weightsBefore -ne $weightsAfter)
$mseLine = ($tunerOutput | Select-String -Pattern "Val MSE:" | Select-Object -Last 1).Line

if ($weightsChanged) {
    Write-Host "`n=== [4/4] src/eval_weights.rs updated! Verifying & rebuilding (--features lichess) ===" -ForegroundColor Green
    cargo test --release --features lichess
    if ($LASTEXITCODE -ne 0) { throw "Tests failed after auto-tune!" }
    cargo build --release --features lichess
    if ($LASTEXITCODE -ne 0) { throw "Build failed after auto-tune!" }

    $epdPath = Join-Path $repoRoot "tools\lichess_cases.epd"
    if (Test-Path $epdPath) {
        Write-Host "`n=== [4b] Running lichess_cases.epd tactics verification ===" -ForegroundColor Cyan
        & (Join-Path $repoRoot "target\release\shamata_arena.exe") tactics (Join-Path $repoRoot "target\release\shamata.exe") 600 $epdPath
        if ($LASTEXITCODE -ne 0) { throw "Tactics verification failed after auto-tune!" }
    }
} else {
    Write-Host "`n=== [4/4] Weights unchanged (no Val MSE improvement); skipping rebuild ===" -ForegroundColor Yellow
}

if ($currentHash -ne "") {
    Set-Content -Path $stateFile -Value $currentHash -NoNewline
}

$ts = Get-Date -Format "yyyy-MM-dd HH:mm:ss"
Add-Content -Path $logFile -Value "[$ts] changed=$weightsChanged | $mseLine"
Write-Host "`nAuto-tune complete. Logged to $logFile" -ForegroundColor Green
