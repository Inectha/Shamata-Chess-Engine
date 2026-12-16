# Shamata Chess Engine — Release Roadmap

## Completed
- **Phase 1 (v0.1.0):** Original 64-bit bitboard architecture, Hyperbola Quintessence sliding attacks, `perft`-verified move generation, basic UCI.
- **Phase 2 (v0.2.0):** CCRL-grade search core — Zobrist hashing, repetition/50-move detection, configurable Transposition Table (`Hash`), Tapered Evaluation, PVS, Quiescence Search, Aspiration Windows, Null Move Pruning, Reverse Futility Pruning, LMR, Killer/History ordering, Multi-PV, time management, `bench`.
- **Phase 3 (v0.3.0):** Humanity, Practicality & Risk Layer — Only-Move / Narrow-Path risk detection (own tightrope vs opponent pressure), Depth-Stability computer-move detection, tactical tension, `HumanMode`, `Style` (`Balanced`, `Attack`, `Defense`, `Practical`), `SparringFocus` (`Normal`, `TestDefense`, `TestEndgame`, `TestTactics`), `TimePressure` (0..100%), smooth `UCI_Elo` (800..2800), and commentator UCI `info string` explanations.
- **Phase 4 (v0.4.0):** Multi-Core Lazy SMP & Live Broadcast Studio — Lock-free atomic Transposition Table (`AtomicU64` XOR-verified), UCI `Threads` (1–64), non-blocking UCI loop with instant `stop` during `go infinite`, `UCI_ShowWDL` (Objective WDL & Human WDL comparison), live intermediate depth broadcast updates, and `BroadcastJson` (`SHAMATA_JSON`) telemetry for OBS/TV overlays.
- **Phase 5 (v0.10.0–v0.16.0):** Grandmaster Search & Evaluation Core — Plain Magic Bitboards, SEE & SEE-filtered ProbCut, 4-slot cache-line TT, Singular/Double/Negative Extensions, 1/2/4-ply Continuation History, Dual Correction History, Incremental PSQT/Phase + O(1) Lazy Eval, Texel-tuned classical weights (`src/eval_weights.rs`), Polyglot Opening Book, and 3/4/5-piece Syzygy Tablebases.
- **Phase 6 (v0.17.0):** Second Opinion & d18–d24 Sparring Calibration — Calibrated GM WDL probabilities (`compute_objective_wdl` + Syzygy root `UCI_ShowWDL`), equal-depth sorted MultiPV (`!is_root` IIR guard & root LMR cap), king-zone tactical width preservation, and `SparringFocus` / `Style` stability at deeper searches (`+31.4 ± 62.9` Elo vs Stockfish `2800` over 100 games).
- **Phase 7 (v0.18.0):** Dual-Phase Eval, MultiPV 2.0, Practical GM Decision Layer & Native Lichess Bot —
  - Dual-phase evaluation & king-zone prophylaxis (`src/eval.rs`), **MultiPV 2.0** with per-line Aspiration Windows, **Direct Check Guard** at `depth <= 4`, and **Critical-Moment Time Management**.
  - **Practical HumanGM Layer (`<= 12 cp` tie-break band)** with TT-warm path robustness, `auto_tp` cap (`<= 35%`) at full GM strength, and backwards-compatible `SHAMATA_JSON` studio telemetry (`pv_line`, `node_share`, `prophylaxis`, `eval_trajectory`).
  - **Native Lichess Bot (`shamata_lichess.exe`):** Optional `lichess` Cargo feature with `lichess.toml`, `LICHESS_TOKEN`, background pondering, hybrid Polyglot + 3–5pc Syzygy + Lichess Cloud 7-piece tablebases.
  - **100-Game Stockfish `2800` Calibration (`10s+0.1s`, `T=4`):** `Objective` **`+100.0 ± 64.5` Elo** (`+55 =18 -27`, `64.0%`, `LOS 99.9%`) and `HumanMode = true` **`+103.7 ± 66.1` Elo** (`+57 =15 -28`, `64.5%`, `LOS 99.9%`); **48/48 unit tests passing**.
- **Phase 8 (v0.19.0 — Current):** Stockfish 19 WDL Calibration, Auto-Matchmaking & HumanMode Elo Curve —
  - **Stockfish 19 WDL Distillation (`texel_tuner.rs`):** Calibrated evaluation weights (`src/eval_weights.rs`) against Stockfish 19 `UCI_ShowWDL` (`K_sf = 0.01166`, `-7.17% Val MSE`) to eliminate centipawn optimism, plus automated `tools/auto_tune.ps1` pipeline.
  - **Search & Eval Fixes:** Pre-root 2-fold repetition distinction (`is_search_repetition`), doubled/blocked passed-pawn fixes, exchange-balance & trapped-queen penalties, 6th/7th-rank passer & `attacks_opp_queen` pruning exemptions (`5/7` on `tools/lichess_cases.epd`).
  - **Lichess Bot & Studio Telemetry:** Automatic `HumanMode` vs humans / `Objective` (`Balanced`) vs `BOT` accounts, `SHAMATA_JSON` full `pv` + `headline` + `MultiPV` up to 6 candidates, and `UCI_LimitStrength` Elo calibration (`1400`/`1600`/`2000`/`2400`).

## Planned Next
- **2900+ Stockfish Calibration & CCRL Submission:** Run `2900` Elo calibration matches and submit `Shamata 0.18.0` to CCRL / CEGT rating lists.
- **Lichess Bot Live Rating & Telemetry:** Run `shamata_lichess.exe` on Lichess and tune opening book / time-management ergonomics from live games.
