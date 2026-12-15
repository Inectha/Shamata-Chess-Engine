# Shamata Chess Engine — User Manual (v0.18.0)

Welcome to **Shamata**: a 100% original UCI chess engine built from scratch in Rust with zero neural networks. Shamata combines pure classical tournament strength (~2950–3000 Elo on 4 cores with an opening book and 5-piece Syzygy tablebases) with a switchable **Humanity, Practicality & Studio Broadcast layer**.

---

## 1. The Concept & Philosophy Behind Shamata

### Why Shamata Exists
Modern chess engines fall into two extremes:
1. **Superhuman Calculators (e.g., Stockfish):** Practically unbeatable, yet blind to human difficulty. They score a fragile, inhuman 10-move tactical tightrope the exact same as a natural, solid move, and often show `0.00` (95% draw) in chaotic positions where humans are almost guaranteed to make a mistake.
2. **Casual Human-Imitator Bots:** Simulate average online mistakes, but lack grandmaster-level depth, speed, and analytical authority.

**Shamata bridges this gap** with a **single shared search core** that serves two distinct purposes:
- **Pure Classical Competitor (`HumanMode = false`):** Competes at ~2950–3000 Elo using 100% original classical chess algorithms in Rust — no neural networks, no cloned code.
- **Grandmaster Broadcast & Sparring Partner (`HumanMode = true`):** Designed to sit **right next to Stockfish** in a broadcast studio (for commentators like Peter Svidler or Peter Leko) to answer the question: *"We see what Stockfish wants — but what is actually playable for a human, and why?"* It also doubles as a realistic, Elo-calibrated sparring partner (`800–3000`) that plays with human character rather than artificial random blunders.

### How the Humanity & Risk Layer Works
When `HumanMode = true` is enabled, Shamata evaluates the top candidate lines (`MultiPV >= 5`) across five human-centered dimensions:
1. **Only-Move / Tightrope Risk (`own_only_move_gap`):** Measures how narrow the path is after your move. Moves that only survive via a single razor-thin line receive a risk penalty (`Risk: Risky` or `Tightrope / Only-Move`).
2. **Opponent Pressure (`opp_only_move_gap`):** Measures whether a move forces the *opponent* to find a single narrow saving reply (`OppPressure: High`), rewarding practical pressure in sharp games.
3. **Computer-Move Detection (`depth_jump_cp`):** Compares shallow evaluation (`depth 2–3`) against deep search. If a move looks bad or invisible at shallow depth and only works deep in the tree, Shamata flags it with `Tag: Computer-Move`.
4. **Sharpness & Tactical Tension (`0–100`):** Combines move spreads, tactical instability (quiescence vs static eval), and tightrope risk into a clear label: `Calm`, `Balanced`, `Sharp`, or `Critical / Knife-Edge`.
5. **Objective WDL vs. Human WDL (`ObjWDL` vs `HumanWDL`):** Computes both cold engine Win/Draw/Loss odds and practical human odds—showing when a "0.00" engine draw is actually a 50/50 knife-edge fight for humans under time pressure (`TimePressure`) or at a given rating (`UCI_Elo`).

---

## 2. Key Files & Folders

- **Engine (latest release):** `release/shamata-0.18.0.exe` (and `release/shamata.exe`)
- **Native Lichess Bot:** `release/shamata_lichess.exe` + `release/lichess.toml` (with `LICHESS_TOKEN` env var or `lichess.local.toml`)
- **Opening Book (Polyglot):** `release/books/gm2001.bin` (also in `books/gm2001.bin`)
- **Endgame Tablebases (3-, 4-, and 5-piece Syzygy):** `syzygy/` (290 official files)
- **Game Database (SAN PGN):** `tools/all_matches.pgn` (all arena calibration matches, including games against Stockfish)
- **Previous Baselines:** `baselines/shamata-*.exe`

---

## 3. Quick Start in Any Chess GUI (Shredder, Lucas Chess, Arena, ChessBase, Shamata GUI)

1. Open your chess GUI and select **Add / Install UCI Engine**.
2. Browse to **`release/shamata-0.18.0.exe`**.
3. Open **Engine Options** and apply one of the three recommended profiles below.

> **Syzygy Path Tip:** When loading `release\shamata-0.18.0.exe`, set `SyzygyPath` to `..\syzygy` or the full path to the `syzygy` folder (for example, `C:\Users\arjan\OneDrive\Github\Shamata Chess Engine\syzygy`).

---

## 4. Three Recommended Profiles

### A. Pure Tournament Mode (Maximum Strength / CCRL)
Use this for maximum playing strength without human adjustments:
- `HumanMode`: `false`
- `UCI_LimitStrength`: `false`
- `Threads`: `4` *(or the number of physical CPU cores on your PC)*
- `Hash`: `128` or `256` *(MB)*
- `OwnBook`: `true` *(automatically uses `books/gm2001.bin`)*
- `SyzygyPath`: `..\syzygy`
- `UCI_ShowWDL`: `true` *(optional, displays Win/Draw/Loss probabilities)*

### B. Human-Like Sparring Partner Mode (Training & Practice)
Use this to play against a human-feeling opponent tuned to your target rating and training goal:
- `HumanMode`: `true`
- `UCI_LimitStrength`: `true`
- `UCI_Elo`: choose between `800` and `3000`
- `Style`: `Balanced`, `Attack`, `Defense`, or `Practical`
- `SparringFocus`: `Normal`, `TestDefense`, `TestEndgame`, or `TestTactics`
- `TimePressure`: `0` to `100` *(e.g. `35` for mild time trouble, `75` for severe time trouble)*

### C. Commentator & Broadcast Studio Mode (Analysis Side-by-Side with Stockfish)
Use this in **Analyze / Infinite Analysis** mode to get live human risk and practicality commentary during broadcasts or game review:
- `HumanMode`: `true`
- `UCI_LimitStrength`: `false` *(analyzes at strong human GM level)*
- `MultiPV`: `3` or `5` *(Shamata automatically uses at least 5 candidate lines when `HumanMode` is active)*
- `UCI_ShowWDL`: `true`
- `BroadcastJson`: `true` *(for integration with Shamata GUI / live studio overlays)*
- `Style`: `Practical` *(or `Balanced`)*

---

## 5. All UCI Options Explained

| Option | Default | Range / Choices | Description |
| :--- | :--- | :--- | :--- |
| **`Hash`** | `64` | `1` – `2048` (MB) | Transposition Table size. `128`–`256` MB is ideal for normal games and analysis. |
| **`Threads`** | `1` | `1` – `64` | Number of CPU search threads (Lazy SMP). Set to your physical core count (e.g. `4` on an i5). |
| **`MultiPV`** | `1` | `1` – `10` | Number of principal variations displayed simultaneously. Automatically at least `5` in `HumanMode`. |
| **`Ponder`** | `true` | `true` / `false` | Allows thinking on the opponent's time (`go ponder` / `ponderhit`) in supported GUIs such as Shredder and Aquarium. |
| **`OwnBook`** | `false` | `true` / `false` | Enables probing the Polyglot opening book specified in `BookFile`. |
| **`BookFile`** | `books/gm2001.bin` | Path to `.bin` | Path to the Polyglot opening book file. |
| **`SyzygyPath`** | `syzygy` | Path to folder | Directory containing 3-, 4-, and 5-piece `.rtbw`/`.rtbz` Syzygy tablebase files. |
| **`UCI_ShowWDL`** | `false` | `true` / `false` | Outputs objective Win/Draw/Loss probabilities (in permille, e.g. `550 400 50` = 55% win, 40% draw, 5% loss). |
| **`UCI_LimitStrength`** | `false` | `true` / `false` | Enables Elo-calibrated sparring strength. |
| **`UCI_Elo`** | `2000` | `800` – `3000` | Target sparring Elo when `UCI_LimitStrength` is enabled. |
| **`HumanMode`** | `false` | `true` / `false` | Enables the **Humanity, Risk & Commentary layer** (only-move risk detection, computer-move tagging, and explanations). |
| **`BroadcastJson`** | `false` | `true` / `false` | Emits structured `info string SHAMATA_JSON {...}` packets alongside human-readable text for studio overlays and Shamata GUI. |
| **`Style`** | `Balanced` | `Balanced`, `Attack`, `Defense`, `Practical` | **Balanced**: neutral.<br>**Attack**: rewards checks, king attacks, and high tension.<br>**Defense**: favors solid structures, castling, and queen trades.<br>**Practical**: penalizes narrow "only-move" tightropes and favors natural moves. |
| **`SparringFocus`** | `Normal` | `Normal`, `TestDefense`, `TestEndgame`, `TestTactics` | **TestDefense**: actively attacks your king.<br>**TestEndgame**: steers toward queen trades and endgames.<br>**TestTactics**: seeks maximum tactical complications. |
| **`TimePressure`** | `0` | `0` – `100` | Models time trouble (%). At `0` in timed games (`wtime`/`btime`), Shamata auto-scales `auto_tp` below `180s` (`20%`), `60s` (`45%`), `30s` (`65%`), `10s` (`85%`), plus `+15%` if `opp_t > 3 * our_t` — capped at **`<= 35%`** when `UCI_LimitStrength = false` so full GM strength is never degraded. Manual values `>= 40` enable softmax blunder sampling (`MultiPV >= 5`), `>= 60` cap `max_depth <= 7`, and `>= 85` cap `max_depth <= 5`. |

---

## 6. Viewing Commentary in Your GUI or Studio

When **`HumanMode = true`** is enabled, Shamata outputs commentary using standard UCI `info string` lines:

1. **In Shredder / Arena / Lucas Chess / Aquarium:**
   - During infinite analysis (`go infinite`), live updates (`ShamataLive`, top-3 `Candidate` lines with `| Why: ...` reasons, and `Shamata Choice`) are emitted at every odd depth starting from depth 5.
   - When analysis stops or a move is played, Shamata prints the final breakdown for the chosen move.
   - *Tip:* In Shredder 13, `info string` commentary appears directly inside the main engine output panel. In GUIs that hide `info string` from the PV box (such as Aquarium or older Fritz versions), open the **UCI Log / Engine Console** window.
2. **In Shamata GUI / Studio Overlays (`BroadcastJson = true`):**
   - On every update, Shamata also emits **`info string SHAMATA_JSON {...}`**, allowing your app to render visual Sharpness meters, ObjWDL vs HumanWDL bars, and risk badges directly on screen.

### Understanding the Commentary Terms
- **`Sharpness` (`0–100`):** Measures how volatile or razor-sharp the position is (`Calm`, `Balanced`, `Sharp`, `Critical / Knife-Edge`).
- **`ObjWDL` vs `HumanWDL`:** Shows the gap between cold engine expectations (e.g. 90% draw for Stockfish) and real human winning/losing chances in a sharp position.
- **`Risk` (`Solid`, `Manageable`, `Risky`, `Tightrope / Only-Move`):** Indicates whether a move relies on a single narrow defensive/tactical line (*Only-Move Risk*).
- **`Tag: Computer-Move`:** Flags moves that look dubious at shallow depth and only work via deep tactical calculation — ideal for grandmaster commentators in a broadcast studio.
- **`OppPressure: High`:** Indicates the move puts heavy practical pressure on the opponent because they only have one narrow saving reply.

---

## 7. Built-In Arena & Native Lichess Bot

### `shamata_arena.exe` (Benchmark & Match Runner)
`target/release/shamata_arena.exe` provides built-in CLI tools for benchmarking and testing:
- **Depth-stability & flip-flop suite:** `shamata_arena.exe stability target/release/shamata.exe 18 tools/stability.epd release/shamata-0.17.0.exe`
- **GM decision & CP-deviation suite:** `shamata_arena.exe gm-match target/release/shamata.exe 250 tools/gm_studio.epd release/shamata-0.17.0.exe`
- **Tactical & STS suites:** `shamata_arena.exe tactics target/release/shamata.exe 250 tools/tactics.epd` and `shamata_arena.exe sts target/release/shamata.exe 100 50 tools/sts.epd`
- **Calibrated match:** `shamata_arena.exe match <engine_a> <engine_b> <games> <base_ms> <inc_ms> <elo_b> <threads_a> <book_a> [epd_file] [games_per_pos] [human]`
- All completed arena games are automatically appended in full standard SAN PGN format to **`tools/all_matches.pgn`**.

### `shamata_lichess.exe` (Native Lichess Bot)
Shamata includes a standalone Lichess Bot runner (`cargo build --release --features lichess --bin shamata_lichess`) configured via `lichess.toml`:
- **Token Security:** Set `$env:LICHESS_TOKEN = "lip_..."` or place `token = "lip_..."` in an untracked `lichess.local.toml` (never commit tokens to Git). Validate with `shamata_lichess.exe --check-config`.
- **Hybrid Book & 7-Piece Tablebases:** Combines local Polyglot (`books/gm2001.bin`), local 3–5 piece Syzygy (`syzygy/`), and optional Lichess Cloud Tablebase (`tablebase.lichess.ovh/standard`) fallback at the root for 6–7 piece endgames.
- **Matchmaking & GM Etiquette:** Plays 1 game at a time with background pondering (`ponder = true`), accepts standard games from `1+0` upwards, auto-aborts unstarted games after `45s`, accepts draws from move `20` when `eval <= 0 cp`, and never resigns by default (`allow_resign = false`).

---

## 8. How Shamata Is Built & Key Design Considerations

### Core Architecture (100% Original Rust)
- **Language & Build:** Written from scratch in **Rust** (2021 edition, `opt-level = 3`, fat LTO, single codegen unit) for C++-class performance combined with memory safety to prevent crashes during long tournaments.
- **Board & Move Generation:** 64-bit bitboards paired with a 64-square mailbox (`src/board.rs`), **Plain Magic Bitboards** for O(1) sliding attacks (`src/attacks.rs`), incremental Zobrist hashing (`src/zobrist.rs`), incremental Material/PSQT/Game-Phase updates, stack-allocated `MoveList` (zero heap allocations in search), and perft-verified move rules (`src/movegen.rs`).
- **Search (`src/search.rs`, `src/tt.rs`):**
  - **Principal Variation Search (PVS)** with Aspiration Windows and Quiescence Search (including QSearch TT, check evasions, and bitboard-filtered quiet checks at `qply == 0`).
  - **Lock-free 4-slot 64-byte cache-line bucketed Transposition Table** with generation aging.
  - **Persistent Lazy SMP `SearchPool` & `SearchMemory`** so multi-core worker threads, Pawn Hash Tables, 1/2/4-ply Continuation History, and Dual Pawn+Non-Pawn Correction History stay warm across moves with zero per-move allocation overhead.
  - **Pruning & Extensions:** 2-stage TT-first `MovePicker`, SEE (`src/see.rs`), Killers, Countermoves, Pawn-Threat-Aware ordering, LMR (including King-Zone Threat-Aware LMR), NMP with high-depth (`>= 12`) zugzwang verification, SEE-filtered ProbCut, Singular/Double/Negative Extensions, 7th-rank Passed Pawn Push Extensions, and King-Zone Invasion RFP Guards.
- **Classical Evaluation (`src/eval.rs`, `src/eval_weights.rs`):**
  - Tapered Middlegame/Endgame evaluation with **O(1) Lazy Evaluation**, persistent thread-local `PawnTable`, non-linear diminishing-returns mobility tables, Bishop vs. Knight imbalances, outposts, connected rooks, Rule-of-the-Square & connected passed pawns, quadratic king-zone safety + pawn-storm/open-file exposure, and endgame drawish scaling (opposite-colored bishops, single-wing rook endgames, zero-pawn stronger-side scaling).
  - Tuned and validated against **48,340 TWIC GM games** (259,357 quiet 2350+ positions), the **1,500-position Strategic Test Suite (STS)**, and direct matches against previous baselines and Stockfish (`2400–3000` Elo).

### Key Design & Practical Considerations
- **Consumer Hardware Efficiency:** Designed to run at high speed on a standard CPU (such as an Intel i5) without requiring a GPU or neural network inference.
- **Strict Regression & Bug Discipline:** Every optimization was A/B tested against the previous baseline in `shamata_arena` (for example, protecting tactical sacrifices like `Qg6!!` from over-aggressive pruning, eliminating per-move history allocations, and avoiding expensive quiet-move SEE checks that slowed NPS).
- **Windows & GUI Reliability:** Includes UTF-8 BOM stripping on UCI stdin for Windows pipes, executable-relative resource resolution for `books/` and `syzygy/`, 50-move draw dampening, and full Seven-Tag-Roster SAN PGN logging.

---

## 9. GUI-Specific Setup Guides

- **Shredder 13:**
  - Install via `Extras -> Engines -> Install Engine` -> select `shamata-0.15.0.exe`.
  - For **Live Studio Commentary**, enable `HumanMode = true` in engine parameters and start **Infinite Analysis**. All `ShamataLive`, `Candidate`, `Why`, and `Shamata Choice` lines appear live in the bottom analysis pane.
  - For **Sparring**, enable `HumanMode = true`, `UCI_LimitStrength = true`, and set `UCI_Elo` (`800–3000`).
- **Aquarium:**
  - Add UCI engine `shamata-0.15.0.exe` in the `Engines` tab.
  - Remember: **`UCI_Elo` is only active when `UCI_LimitStrength` is checked (`✓`).** Leave `UCI_LimitStrength` unchecked for full ~2950–3000 tournament strength, and set `MultiPV = 1` for matches (`MultiPV = 4` is only for analysis).
  - The top-table `Rating` column in Aquarium is a manual display label only; it does not limit engine strength.
- **Arena / Lucas Chess / En Croissant / ChessBase:**
  - Add `shamata-0.15.0.exe` as a UCI engine, set `Threads` to your physical cores, `Hash` to `128–256` MB, `OwnBook = true`, and `SyzygyPath` to your `syzygy` directory.

---

## 10. `SHAMATA_JSON` Broadcast Telemetry Specification (For GUI & Overlay Developers)

When `HumanMode = true` and `BroadcastJson = true` are set, Shamata emits a single-line JSON packet prefixed with `info string SHAMATA_JSON ` on every live update (`go infinite`) and after every move decision:

```json
{
  "live": false,
  "depth": 19,
  "sharpness": 62,
  "sharpness_label": "Sharp",
  "obj_wdl": [550, 380, 70],
  "human_wdl": [490, 220, 290],
  "engine_move": "e4e5",
  "human_move": "g1f3",
  "human_mode": true,
  "style": "Practical",
  "time_pressure": 0,
  "candidates": [
    {
      "move": "g1f3",
      "obj_cp": 82,
      "practical_cp": 88,
      "risk": 14,
      "depth_jump": 0,
      "opp_gap": 45,
      "computer_move": false,
      "reason": "Solid positional move",
      "pv_line": "g1f3 d7d5 d2d4",
      "node_share": 0.42,
      "prophylaxis": 12,
      "eval_trajectory": [75, 80, 82]
    }
  ]
}
```

- `obj_wdl` / `human_wdl`: `[win, draw, loss]` in **permille** (summing to `1000`, so `550` = `55.0%`).
- `risk`: `0–100` (`0–24` Solid, `25–49` Manageable, `50–74` Risky, `75–100` Tightrope / Only-Move).
- `computer_move`: `true` if `depth_jump >= 90` cp (or `own_only_move_gap >= 200` with `depth_jump >= 50` cp).

---

## 11. Building from Source & Troubleshooting FAQ

### Building from Source
1. Install Rust (`rustup`, Windows GNU or MSVC toolchain).
2. Run `cargo test --release` to verify all 48 unit tests (perft, incremental Zobrist & PSQT, staged movegen, WAC tactics, MultiPV 2.0, Practical tie-break, and `SHAMATA_JSON` schema).
3. Run `cargo build --release --bin shamata` to produce `target/release/shamata.exe` (and `cargo build --release --features lichess --bin shamata_lichess` for the native Lichess bot).

### Troubleshooting FAQ
- **Commentary does not appear during analysis:** Check that **`HumanMode`** is set to **`true`** in Engine Options (loading a new `.exe` resets options to defaults).
- **Syzygy tablebases are not used:** Verify `SyzygyPath` points to the folder containing `.rtbw`/`.rtbz` files (`..\syzygy` when running from `release\`, or the absolute path).
- **Engine plays weaker than expected in matches:** Make sure `UCI_LimitStrength = false`, `HumanMode = false`, and `MultiPV = 1`.
- **Cannot overwrite `.exe` on Windows:** Close Shredder/Aquarium/Chess GUI first so Windows releases the file lock.
