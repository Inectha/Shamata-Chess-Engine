# Shamata Chess Engine — Concept- & Architectuurdocument

> **Doel van dit document:** Dit document legt het volledige concept, de architectuur en de ontwerpprincipes van **Shamata Chess Engine** vast. Het fungeert als **kompas en bewaker** voor alle verdere ontwikkeling van de engine, de Lichess-bot en de omliggende schaak-app/Studio-UI, zodat nieuwe features altijd trouw blijven aan de kernidentiteit van Shamata.

---

## 1. Missie & Kernidentiteit

**Shamata** is een **100% originele, klassieke UCI-schaakengine geschreven in Rust**, zonder neurale netwerken (geen NNUE) en zonder afgeleide of gekloonde enginecode.

Waar moderne NNUE-engines vaak als een "black box" werken die alleen één beste zet en één centipawn-getal uitspugen, heeft Shamata een tweeledige missie:

1. **Topniveau klassieke schaakkracht:** Bewijzen hoe ver een zuiver klassieke Hand-Crafted Evaluation (HCE) en moderne zoektechniek in Rust kunnen komen (`2800+` Stockfish-gekalibreerd; `v0.18.0` scoorde `+100.0 ± 64.5` Elo in `Objective` en `+103.7 ± 66.1` Elo in `HumanMode` tegen Stockfish `UCI_Elo = 2800`, en `v0.19.0` bouwt daarop voort met Stockfish 19 WDL-distillatie (`-7.17% Val MSE`) en datagedreven Lichess/SPRT-validatie).
2. **Praktisch schaakbegrip & transparantie:** Niet alleen berekenen wat *objectief* gelijk is als een machine 20 zetten lang één smal koorddanserpad vindt, maar begrijpen **hoe moeilijk een stelling is voor een mens**, **waar de tegenstander onder druk komt te staan (`OppPressure`)**, en **waarom** een zet praktisch beter of risicovoller is.

> [!IMPORTANT]
> **Kernprincipe:** Shamata's `HumanMode` op volle sterkte maakt **géén** kunstmatige blunders. Het gebruikt dezelfde krachtige zoekkern om tussen vrijwel gelijkwaardige zetten (`<= 12 cp` in `GM_MAX_DROP_CP`) de meest robuuste, menselijk lastige en profylactische zet te kiezen.

---

## 2. Eén Zoekkern, Vier Gebruiksmodi

Shamata deelt één snelle klassieke zoekkern (`src/search.rs` + `src/eval.rs`) over vier duidelijk gescheiden gebruiksprofielen:

| Modus | Configuratie | Doel & Gedrag |
| :--- | :--- | :--- |
| **1. Pure Tournament (`Objective`)** | `HumanMode = false`, `UCI_LimitStrength = false`, `Style = Balanced` | Maximale objectieve speelsterkte (`MultiPV = 1`), 100% neutrale Texel-getunede gewichten (`eval_weights.rs`) en actieve O(1) `LazyEval`. Bedoeld voor engine-toernooien (CCRL/CEGT), SPRT-tests en **BOT-vs-BOT** partijen op Lichess. |
| **2. Practical Super-GM (`HumanGM`)** | `HumanMode = true`, `UCI_LimitStrength = false` | Volle kracht met praktische tie-break: zoekt `MultiPV` (`2–3`) op volle diepte, wijkt nooit af van geforceerd mat of duidelijke winst, en kiest binnen `<= 12 cp` (`GM_MAX_DROP_CP`) de zet met het laagste eigen koorddanser-risico en de hoogste druk op de tegenstander. Bedoeld voor **menselijke Lichess-uitdagers** en serieuze analyse. |
| **3. Elo-Gekalibreerde Sparringpartner** | `UCI_LimitStrength = true`, `UCI_Elo = 800..3000` | Realistisch menselijk sparringgedrag over het hele spectrum (`800–3000` Elo): combineert dieptelimieten (`elo_depth`), bredere `MultiPV` en Elo-afhankelijke softmax-selectie (`elo_temperature` / `elo_max_drop_cp`), met mat-bescherming vanaf Elo `1200+`. |
| **4. Studio- & Broadcast-Analist** | `BroadcastJson = true` (met `HumanMode = true` óf `false`) | Emiteert live tussen-diepte updates én een gestructureerd `SHAMATA_JSON`-pakket met `ObjWDL` vs. `HumanWDL`, `Sharpness`, kandidaat-PV's, `Fragility`, `Computer-Move`-detectie en een leesbare `headline` voor GUI-overlays of commentaar naast Stockfish. |

---

## 3. Systeemarchitectuur & Ecosysteem

Shamata bestaat uit een zuivere UCI-library/binary zonder netwerkafhankelijkheden (`shamata.exe`) en vier gespecialiseerde ecosysteem-binaries:

```mermaid
flowchart TB
    subgraph Core["Pure Classical UCI Core (shamata.exe)"]
        B["Board, Bitboards & Zobrist (board.rs, attacks.rs, movegen.rs)"]
        E["Tapered & Lazy HCE + Prophylaxis (eval.rs, eval_weights.rs)"]
        S["PVS, MultiPV 2.0, Lazy SMP & TT (search.rs, tt.rs, see.rs)"]
        H["HumanGM & Studio Telemetry (human.rs)"]
        U["Non-blocking UCI Loop & Clock (uci.rs, book.rs, syzygy.rs)"]
        B --> E --> S --> H --> U
    end

    subgraph Ecosystem["Ecosysteem Binaries"]
        L["shamata_lichess.exe (--features lichess): Native Lichess Bot + 7pc Cloud TB + Telemetry"]
        TR["shamata_trainer.exe (--features lichess): Telemetry, PGN & Stockfish Swing Analyzer"]
        A["shamata_arena.exe: Match Runner, SPRT/Elo/LOS, STS, Tactics, Stability, GM-Match"]
        T["texel_tuner.exe: Adam Texel Tuner + SF19 WDL-Distillatie + K-ijking"]
    end

    UI["Shamata App / Studio GUI / Chess GUI"] <-->|"UCI + SHAMATA_JSON"| U
    L <-->|"Lichess Board/Bot API"| U
    L -->|"telemetry.jsonl & PGN"| TR
    TR -->|"Hypothesen & EPD"| Core
    A -->|"Spawns & Benchmarks"| Core
    T -->|"Updates src/eval_weights.rs"| E
```

### Overzicht van Modules & Binaries

| Bestand | Verantwoordelijkheid |
| :--- | :--- |
| `src/board.rs`, `src/bitboard.rs`, `src/attacks.rs`, `src/zobrist.rs` | 64-bit bitboards, mailbox, FEN-parsing, Plain Magic Bitboards, incrementele Zobrist-hashes en incrementele PSQT/fase-updates. |
| `src/movegen.rs`, `src/see.rs` | Stack-gealloceerde `MoveList`, getrapte zetgeneratie (TT, captures/promotions, killers/quiets), `perft`-geverifieerd, en Static Exchange Evaluation (SEE). |
| `src/tt.rs` | Lock-free 4-slot 64-byte cache-line Transposition Table (`AtomicU64` XOR-geverifieerd) voor Multi-Core Lazy SMP. |
| `src/search.rs` | Principal Variation Search (PVS), **MultiPV 2.0** (gelijke diepte + per-lijn Aspiration Windows), Lazy SMP `SearchPool`, 1/2/4-ply Continuation History, Dual Correction History, Singular/Double/Negative Extensions, SEE-ProbCut, Direct Check Guard & QSearch. |
| `src/eval.rs`, `src/eval_weights.rs` | Dual-phase Tapered Evaluation, O(1) Lazy Eval, `PawnTable`, koningsveiligheid S-curve, ingesloten dame/toren-mobiliteit, vrijpion- & blokkade-analyse, en Texel-getunede gewichten. |
| `src/human.rs` | De praktische beslislaag: risicoprobes, `ObjWDL` vs. `HumanWDL`, `Sharpness`, `Style` & `SparringFocus`, Elo-kalibratie, commentator-output en `SHAMATA_JSON`. |
| `src/uci.rs`, `src/book.rs`, `src/syzygy.rs` | Non-blocking UCI-loop met `Ponder`, Polyglot openingsboek (`books/gm2001.bin`), 3–5-stukken Syzygy WDL/DTZ, en `compute_move_budget` (fase- & klokbewust tijdmanagement met `auto_tp`). |
| `src/bin/shamata_lichess.rs` | Optionele (`--features lichess`) Lichess-bot: automatische modus-switch (**Mens -> `HumanGM`**, **BOT -> `Objective`**), 1 actieve partij tegelijk, pondering, 7-stukken Cloud Tablebase fallback, en automatische logging naar `engine_output.log` + `telemetry.jsonl`. |
| `src/bin/shamata_trainer.rs` | Optionele (`--features lichess`) data- & swing-analyzer: correleert Lichess `telemetry.jsonl`, lokale `uci_telemetry.jsonl`, `engine_output.log`, `ShamataBot.pgn` en Stockfish-second-opinions (`--sf-top`, `--include-uci`, `--export-epd`) voor `Docs/EXPERIMENTS.md`. |
| `src/bin/shamata_arena.rs` | Geautomatiseerde test- en kalibratie-arena (`match`, `sprt`, `sts`, `tactics`, `stability`, `gm-match`). |
| `src/bin/texel_tuner.rs` | Adam-optimizer die stille posities (TWIC GM-partijen, Lichess-partijen en arena-matches) combineert met Stockfish 19 WDL-distillatie (`data/sf19_eval_cache.tsv`) en `Val MSE`-guard om `src/eval_weights.rs` bij te werken. |

---

## 4. De Menselijke & Praktische Beslislaag (`src/human.rs`)

Dit is het onderscheidende hart van Shamata — wat Shamata tot meer maakt dan een standaard UCI-engine:

### 4.1 Profylaxe & Koorddanser-Analyse
Voor topkandidaten uit MultiPV voert `decide_human_move` TT-warme ondiepe risicoprobes uit (`probe_move_risk`) en analyseert het de dieptetrajectorie:
- **`own_only_move_gap` & `fragility_score` (`0..100`):** Meet of een zet de speler op een smal koord dwingt waarop één onnauwkeurigheid direct verliest.
- **`opp_only_move_gap` (`OppPressure`):** Meet of een zet de tegenstander dwingt tot een moeilijk te vinden *only-move*.
- **`volatility_cp` & `depth_jump_cp`:** Signaleert oscillerende evaluaties en plotselinge dieptesprongen (`Computer-Move` tag wanneer een lijn alleen op hoge diepte werkt en extreem fragiel is).
- **`practical_cp`:** Combineert `objective_cp` met `fragility_penalty`, `tension_penalty`, `opp_pressure_bonus`, `conversion_bonus` (schone afwikkeling bij `>= +200 cp`) en `style_cp`.

### 4.2 `ObjWDL` vs. `HumanWDL`
- **`compute_objective_wdl(cp)`:** Standaard GM Win/Draw/Loss-verdeling (in promille, som = `1000`).
- **`compute_human_wdl(cp, sharpness, elo, time_pressure)`:** Past de remiseband (`a`) en spreiding (`b`) dynamisch aan op basis van de scherpte van de stelling, de `UCI_Elo` en de `TimePressure`. Een `+0.40` stelling in een scherpe stelling onder tijdnood heeft bij mensen veel minder remisekans dan voor een engine.

### 4.3 `Style`, `SparringFocus` en `TimePressure`
- **`Style` (`Balanced`, `Attack`, `Defense`, `Practical`):** Stuurt de voorkeur tussen complicaties, koningsaanval, dame-ruil/veiligheid en rustige controle — zonder ooit tactische blunders toe te staan.
- **`SparringFocus` (`Normal`, `TestDefense`, `TestEndgame`, `TestTactics`):** Maakt gerichte trainingsscenario's mogelijk (bijv. schaken testen in taaie verdedigingen of eindspelen).
- **`TimePressure` (`0..100`):** Bij `0` berekent Shamata automatisch `auto_tp` uit de resterende klok (`wtime`/`btime`, plus `+15%` als de tegenstander >3x meer tijd heeft). **Belangrijke bescherming:** op volle GM-sterkte (`!UCI_LimitStrength`) wordt automatische `auto_tp` afgekapt op `<= 35%`, zodat tijdnood op de klok nooit onbedoeld kunstmatige dieptelimieten (`5–7` ply) of softmax-blunders triggert.

---

## 5. App- & Studio-Integratie (`SHAMATA_JSON` & UCI-Contract)

Elke GUI, broadcast-overlay of schaak-app rondom Shamata communiceert via standaard UCI en kan optioneel `BroadcastJson = true` aanzetten.

### 5.1 `SHAMATA_JSON`-Schema
Bij `BroadcastJson = true` stuurt Shamata regels in het formaat `info string SHAMATA_JSON {...}` met de volgende velden (100% backwards-compatible en additief):

- **Top-level:**
  - `live` (`bool`), `depth` (`u8`), `nodes` (`u64`)
  - `sharpness` (`0..100`), `sharpness_label` (`"Calm"`, `"Balanced"`, `"Sharp"`, `"Critical / Knife-Edge"`)
  - `obj_wdl` (`[w, d, l]`), `human_wdl` (`[w, d, l]`)
  - `engine_move` (UCI), `human_move` (UCI)
  - `human_mode` (`bool`), `style` (`string`), `time_pressure` (`u8`), `limit_strength` (`bool`), `elo` (`u16`), `sparring_focus` (`string`)
  - `headline` (`string` — directe menselijke samenvatting voor de UI)
- **Per kandidaat in `candidates[]` (tot 6 kandidaten):**
  - `move`, `depth`, `obj_cp`, `practical_cp`, `risk`, `fragility`, `volatility_cp`, `depth_jump`, `own_gap`, `opp_gap`, `root_nodes`, `trades_queen`, `computer_move`, `pv` (`string[]`, tot 8 zetten voor UI-pijlen/varianten), `reason` (`string`).

> [!TIP]
> **App-ontwerp:** Een app kan `HumanMode = false` + `BroadcastJson = true` combineren. Shamata speelt dan zelf zijn puur objectieve topzet (`engine_move`), maar berekent wél `human_move`, `SHAMATA_JSON` en Studio-telemetrie op de achtergrond.

### 5.2 Volledige UCI-Opties (`src/uci.rs`)

| Optie | Type / Bereik | Functie |
| :--- | :--- | :--- |
| `Hash` | `1..2048` MB | Grootte van de lock-free Transposition Table. |
| `Threads` | `1..64` | Aantal Lazy SMP zoekthreads. |
| `MultiPV` | `1..10` | Aantal hoofdlijnen (wordt in `HumanMode` automatisch verhoogd naar minimaal `2–6` afhankelijk van modus/klok/Elo). |
| `Ponder` | `bool` (default `true`) | Staat nadenken in de tijd van de tegenstander (`go ponder` / `ponderhit`) toe. |
| `OwnBook` / `BookFile` | `bool` / path | Polyglot openingsboek (standaard `books/gm2001.bin`). |
| `SyzygyPath` | path | Pad naar 3/4/5-stukken Syzygy tablebases (standaard `syzygy`). |
| `TelemetryLog` | path | Pad voor JSONL-telemetrie van UCI-partijen (standaard `data/engine_logs/uci_telemetry.jsonl`). |
| `UCI_ShowWDL` | `bool` | Standaard UCI WDL-uitvoer (ook bij Syzygy-hits). |
| `UCI_LimitStrength` / `UCI_Elo` | `bool` / `800..3000` | Schakelt Elo-gekalibreerd sparringsniveau in. |
| `HumanMode` | `bool` | Schakelt `HumanGM`-beslislaag in (`true`) of pure `Objective` (`false`). |
| `BroadcastJson` | `bool` | Activeert `SHAMATA_JSON` Studio-pakketten en live-updates. |
| `Style` | `Balanced` / `Attack` / `Defense` / `Practical` | Stijlvoorkeur binnen veilige centipawn-marges. |
| `SparringFocus` | `Normal` / `TestDefense` / `TestEndgame` / `TestTactics` | Richt de praktische zetkeuze op specifieke trainingsdoelen. |
| `TimePressure` | `0..100` | `0` = automatisch via klok (`auto_tp`), `1..100` = handmatige tijddruk-simulatie. |

---

## 6. Kennis, Verificatie & Zelflerende Loop

Shamata's ontwikkeling is datagedreven en beschermd tegen regressies:

1. **Geautomatiseerde Feedback-Loop (`shamata_trainer.exe` + `tools/auto_tune.ps1` + `.agents/skills/lichess-rc-loop/`):**
   - Haalt live Lichess-partijen (`ShamataBot.pgn`), `engine_output.log` en `telemetry.jsonl` op en analyseert deze met `shamata_trainer.exe analyze` (`--sf-top`, `--include-uci`, `--export-epd`).
   - Vergelijkt kritieke swings met onafhankelijke *second opinions* (Stockfish 19) en legt hypothesen plus resultaten vast in het levende onderzoekslogboek (`Docs/EXPERIMENTS.md`).
   - Draait `texel_tuner.exe` (met Stockfish 19 WDL-distillatie en `K`-schaalijking tegen evaluatie-optimisme) en schrijft `src/eval_weights.rs` **alleen** weg bij aantoonbare verbetering van `Val MSE`.
2. **Strenge Kwaliteitsgates (`shamata_arena.exe` & `tools/release_audit.ps1`):**
   - **Unit tests (`cargo test --release --features lichess`):** Bewaken bitboards, `perft`, TT, SEE, MultiPV-contracten, `SHAMATA_JSON`-compatibiliteit, Elo-monotoniciteit, mat-bescherming en Lichess/trainer-integratie.
   - **Pre-release gate (`tools/release_audit.ps1` / `.agents/skills/pre-release-audit/`):** Verifieert voor elke release `.gitignore`/secrets-hygiëne, `cargo fmt --check`, `cargo clippy --all-targets --features lichess -- -D warnings`, volledige tests en release-binaries.
   - **Suites:** `stability` (volatiliteit & flip-flops), `sts` (Strategic Test Suite), `tactics` en `tools/lichess_cases.epd` (concrete regressies uit echte partijen).
   - **Matches & SPRT:** Primaire verificatie via `shamata_arena.exe sprt` (parallelle `concurrency`, 1-voor-1 geïsoleerde hypothese-tests) en matches tegen de meest recente release (`release/shamata-0.19.0.exe`) en Stockfish `UCI_LimitStrength`.

---

## 7. Concept-Bewaking: De 8 Gouden Principes

Gebruik deze checklist bij elke wijziging aan de engine, Lichess-bot of omliggende app/GUI:

1. **Blijf 100% Klassiek & Origineel:** Voeg nooit NNUE-netwerken of gekopieerde engine-logica toe. Alle evaluatiewinst komt uit transparante HCE-termen, Texel-tuning en slimme zoekalgoritmen.
2. **Houd `shamata.exe` Zuiver & Netwerkvrij:** Netwerkcode, HTTP-clients en JSON/TOML-afhankelijkheden horen exclusief achter de optionele `--features lichess` (of in de losse app-laag), nooit in de kern-engine.
3. **Scheid `Objective` en `HumanGM` Strikt:** In `Objective` (`HumanMode = false`) moet Shamata 100% neutraal en maximaal diep spelen (`MultiPV = 1`, `LazyEval` actief). In `HumanMode` tegen mensen blijft volledige tactische veiligheid (`GM_MAX_DROP_CP = 12 cp` bij volle kracht) altijd gewaarborgd.
4. **Geen Kunstmatige Blunders op Volle Kracht:** Spelers op `HumanGM` (zonder `UCI_LimitStrength`) mogen nooit door tijdsdruk-heuristieken (`auto_tp <= 35%`) of `practical_cp`-straffen tactische blunders maken.
5. **Respecteer het `SHAMATA_JSON`-Contract:** Nieuwe telemetrie voor de app of Studio is altijd **additief**; bestaande velden worden nooit hernoemd of verwijderd.
6. **Lichess Bot Past Zich aan per Tegenstandertype:** `shamata_lichess.exe` speelt automatisch `HumanGM` tegen mensen (voor natuurlijk, leerzaam spel) en `Objective` tegen `BOT`-accounts (voor eerlijke engine-kracht).
7. **Trainingsdata Schoon Houden:** Partijen uit begrensde `UCI_LimitStrength`/`HumanMode`-kalibraties (`tools/human_calibration_matches.pgn`) worden strikt gescheiden gehouden van `tools/all_matches.pgn` zodat de Texel-tuner nooit leert van opzettelijke low-Elo fouten.
8. **Elke Wijziging Wordt Gemeten:** Geen eval- of search-aanpassing gaat een release in zonder groene `cargo test --release --features lichess`, `tools/release_audit.ps1`, 1-voor-1 geïsoleerde `shamata_arena.exe sprt`-verificatie (vastgelegd in `Docs/EXPERIMENTS.md`) en voorafgaande CPU-veiligheidscheck (geen SPRT/benchmarks zolang `shamata_lichess.exe` live speelt).
