<p align="center">
  <img src="assets/shamata-logo.jpg" alt="Shamata Chess Engine Logo" width="150" />
</p>

# Shamata Chess Engine (v0.20.0)

**100% Original Classical UCI Chess Engine in Rust — Super-GM Strength (`2800+` Stockfish-Calibrated), Prophylactic Human Risk Analysis & Native Lichess Bot.**

Shamata is built completely from scratch in Rust with **zero neural networks** and **zero derivative/cloned engine code**. It shares a single high-speed classical search core across two complementary modes:

1. **Pure Classical Tournament Mode (`HumanMode = false`):** Maximum playing strength using Plain Magic Bitboards, Principal Variation Search (PVS), Lazy SMP, 4-bucket cache-line TT, 1/2/4-ply Continuation History, Dual Correction History, Incremental PSQT + O(1) Lazy Evaluation, Polyglot Opening Book, and 3/4/5-piece Syzygy Tablebases.
2. **Practical HumanGM & Broadcast Studio Mode (`HumanMode = true`):** Built to run **side-by-side with Stockfish** in a broadcast studio, as a **full-strength practical GM** (`2900` Elo range), or as a realistic **`800–3000` Elo** sparring partner. Rather than distorting strong play with artificial blunders, Shamata evaluates top MultiPV lines for **prophylaxis, opponent pressure (`OppPressure`), path robustness, and practical risk** — breaking near-equal ties (`<= 12 cp`) in favor of the most humanly punishing, resilient move.

---

## Project Status — Final Classical HCE Release (`v0.20.0`)

**`Shamata v0.20.0` concludes the pure classical Hand-Crafted Evaluation (HCE) era.**

- **Verified Strength Gain:** **`+54.3 ± 35.0` Elo** vs `v0.19.0` (`+68 =95 -37`, `57.8%`, `LOS 99.9%` over 200 SPRT games) with **`64/64` release tests** passing.
- **Next Chapter:** Active engine development has moved to the separate **Shamata NNUE** project. `Shamata v0.20.0` remains frozen as a self-contained classical UCI engine & Lichess bot (ready for CCRL/CEGT submission).

---

## Quick Start (Out-of-the-Box Windows Release)

1. Download **`Shamata-0.20.0-Windows-x64.zip`** (or **`shamata-0.20.0.exe`**) from the [Releases](../../releases) page or `release/` folder.
2. Open your chess GUI (**Shredder**, **Aquarium**, **Arena**, **Lucas Chess**, **ChessBase**, **En Croissant**, or **Shamata GUI**) and install **`shamata-0.20.0.exe`** (or `shamata.exe`) as a UCI engine.
3. The included Polyglot opening book **`books/gm2001.bin`** is detected automatically when `OwnBook = true`.
4. *(Optional)* Point `SyzygyPath` to your 3/4/5-piece Syzygy `.rtbw`/`.rtbz` folder for exact endgame play.
5. *(Optional)* Use **`shamata_lichess.exe`** + **`lichess.toml`** to run Shamata directly as a native Lichess Bot (see [Native Lichess Bot](#native-lichess-bot-shamata_lichessexe)).

---

## Verified Strength & Stockfish `2800` Calibration (`v0.18.0`)

All `v0.18.0` matches were run under identical conditions (`10s + 0.1s` increment, `4` threads, Polyglot book `tools/openings.epd` with 2-game color-reversed pairs) against **Stockfish (`UCI_LimitStrength = true`, `UCI_Elo = 2800`)**:

| Engine / Mode | Games | Score (`W = D - L`) | Win Rate | Elo vs SF `2800` | LOS | Notes |
| :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| **`Shamata 0.18.0` (`HumanMode = true`)** | **100** | **`+57 =15 -28`** | **`64.5%`** | **`+103.7 ± 66.1`** | **`99.9%`** | Full-strength Practical GM tie-break (`<= 12 cp`) |
| **`Shamata 0.18.0` (`Objective`)** | **100** | **`+55 =18 -27`** | **`64.0%`** | **`+100.0 ± 64.5`** | **`99.9%`** | Pure classical PVS (`+68.6 Elo` over `0.17.0`) |
| `Shamata 0.17.0` (`Objective` baseline) | 100 | `+46 =17 -37` | `54.5%` | `+31.4 ± 62.9` | `83.8%` | Previous release baseline |

### Quality & Tactical Suite Gates (`0.18.0` vs `0.17.0`)

| Suite | `Shamata 0.18.0` | `Shamata 0.17.0` | Delta |
| :--- | :--- | :--- | :--- |
| **`stability`** (`d6..d18`, 60 pos) | MeanVol `13.14 cp`, Flip-Flops `106`, `991.4s` | MeanVol `13.59 cp`, Flip-Flops `152`, `1457.7s` | **`-46` flip-flops, ~32% faster** |
| **`sts`** (`100 ms/pos`, 751 pos) | **`5009 / 7510` (`66.7%`)** in `70.5s` | `4944 / 7510` (`65.8%`) | **`+65` pts (`+0.9%`)** |
| **`tactics`** (`250 ms/pos`, 120 pos) | **`64 / 120` (`53.3%`)** in `15.25s` | `63 / 120` (`52.5%`) | **`+1` solved** |
| **Unit Tests** (`cargo test --release`) | **48 / 48 passing** | `25 / 25` passing | **`+23` regression & studio tests** |

### Historical Progression

| Version | Key Improvements | Self-Play / Calibration Milestone |
| :--- | :--- | :--- |
| `0.10.0` | Persistent `SearchPool`, 1/2-ply ContHist, Dual CorrHist | `50.0%` (`+3 =2 -3`) vs SF `2800` |
| `0.11.0` | 4-slot 64B TT, SEE ProbCut, QSearch quiet checks | `68.8%` (`+5 =1 -2`) vs SF `2850` |
| `0.12.0` | STS GM eval: Bishop vs Knight, Center Duo, King Activity | `+137.0 Elo` vs `0.11.0` |
| `0.13.0` | 4-ply ContHist, Pawn-Threat Ordering, 259k-GM PSQTs | `+43.7 Elo` vs `0.12.0` |
| `0.14.0` | Incremental PSQT/Phase, O(1) Lazy Eval, Non-Linear Mobility | `31.2%` (`+1 =3 -4`) vs SF `2900` |
| `0.15.0` | 2-stage TT-First `MovePicker`, Connected Passers, Ponder & Studio | `+88.7 Elo` vs `0.14.0` |
| `0.16.0` | Eval & search refinements (`release/shamata-0.16.0.exe` baseline) | Classical second-opinion baseline |
| `0.17.0` | Calibrated GM WDL, equal-depth MultiPV, `SparringFocus` / `Style` | `+31.4 ± 62.9` (`54.5%`) vs SF `2800` (100 games) |
| `0.18.0` | Dual-phase Eval, MultiPV 2.0, Direct Check Guard, Practical GM Tie-Break & Native Lichess Bot | `+100.0 Elo` (Objective) / `+103.7 Elo` (HumanGM) vs SF `2800` (`LOS 99.9%`) |
| `0.19.0` | Stockfish 19 WDL Distillation (`K_sf = 0.01166`), Pre-Root Repetition & Queen-Trap Fixes, Auto Human/Bot Lichess Switch, `UCI_LimitStrength` Elo Curve | `+36.6 Elo` vs `0.18.0` (`200g SPRT`, `LOS 96.5%`), `79.2%` (`+231.9 Elo`) vs SF `2400` |
| **`0.20.0`** | **Final Classical HCE Release — Data-Driven Texel Recalibration (`84,221` quiet positions incl. 45 Lichess games + `12,000` SF19 WDL distillations, `-8.05% Val MSE`) & `fetch_and_scan.ps1` Root Fix** | **`+54.3 ± 35.0 Elo` vs `0.19.0` (`200g SPRT`, `LOS 99.9%`)** |

---

## Concept: Prophylaxis, `HumanMode` & Studio Telemetry

Classical engines assume both sides will find every `0.00` tightrope resource. In real human games — even at the `2700+` Super-GM level — practical difficulty matters:

- **Practical GM Decision Layer (`HumanMode = true`, `!UCI_LimitStrength`):**
  - Searches **MultiPV** lines at full depth with **per-line Aspiration Windows** and TT-warm shallow stability checks.
  - Never deviates from forced mates or clear tactical wins, and caps practical tie-break concessions at **`GM_MAX_DROP_CP = 12 cp`**.
  - Within that `<= 12 cp` band, prefers moves with lower **Only-Move / Tightrope Risk (`0–100`)**, higher **Opponent Pressure (`OppPressure`)**, and cleaner practical stability across `Style` (`Balanced`, `Attack`, `Defense`, `Practical`).
- **Computer-Move & Prophylaxis Detection:** Compares shallow vs. deep search trajectories and candidate sharpness to flag inhuman tactical jumps (`Tag: Computer-Move`) and moves that restrict the opponent's counterplay.
- **Objective vs. Human WDL (`ObjWDL` vs. `HumanWDL`):** Contrasts cold engine expectations (`Win / Draw / Loss` per mille) with practical human odds factoring in `Sharpness`, `UCI_Elo`, and `TimePressure`.
- **Backwards-Compatible Broadcast Telemetry (`BroadcastJson = true`):** Emits human-readable UCI `info string` commentary alongside structured `SHAMATA_JSON` packets (preserving all legacy keys while adding `pv_line`, `node_share`, `prophylaxis`, and `eval_trajectory` for broadcast overlays and Shamata GUI).

---

## `TimePressure` & Clock-Aware Practicality

The UCI option **`TimePressure`** (`spin`, `0..100`, default `0`) models how time trouble affects both human WDL estimation and practical move selection.

### Automatic Clock Mapping (`TimePressure = 0`)
When `TimePressure = 0` and the GUI sends `wtime` / `btime`, Shamata computes `auto_tp` dynamically from remaining clock time:

| Remaining Clock (`our_t`) | Base `auto_tp` | Opponent `3x` Time Bonus (`opp_t > 3 * our_t`) | Effective `TimePressure` |
| :--- | :---: | :---: | :--- |
| `>= 180s` (3+ min) | `0%` | `+15%` | `0%` (or `15%` if 3x behind) |
| `60s – 179s` | `20%` | `+15%` | `20%` (or `35%`) |
| `30s – 59s` | `45%` | `+15%` | `45%` (or `60%`) |
| `10s – 29s` | `65%` | `+15%` | `65%` (or `80%`) |
| `< 10s` | `85%` | `+15%` | `85%` (or `100%`) |

> **Full-Strength Protection (`UCI_LimitStrength = false`):** When playing at full Super-GM strength with `TimePressure = 0` (auto), `auto_tp` is **capped at `35%`**. Shamata uses the clock signal to adjust `HumanWDL` and practical tie-breaks without ever triggering artificial depth caps or softmax blunders.

### Manual `TimePressure` Thresholds (`1..100`)
When you explicitly set `TimePressure` to a non-zero value (e.g. for sparring or broadcast simulation), the following behavioral thresholds apply:

| `TimePressure` | `MultiPV` Minimum | Search Depth Cap | Move Selection Behavior |
| :---: | :---: | :---: | :--- |
| **`0`** | `2` (fast clock) / `3` (slow) | Uncapped | Auto `auto_tp` from `wtime`/`btime` (capped `<= 35%` at full strength) |
| **`1 – 39`** | `2` / `3` | Uncapped | Full GM strength (`<= 12 cp` Practical tie-break); `HumanWDL` reflects pressure |
| **`40 – 59`** | `5` | Uncapped | Enters **Softmax Blunder Sampling** (`tp_temp = (tp - 30) * 1.1`) |
| **`60 – 64`** | `5` | `max_depth <= 7` | Shallow horizon + softmax sampling |
| **`65 – 84`** | `5` | `max_depth <= 7` (PV probe `<= 5`) | Compressed tactical horizon + stronger softmax variance |
| **`85 – 100`** | `5` | `max_depth <= 5` | Severe scramble mode (`<= 5` ply) + high blunder temperature |

---

## Native Lichess Bot (`shamata_lichess.exe`)

Shamata includes a dedicated, zero-bloat native Lichess Bot runner behind an optional Cargo feature (`lichess`), keeping `shamata.exe` 100% pure UCI with zero network dependencies.

### Features
- **Configuration (`lichess.toml`):** Clean TOML config with `LICHESS_TOKEN` environment variable support (or untracked `lichess.local.toml` override so tokens are never committed).
- **Hybrid Book & 7-Piece Tablebases:** Uses local Polyglot (`books/gm2001.bin`), local 3–5 piece Syzygy (`syzygy/`), and optional root fallback to the **Lichess Cloud Tablebase API** (`tablebase.lichess.ovh/standard`) for 6–7 piece endgames.
- **Single-Game Focus & Pondering:** Plays 1 game at a time for 100% CPU/TT focus, with background pondering (`ponder = true`) on `pv[1]` sharing the warm Transposition Table.
- **Matchmaking & GM Etiquette:** Defaults to `standard` chess from `1+0` Bullet up to `60+0` Classical (no Ultra/Hyperbullet or correspondence), auto-aborts unstarted games after `45s`, accepts draw offers from move `20` only when `eval <= 0 cp`, never resigns by default (`allow_resign = false`), and logs per-move source/depth/eval/WDL telemetry.

### Running the Lichess Bot (PowerShell)
```powershell
# 1. Build the Lichess bot binary
cargo build --release --features lichess --bin shamata_lichess

# 2. Validate configuration, book, Syzygy path, and Lichess token
$env:LICHESS_TOKEN = "<your-lichess-bot-token>"
.\target\release\shamata_lichess.exe --check-config

# 3. Start the bot (uses lichess.toml in the current directory)
.\target\release\shamata_lichess.exe
```

---

## Architecture & Repository Structure

```text
├── src/
│   ├── board.rs              # Bitboards, mailbox, FEN, incremental Zobrist & PSQT/phase
│   ├── attacks.rs            # O(1) Plain Magic Bitboards
│   ├── movegen.rs            # Stack MoveList, pseudo-legal/tactical/quiet movegen & perft
│   ├── tt.rs                 # Lock-free 4-slot 64-byte cache-line Transposition Table
│   ├── search.rs             # PVS, MultiPV 2.0, Lazy SMP SearchPool, Direct Check Guard, LMR
│   ├── eval.rs               # Tapered & Lazy Evaluation, PawnTable, Prophylaxis, Endgame Scaling
│   ├── eval_weights.rs       # Texel-tuned classical weights & PSQTs
│   ├── human.rs              # Practical GM Tie-Break, Risk, WDL, Sharpness & SHAMATA_JSON
│   ├── uci.rs                # Non-blocking UCI loop (Ponder, OwnBook, Syzygy, TimePressure)
│   ├── book.rs               # Polyglot .bin opening book prober
│   ├── syzygy.rs             # 3/4/5-piece Syzygy WDL & DTZ integration
│   └── bin/
│       ├── shamata_arena.rs  # Automated UCI match runner, Elo/LOS, STS, tactics, stability & gm-match
│       ├── shamata_lichess.rs# Native Lichess Bot runner (feature = "lichess")
│       └── texel_tuner.rs    # Adam Texel parameter tuner
├── assets/shamata.ico        # Embedded Windows application icon (via build.rs)
├── books/gm2001.bin          # Included Polyglot GM opening book
├── tools/                    # EPD suites (openings, sts, tactics, stability, gm_studio)
├── lichess.toml              # Native Lichess Bot configuration
├── MANUAL.md                 # Exhaustive user & developer manual
├── Docs/ROADMAP.md           # Version history & future roadmap
└── LICENSE                   # GNU GPLv3
```

---

## Building from Source

Requires Rust (`stable` toolchain, e.g. `rustc 1.75+`):

```powershell
# Run all 63 unit tests (perft, WDL, MultiPV, Practical tie-break, JSON schema & tactical checks)
cargo test --release

# Build pure UCI engine (target/release/shamata.exe)
cargo build --release --bin shamata

# Build automated match & benchmark arena (target/release/shamata_arena.exe)
cargo build --release --bin shamata_arena

# Build native Lichess bot (target/release/shamata_lichess.exe)
cargo build --release --features lichess --bin shamata_lichess
```

---

## Benchmarks, Tools & Reproducibility

`shamata_arena.exe` provides built-in, reproducible test harnesses for every aspect of engine strength and studio quality:

```powershell
# 1. Depth-stability & flip-flop benchmark (d6..d18) against a baseline binary
.\target\release\shamata_arena.exe stability .\target\release\shamata.exe 18 tools\stability.epd .\release\shamata-0.20.0.exe

# 2. GM decision & CP-deviation benchmark
.\target\release\shamata_arena.exe gm-match .\target\release\shamata.exe 250 tools\gm_studio.epd .\release\shamata-0.20.0.exe

# 3. Tactical suite (120 positions) & Strategic Test Suite (STS)
.\target\release\shamata_arena.exe tactics .\target\release\shamata.exe 250 tools\tactics.epd
.\target\release\shamata_arena.exe sts .\target\release\shamata.exe 100 50 tools\sts.epd

# 4. Calibrated match vs Stockfish UCI_Elo 2800 (10s+0.1s, 4 threads, book, Objective vs HumanGM)
.\target\release\shamata_arena.exe match .\target\release\shamata.exe <path-to-stockfish.exe> 100 10000 100 2800 4 true tools\openings.epd 2
.\target\release\shamata_arena.exe match .\target\release\shamata.exe <path-to-stockfish.exe> 100 10000 100 2800 4 true tools\openings.epd 2 human
```

> **Note on Large Training Data & PGN Archives:** To keep the Git repository fast and lightweight, large Texel training datasets and full multi-hundred-game PGN archives are published as separate **GitHub Release assets** rather than committed directly to Git.

---

## Documentation & License

- **Full User & Developer Manual:** [MANUAL.md](MANUAL.md)
- **Development Roadmap:** [Docs/ROADMAP.md](Docs/ROADMAP.md)
- **License:** GNU General Public License v3.0 ([LICENSE](LICENSE))
