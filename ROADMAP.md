# Shamata Chess Engine — Release Roadmap

## Completed
- **Phase 1 (v0.1.0):** Original 64-bit bitboard architecture, Hyperbola Quintessence sliding attacks, `perft`-verified move generation, basic UCI.
- **Phase 2 (v0.2.0):** CCRL-grade search core — Zobrist hashing, repetition/50-move detection, configurable Transposition Table (`Hash`), Tapered Evaluation, PVS, Quiescence Search, Aspiration Windows, Null Move Pruning, Reverse Futility Pruning, LMR, Killer/History ordering, Multi-PV, time management, `bench`.
- **Phase 3 (v0.3.0):** Humanity, Practicality & Risk Layer — Only-Move / Narrow-Path risk detection (own tightrope vs opponent pressure), Depth-Stability computer-move detection, tactical tension, `HumanMode`, `Style` (`Balanced`, `Attack`, `Defense`, `Practical`), `SparringFocus` (`Normal`, `TestDefense`, `TestEndgame`, `TestTactics`), `TimePressure` (0..100%), smooth `UCI_Elo` (800..2800), and commentator UCI `info string` explanations.
- **Phase 4 (v0.4.0):** Multi-Core Lazy SMP & Live Broadcast Studio — Lock-free atomic Transposition Table (`AtomicU64` XOR-verified), UCI `Threads` (1–64), non-blocking UCI loop with instant `stop` during `go infinite`, `UCI_ShowWDL` (Objective WDL & Human WDL comparison), live intermediate depth broadcast updates, and `BroadcastJson` (`SHAMATA_JSON`) telemetry for OBS/TV overlays.

## Planned for v1.0 Release
- **Phase 5 — Grandmaster & CCRL Strength Tuning (2800+):**
  - Static Exchange Evaluation (SEE) for capture ordering and QSearch pruning.
  - Magic Bitboards upgrade for maximum sliding attack speed.
  - Singular Extensions, Countermove Heuristic, and refined LMR/Futility formulas.
  - Automated self-play & gauntlet testing (`cutechess-cli`) + Texel evaluation tuning + empirical `UCI_Elo` calibration against CCRL benchmarks.
  - Optional Polyglot opening book support for thematic sparring & repertoire training.
