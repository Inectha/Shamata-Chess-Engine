---
name: lichess-rc-loop
description: >-
  Automated Lichess feedback loop and Release Candidate (RC) workflow for Shamata Chess Engine.
  Use when the user asks to fetch, analyze, or learn from Lichess games, inspect engine telemetry
  or engine output logs, update the living RC release plan (Docs/PLAN_v*.md), expand
  tools/lichess_cases.epd, or prepare baseline SPRT/match verification commands.
---

# Shamata Lichess RC Feedback & Analysis Loop

Follow this structured, credit-efficient workflow whenever analyzing Lichess bot sessions or iterating on a Shamata Release Candidate (`rc/*`).

## Data Sources (Auto-Populated by `shamata_lichess.exe`)

When `shamata_lichess.exe` runs (`log_dir = "data/lichess_games"` in `lichess.toml`), it automatically writes:
1. `data/lichess_games/telemetry.jsonl` — Structured per-game (`game_start`, `game_end`) and per-move (`move`) JSONL records containing exact `fen`, `uci`, `best_uci`, `ponder`, `eval_cp`, `obj_cp`, `depth`, `nodes`, `think_ms`, `ponder_hit`, `ponder_ms`, `our_time_ms`, and `opp_time_ms`.
2. `data/lichess_games/engine_output.log` — Human-readable `[GAME ...]` and `[Move ...]` session log.
3. `data/lichess_games/ShamataBot.pgn` — Full PGN archive fetched from Lichess API.

## CPU Safety Check (Mandatory Before Any Engine/SPRT Test)

Before running **any** `shamata_arena.exe` command (`sprt`, `match`, `tactics`, `sts`, `stability`, `gm-match`), `texel_tuner.exe`, or heavy `cargo test` / `cargo build`:
1. Check if `shamata_lichess.exe` is currently running:
   ```powershell
   Get-Process shamata_lichess -ErrorAction SilentlyContinue
   ```
2. If `shamata_lichess.exe` **is running**, **do NOT run** any SPRT, match, or engine test (not even in the background), and immediately **warn the user** that `@ShamataBot` is live on Lichess so CPU capacity must be protected.
3. Also note that `cargo build --release --features lichess` cannot overwrite `target/release/shamata_lichess.exe` while it is running (`Access is denied`).

## Step-by-Step Procedure

1. **Fetch Latest Games & Scan Telemetry (1 Command)**
   Run [fetch_and_scan.ps1](./scripts/fetch_and_scan.ps1):
   ```powershell
   powershell -ExecutionPolicy Bypass -File .agents\skills\lichess-rc-loop\scripts\fetch_and_scan.ps1
   ```
   This downloads all latest games of the authenticated bot account (`lichess.local.toml`) into `data/lichess_games/ShamataBot.pgn`, summarizes W/D/L per opponent & time control, and flags every move in `telemetry.jsonl` with:
   - Evaluation drops `>= 90 cp` between consecutive moves,
   - Sudden `0 cp -> <= -120 cp` horizon/repetition drops,
   - Clock scrambles (`our_time_ms < 10000`).

2. **Targeted Root-Cause Verification**
   - Extract the exact pre-blunder `fen` directly from `telemetry.jsonl` (or reconstruct from `ShamataBot.pgn`).
   - Reproduce fast with `target/release/shamata.exe` (`go movetime 500`..`1000`) to determine whether the mistake comes from:
     - **Evaluation (`src/eval.rs` / `src/eval_weights.rs`)**: static misassessment even at high depth,
     - **Search / Pruning (`src/search.rs` / `src/see.rs`)**: tactical reply pruned by LMP/futility/SEE or over-reduced by LMR,
     - **Config / Time / Mode (`lichess.toml`, `src/uci.rs`, `src/human.rs`)**: clock burn, ponder budget, or `HumanMode` vs `Objective` settings.

3. **Update Regression Suite & Living RC Plan**
   - Add verified critical FENs to `tools/lichess_cases.epd` and run a quick check:
     `.\target\release\shamata_arena.exe tactics .\target\release\shamata.exe 600 tools\lichess_cases.epd`
   - Always rebuild **with** `--features lichess` so `shamata_lichess.exe` does not stay stale:
     `cargo test --release --features lichess` and `cargo build --release --features lichess`
   - Update the living release candidate plan (`Docs/PLAN_v0.19.md` or active `Docs/PLAN_v*.md`) with:
     - Updated game table & telemetry observations,
     - Implemented RC changes & rationale,
     - Open hypotheses / backlog ideas,
     - Exact PowerShell `shamata_arena.exe` match/SPRT commands for the user to run locally (never run long SPRT matches inside the agent).


4. **Mandatory Pre-Release Enterprise Audit (Before Every Release / GitHub Tag)**
   Before declaring any `v*` release ready or pushing a release tag to GitHub, always run:
   ```powershell
   powershell -ExecutionPolicy Bypass -File tools\release_audit.ps1
   ```
   This enforces `.gitignore` & secret hygiene, `cargo fmt --check`, `cargo clippy --all-targets --features lichess -- -D warnings`, `cargo test --release --features lichess`, `cargo build --release --features lichess`, and UCI `id name Shamata <version>` verification.
