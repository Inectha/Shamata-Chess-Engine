<#
.SYNOPSIS
    Standard enterprise-grade pre-release audit for Shamata Chess Engine.
    Runs secrets/gitignore hygiene, cargo fmt --check, cargo clippy (-D warnings),
    release tests (--features lichess), release build, and UCI version verification.
#>
param(
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

function Write-Step([string]$Msg) {
    Write-Host "`n=== [AUDIT] $Msg ===" -ForegroundColor Cyan
}

# 1. Read version from Cargo.toml
$cargoToml = Get-Content -Path "Cargo.toml" -Raw
if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw "Could not parse package version from Cargo.toml"
}
$version = $Matches[1]
Write-Host "Target Shamata version: v$version" -ForegroundColor Green

# 2. Check .gitignore coverage
Write-Step "1/6 Checking .gitignore hygiene"
$gitignore = Get-Content -Path ".gitignore" -Raw
$requiredIgnores = @("/target/", "/data/", "*.exe", "*.log", "lichess.local.toml", ".env")
foreach ($entry in $requiredIgnores) {
    if ($gitignore -notmatch [regex]::Escape($entry)) {
        throw ".gitignore is missing required entry: $entry"
    }
}
Write-Host ".gitignore OK" -ForegroundColor Green

$staleToolsPgn = Get-ChildItem -Path "tools" -Filter "*.pgn" -ErrorAction SilentlyContinue
if ($staleToolsPgn) {
    throw "Stale PGN file(s) found in tools\: $($staleToolsPgn.Name -join ', '). Run tools\cleanup.ps1."
}

# 3. Scan tracked source/config files for accidental secrets
Write-Step "2/6 Scanning for hardcoded tokens or secrets"
$secretMatches = Select-String -Path "src\**\*.rs", "lichess.toml", "tools\*.ps1" `
    -Pattern 'lip_[A-Za-z0-9]{10,}|ghp_[A-Za-z0-9]{10,}|sk-[A-Za-z0-9]{15,}|LICHESS_TOKEN\s*=\s*"[^"]+"' `
    -ErrorAction SilentlyContinue |
    Where-Object { $_.Line -notmatch '^\s*#' -and $_.Line -notmatch '<your-lichess-bot-token>' }
if ($secretMatches) {
    $secretMatches | Format-Table Path, LineNumber, Line -AutoSize
    throw "Potential secret/token detected in source or config!"
}
Write-Host "No hardcoded secrets found" -ForegroundColor Green

# 4. Formatting check
Write-Step "3/6 Running cargo fmt --check"
cargo fmt --check
if ($LASTEXITCODE -ne 0) {
    throw "cargo fmt --check failed. Run 'cargo fmt' before releasing."
}
Write-Host "Formatting OK" -ForegroundColor Green

# 5. Clippy check with -D warnings
Write-Step "4/6 Running cargo clippy --all-targets --features lichess -- -D warnings"
cargo clippy --all-targets --features lichess -- -D warnings
if ($LASTEXITCODE -ne 0) {
    throw "cargo clippy failed with warnings or errors."
}
Write-Host "Clippy OK (0 warnings)" -ForegroundColor Green

# 6. Full release test suite
Write-Step "5/6 Running cargo test --release --features lichess"
if (Get-Process shamata_lichess -ErrorAction SilentlyContinue) {
    throw "shamata_lichess.exe is currently running! Stop it before running release tests/builds."
}
cargo test --release --features lichess
if ($LASTEXITCODE -ne 0) {
    throw "cargo test --release --features lichess failed."
}
Write-Host "All release tests passed" -ForegroundColor Green

# 7. Release build + UCI version check
if (-not $SkipBuild) {
    Write-Step "6/6 Running cargo build --release --features lichess & verifying UCI version"
    cargo build --release --features lichess
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release --features lichess failed."
    }

    $binariesToCheck = @("target\release\shamata.exe")
    $releaseBin = "release\shamata-$version.exe"
    if (Test-Path $releaseBin) {
        $binariesToCheck += $releaseBin
    }

    foreach ($bin in $binariesToCheck) {
        $uciOut = @("uci", "quit") | & $bin
        if (($uciOut -join "`n") -notmatch [regex]::Escape("id name Shamata $version")) {
            throw "Binary '$bin' did not report 'id name Shamata $version'"
        }
        if (($uciOut -join "`n") -notmatch "uciok") {
            throw "Binary '$bin' did not respond with 'uciok'"
        }
        Write-Host "Verified UCI identity on $bin -> Shamata $version" -ForegroundColor Green
    }
}

Write-Host "`n[PASS] Shamata v$version passed all enterprise pre-release audit gates!" -ForegroundColor Green
