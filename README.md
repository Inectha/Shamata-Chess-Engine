# Shamata Chess Engine (v0.17.0)

**100% Original Classical UCI Chess Engine in Rust — Human Risk Analysis & Live Broadcast Commentary.**

Shamata is built completely from scratch in Rust with **zero neural networks** and **zero derivative/cloned engine code**. It shares a single fast search core across two distinct modes:
1. **Pure Classical Tournament Mode (`HumanMode = false`):** Maximum playing strength using Plain Magic Bitboards, Principal Variation Search, Lazy SMP, 4-bucket cache-line TT, 1/2/4-ply Continuation History, Dual Correction History, Incremental PSQT + O(1) Lazy Evaluation, Polyglot Opening Book, and 3/4/5-piece Syzygy Tablebases.
2. **Humanity, Practicality & Studio Broadcast Mode (`HumanMode = true`):** Designed to run **side-by-side with Stockfish** in a broadcast studio (or as a realistic `800–3000` Elo sparring partner) to answer: *"We see what the computer wants — but what is actually playable for a human, and why?"*

---

## Quick Start (Out-of-the-Box Windows Release)

1. Download **`Shamata-0.17.0-Windows-x64.zip`** (or **`shamata-0.17.0.exe`**) from the [Releases](../../releases) page or `release/` folder.
2. Open your chess GUI (**Shredder**, **Aquarium**, **Arena**, **Lucas Chess**, **ChessBase**, **En Croissant**, or **Shamata GUI**) and install **`shamata-0.17.0.exe`** (or `shamata.exe`) as a UCI engine.
3. The included Polyglot opening book **`books/gm2001.bin`** is detected automatically when `OwnBook = true`.
4. *(Optional)* Point `SyzygyPath` to your 3/4/5-piece Syzygy `.rtbw`/`.rtbz` folder for 100% exact endgame play.

---

## Verified Strength & Benchmarks (`v0.17.0`)

| Version | Key Improvements | Self-Play Elo Gain | vs. Stockfish Calibration (4 cores + book + 5pc Syzygy) |
| :--- | :--- | :--- | :--- |
| `0.10.0` | Persistent `SearchPool`, 1/2-ply ContHist, Dual CorrHist | `+88.7 Elo` vs `0.9.0` | **`50.0%` (`+3 =2 -3`)** vs Stockfish `2800` |
| `0.11.0` | 4-slot 64B TT, SEE ProbCut, QSearch quiet checks | `+43.7 Elo` vs `0.10.0` | **`68.8%` (`+5 =1 -2`)** vs Stockfish `2850` |
| `0.12.0` | STS GM eval: Bishop vs Knight, Center Duo, King Activity | `+137.0 Elo` vs `0.11.0` | `12.5%` (`+0 =2 -6`) vs Stockfish `3000` |
| `0.13.0` | 4-ply ContHist, Pawn-Threat Ordering, 259k-GM PSQTs | `+43.7 Elo` vs `0.12.0` | `18.8%` (`+0 =3 -5`) vs Stockfish `3000` |
| `0.14.0` | Incremental PSQT/Phase, O(1) Lazy Eval, Non-Linear Mobility | `+88.7 Elo` vs `0.13.0` | **`31.2%` (`+1 =3 -4`)** vs SF `2900` & **`+1 =1 -6`** vs SF `3000` |
| **`0.15.0`** | 2-stage TT-First `MovePicker`, Connected Passers, 7th-Rank Ext, Full Ponder & Studio Commentary | **`+88.7 Elo` vs `0.14.0`** | `18.8%` (`+0 =3 -5`, 3 long endgame draws) vs SF `3000` |
| `0.16.0` | Eval & search refinements (`release/shamata-0.16.0.exe` baseline) | — | Classical second-opinion baseline |
| **`0.17.0`** | Calibrated GM WDL curve, equal-depth & sorted MultiPV, king-zone tactical width, `SparringFocus` / `Style` d18–d24 tuning | — | Second opinion & d18–d24 sparring alongside Stockfish |

- **All 25/25 unit tests passing** (perft, incremental Zobrist & PSQT, staged movegen, WAC tactics, WDL symmetry & calibration, MultiPV depth/ordering, human risk/sparring & UCI combinations).
- **Game archive (full SAN PGN):** [tools/all_matches.pgn](tools/all_matches.pgn)

---

## Key Features

### Pure Classical Search & Evaluation
- **Bitboards & Magic Attacks:** 64-bit bitboards + Plain Magic Bitboards (`src/attacks.rs`), zero-allocation stack `MoveList` (`src/movegen.rs`).
- **Search (`src/search.rs`):** Lazy SMP persistent `SearchPool`, 2-stage TT-first `MovePicker`, Singular/Double/Negative Extensions, 7th-rank Passed Pawn Extensions, SEE-filtered ProbCut, NMP with `depth >= 12` verification, King-Zone Threat-Aware LMR & RFP Guard.
- **Evaluation (`src/eval.rs`):** Incremental Material/PSQT/Phase + O(1) Lazy Evaluation, thread-local `PawnTable`, non-linear mobility tables, Bishop vs. Knight imbalances, Rule-of-the-Square & connected passed pawns, quadratic king safety, and endgame drawish scaling.

### Humanity, Practicality & Broadcast Studio (`HumanMode = true`)
- **Only-Move / Tightrope Risk (`0–100`):** Penalizes narrow "tightrope" moves and highlights moves that force the opponent onto an only-move (`OppPressure: High`).
- **Computer-Move Detection:** Compares shallow vs. deep search to flag inhuman tactical jumps (`Tag: Computer-Move`).
- **Objective vs. Human WDL (`ObjWDL` vs. `HumanWDL`):** Contrasts cold engine expectations with practical human odds factoring in `Sharpness`, `UCI_Elo`, and automatic clock `TimePressure` (`wtime` vs `btime`).
- **Live Studio Telemetry:** Emits both human-readable UCI `info string` commentary (for Shredder, Arena, Lucas Chess, Aquarium) and structured `SHAMATA_JSON` packets (`BroadcastJson = true`) for custom broadcast overlays and Shamata GUI.

---

## Documentation

- **Full User & Developer Manual:** [MANUAL.md](MANUAL.md)
- **Development Roadmap:** [ROADMAP.md](ROADMAP.md)
- **License:** GNU General Public License v3.0 ([LICENSE](LICENSE))

---

## Building from Source

Requires Rust (`stable` toolchain, e.g. `rustc 1.75+` / `1.100+`):

```bash
# Run all 25 unit tests (including perft, WDL, MultiPV, sparring & tactical checks)
cargo test --release

# Build optimized release binary (target/release/shamata.exe)
cargo build --release --bin shamata

# Build automated match & tactical arena (target/release/shamata_arena.exe)
cargo build --release --bin shamata_arena
```

---

## Repository Structure

```text
├── src/
│   ├── board.rs          # Bitboards, mailbox, FEN, incremental Zobrist & PSQT/phase
│   ├── attacks.rs        # O(1) Plain Magic Bitboards
│   ├── movegen.rs        # Stack MoveList, pseudo-legal/tactical/quiet movegen & perft
│   ├── tt.rs             # Lock-free 4-slot 64-byte cache-line Transposition Table
│   ├── search.rs         # PVS, Lazy SMP SearchPool, MovePicker, pruning & extensions
│   ├── eval.rs           # Tapered & Lazy Evaluation, PawnTable, endgame scaling
│   ├── eval_weights.rs   # Texel-tuned classical weights & PSQTs
│   ├── human.rs          # Humanity, Risk, WDL, Sharpness & SHAMATA_JSON engine
│   ├── uci.rs            # Non-blocking UCI loop (incl. Ponder, OwnBook, Syzygy)
│   ├── book.rs           # Polyglot .bin opening book prober
│   ├── syzygy.rs         # 3/4/5-piece Syzygy WDL & DTZ integration
│   └── bin/
│       ├── shamata_arena.rs  # Automated UCI match runner, Elo/LOS, STS & tactics
│       └── texel_tuner.rs    # Adam Texel parameter tuner
├── books/gm2001.bin      # Included Polyglot GM opening book
├── tools/                # STS (1,500 pos), tactics, openings, and all_matches.pgn
├── MANUAL.md             # Exhaustive English manual
└── LICENSE               # GNU GPLv3
```
