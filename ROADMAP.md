# Shamata Chess Engine — Release Roadmap

## Completed
- **Phase 1 (v0.1.0):** Original 64-bit bitboard architecture, Hyperbola Quintessence sliding attacks, `perft`-verified move generation, basic UCI.
- **Phase 2 (v0.2.0):** CCRL-grade search core — Zobrist hashing, repetition/50-move detection, configurable Transposition Table (`Hash`), Tapered Evaluation, PVS, Quiescence Search, Aspiration Windows, Null Move Pruning, Reverse Futility Pruning, LMR, Killer/History ordering, Multi-PV, time management, `bench`.
- **Phase 3 (v0.3.0):** Humanity, Practicality & Risk Layer — Only-Move / Narrow-Path risk detection (own tightrope vs opponent pressure), Depth-Stability computer-move detection, tactical tension, `HumanMode`, `Style` (`Balanced`, `Attack`, `Defense`, `Practical`), `SparringFocus` (`Normal`, `TestDefense`, `TestEndgame`, `TestTactics`), `TimePressure` (0..100%), smooth `UCI_Elo` (800..2800), and commentator UCI `info string` explanations.
- **Phase 4 (v0.4.0):** Multi-Core Lazy SMP & Live Broadcast Studio — Lock-free atomic Transposition Table (`AtomicU64` XOR-verified), UCI `Threads` (1–64), non-blocking UCI loop with instant `stop` during `go infinite`, `UCI_ShowWDL` (Objective WDL & Human WDL comparison), live intermediate depth broadcast updates, and `BroadcastJson` (`SHAMATA_JSON`) telemetry for OBS/TV overlays.
- **Phase 5 (v0.10.0–v0.16.0):** Grandmaster Search & Evaluation Core — Plain Magic Bitboards, SEE & SEE-filtered ProbCut, 4-slot cache-line TT, Singular/Double/Negative Extensions, 1/2/4-ply Continuation History, Dual Correction History, Incremental PSQT/Phase + O(1) Lazy Eval, Texel-tuned classical weights (`src/eval_weights.rs`), Polyglot Opening Book, and 3/4/5-piece Syzygy Tablebases.
- **Phase 6 (v0.17.0 — Current):** Second Opinion & d18–d24 Sparring Calibration — Calibrated GM WDL probabilities (`compute_objective_wdl` + Syzygy root `UCI_ShowWDL`), equal-depth sorted MultiPV (`!is_root` IIR guard & root LMR cap), king-zone tactical width preservation, and `SparringFocus` (`TestDefense`, `TestEndgame`, `TestTactics`) / `Style` stability at deeper searches.

## Planned Next
- **Long Arena Verification & Telemetry Polish:** Run `shamata_arena` tactical suite and head-to-head verification matches against `v0.16.0` (`release/shamata-0.16.0.exe`).
- **Tactical & Positional Refinement:** Continue selective Texel/tactical calibration without sacrificing search breadth or centipawn comparability alongside Stockfish.
