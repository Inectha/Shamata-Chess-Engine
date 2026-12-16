---
name: pre-release-audit
description: >-
  Enterprise-grade pre-release audit for Shamata Chess Engine before committing,
  tagging, or publishing a release to GitHub. Verifies secrets/gitignore hygiene,
  full release tests with --features lichess, clippy, formatting, release binaries,
  and version/docs consistency.
---

# Shamata Pre-Release Audit

Voer deze checklist uit vóór elke GitHub-release of tag van Shamata Chess Engine.

## 1. Secrets & `.gitignore` Hygiëne
Controleer of er geen hardcoded tokens of lokale geheimen in bronbestanden staan en of `.gitignore` build- en data-artifacts afschermt:
```powershell
Select-String -Path "src\**\*.rs","lichess.toml","tools\*.ps1" -Pattern "lip_[A-Za-z0-9]{10,}|ghp_[A-Za-z0-9]{10,}|sk-[A-Za-z0-9]{15,}|LICHESS_TOKEN\s*=\s*""[^""]+""" -ErrorAction SilentlyContinue
```
Verifieer in `.gitignore` dat `/target/`, `/data/`, `/syzygy/`, `/baselines/`, `*.exe`, `*.pdb`, `*.log`, `lichess.local.toml`, `*secret*.toml`, `.env` en `.lichess_token` zijn uitgesloten.

## 2. Volledige Test-suite (`--features lichess`)
Draai alle unit- en integratietests inclusief de Lichess-bot:
```powershell
cargo test --release --features lichess
```
Vereist: **0 gefaalde** en **0 genegeerde** tests over `lib`, `shamata_arena` en `shamata_lichess`.

## 3. Static Analysis & Formatting
Controleer waarschuwingen en opmaak:
```powershell
cargo clippy --all-targets --features lichess
cargo fmt --check
```
- **Blokkerend:** compiler-errors of kritieke clippy-fouten.
- **Informatief:** bestaande stijllints (`manual_is_multiple_of`, `too_many_arguments`, etc.) of `cargo fmt`-diffs rapporteren in de audit-tabel.

## 4. Release Build & Binary-verificatie
Bouw altijd met `--features lichess` (zonder die flag wordt `shamata_lichess.exe` overgeslagen), verifieer de UCI-versiestring en kopieer naar `release/`:
```powershell
cargo build --release --features lichess
@"
uci
quit
"@ | .\release\shamata-<version>.exe | Select-String "id name|uciok"
```
Zorg dat `release\shamata-<version>.exe` en `release\shamata_lichess-<version>.exe` actueel zijn.

## 5. Versie- & Documentatieconsistentie
Controleer of het versienummer in `Cargo.toml` overeenkomt met:
- `README.md` (titel, Quick Start, Historical Progression)
- `Docs/ROADMAP.md` (huidige fase)
- `Docs/PLAN_v<major>.<minor>.md` (status en afgeronde verificatieresultaten uit `data/lichess_games/arena_matches.log`)

## 6. Rapporteren & GitHub-commando's aanleveren
Presenteer een overzichtelijke audit-tabel (`PASS` / `INFO` / `FAIL`). Omdat `git.exe` van GitHub Desktop buiten de sandbox staat, geef je bij een geslaagde audit de exacte lokale PowerShell-commando's mee voor `git status -s`, `git add`, `git commit`, `git tag -a` en `git push origin main --follow-tags`.
