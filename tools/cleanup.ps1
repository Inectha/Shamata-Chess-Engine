<#
.SYNOPSIS
    Idempotent workspace hygiene & cleanup script for Shamata Chess Engine.
.DESCRIPTION
    - Removes extracted TWIC .zip archives in data\ when the corresponding .pgn exists.
    - Removes 0-byte temporary PGN files (e.g. data\last_match.pgn) and stale tools\*.pgn files.
    - Archives completed Docs\PLAN_v*.md files to Docs\archive\ when a newer version is active in Cargo.toml
      and release\shamata-<version>.exe exists.
#>
param(
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

function Invoke-CleanAction([string]$Description, [scriptblock]$Action) {
    if ($DryRun) {
        Write-Host "[DRY-RUN] $Description" -ForegroundColor Yellow
    } else {
        Write-Host "[CLEAN] $Description" -ForegroundColor Green
        & $Action
    }
}

# 1. Remove extracted TWIC zips in data\
Get-ChildItem -Path "data" -Filter "twic*.zip" -ErrorAction SilentlyContinue | ForEach-Object {
    $base = $_.BaseName -replace 'g$', ''
    $pgn = Join-Path "data" "$base.pgn"
    if (Test-Path $pgn) {
        $zipPath = $_.FullName
        Invoke-CleanAction "Remove extracted archive $($_.Name) ($pgn exists)" {
            Remove-Item -Path $zipPath -Force
        }
    }
}

# 2. Remove stale PGNs in tools\ and 0-byte data\last_match.pgn
Get-ChildItem -Path "tools" -Filter "*.pgn" -ErrorAction SilentlyContinue | ForEach-Object {
    $p = $_.FullName
    Invoke-CleanAction "Remove stale tools PGN $($_.Name)" {
        Remove-Item -Path $p -Force
    }
}

if ((Test-Path "data\last_match.pgn") -and ((Get-Item "data\last_match.pgn").Length -eq 0)) {
    Invoke-CleanAction "Remove empty data\last_match.pgn (0 bytes)" {
        Remove-Item -Path "data\last_match.pgn" -Force
    }
}

# 3. Archive completed Docs\PLAN_v*.md when release binary exists and Cargo.toml is on a different version
$cargoToml = Get-Content -Path "Cargo.toml" -Raw
$currentVer = if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') { $Matches[1] } else { "" }
$currentMajorMinor = if ($currentVer -match '^(\d+\.\d+)\.') { $Matches[1] } else { "" }

New-Item -ItemType Directory -Force -Path "Docs\archive" | Out-Null
Get-ChildItem -Path "Docs" -Filter "PLAN_v*.md" -ErrorAction SilentlyContinue | ForEach-Object {
    if ($_.Name -match '^PLAN_v(\d+\.\d+)\.md$') {
        $planMM = $Matches[1]
        $relBin = "release\shamata-$planMM.0.exe"
        if ($planMM -ne $currentMajorMinor -and (Test-Path $relBin)) {
            $src = $_.FullName
            $dst = Join-Path "Docs\archive" $_.Name
            Invoke-CleanAction "Archive completed $($_.Name) -> Docs\archive\" {
                Move-Item -Path $src -Destination $dst -Force
            }
        }
    }
}

Write-Host "`nWorkspace hygiene check complete." -ForegroundColor Cyan
