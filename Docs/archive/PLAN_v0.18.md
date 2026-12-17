# Shamata v0.18.0 — Definitief Ontwikkelplan, Roadmap & Takenlijst

> **Status:** Ontwerpkeuzes definitief vastgesteld via `/grill-me` — klaar voor gefaseerde uitvoering vanaf **Fase 0**.  
> **Baseline:** `v0.17.0` (`release/shamata-0.17.0.exe`)  
> **Visiebron:** `Docs/Shamata 0.18 — Richting & Verkenning voor Gemini Carbon.md`

---

## 1. Vastgestelde Ontwerpbeslissingen & Succescriteria (`0.18`)

| # | Domein | Vastgestelde keuze |
| :- | :--- | :--- |
| **1** | **Engine-filosofie & Kernidentiteit** | **100% Klassieke HCE (geen NNUE)** + **Hybride Studio-model (D3)**: Standaard UCI/`MultiPV` geeft 100% zuivere, eerlijk gekalibreerde `cp`-scores (gevoed door de rijkere GM-evaluatie), terwijl `HumanMode = true` uitsluitend binnen een smalle topband (`<= 25 cp`, nooit bij tactische winst) actief het praktisch robuustere, druk-houdende plan kiest. |
| **2** | **Evaluatie-architectuur** | **Volledige GM-Evaluatie (A1 + B1)**: Eén geünificeerd eval-pad (`evaluate_core == evaluate_with_params == extract_linear_trace`), veilige Lazy-Eval eindspelgrenzen, en per-stuk `attacked_by` / `attacked_by2` bitboards voor gladde S-curve King Safety (*safe checks*, zwakke koningsvelden, ook zonder dame), stukdreigingen / hangende stukken (*LPDO*) en *Winnability*/initiatief-demping richting `0.00`. |
| **3** | **Centipawn-schaal & Tuning** | **Hybride GM-kalibratie (`100 cp ≈ 1 MG-pion`)**: Materiaal, links-rechts gespiegelde PSQT's, pionstructuur, mobiliteit en LPDO-dreigingen Texel-tunen op qsearch-stille 2600+ TWIC-posities; niet-lineaire King-Safety S-curve en eindspel-schaling gericht ijken op de `stability`- en `gm_studio`-suites. |
| **4** | **Search & Situationele Diepte** | **Spanningsbewuste integer-modulatie (C1)**: `MultiPV 2.0` (per-lijn Aspiration Windows + vorige-PV root ordering + `root_history`), `depth <= 4` Direct Check Guard tegen LMP/Futility/History pruning, LMR-bescherming voor PV-recaptures / 6e–7e rij eindspelvrijpionnen / koningsgevaar, gedempte oscillatie in kalme knopen, en kritiek-moment timemanagement (root knoopfractie + `PV1–PV2` kloof). |
| **5** | **Studio-UI & `HumanMode` Breedte** | **`SHAMATA_JSON` 100% backwards-compatibel** (nieuwe robuustheidsvelden uitsluitend additief), `BroadcastJson = true` werkt óók wanneer `HumanMode = false`, en `HumanMode` op volle GM-sterkte versnelt van verplichte `MultiPV = 5` naar **`MultiPV = 3`** (`MultiPV = 5` blijft actief bij `UCI_LimitStrength = true` of `TimePressure >= 40`). |
| **6** | **Benchmark-harness & Suites** | Initiële suites (`tools/gm_studio.epd`, `tools/stability.epd`, uitgebreide `tools/tactics.epd`) opbouwen uit klassieke GM/Svidler-thema's + 2700+ TWIC-partijen (eenvoudig aan te vullen met eigen FEN's), inclusief directe **side-by-side compare** tegen `release/shamata-0.17.0.exe` (en optioneel Stockfish) in `shamata_arena`. |
| **7** | **Acceptatiedrempel & Harde 2700+ GM-eis** | Elke fase scoort beter op `stability`/`gm-match`/`tactics` zonder Elo-verlies tegen `0.17.0` (`SPRT [-5, +10]` groen), én **harde 2700+ Super-GM bewijsvoering** via een statistisch solide **100-partijen ijkingsmatch tegen de CCRL-geijkte Stockfish op `UCI_Elo = 2800`** (`>= 2700+ FIDE GM`) — voor **zowel** `Objective` (`HumanMode = false`) **als** `HumanMode = true`. |

---

## 2. Samenvatting Diagnose `0.17` (Te verhelpen knelpunten)

1. **Drievoudige eval-divergentie & oude schaal:** `evaluate_core` (`src/eval.rs:475`) gebruikt niet-lineaire mobiliteitstabellen, terwijl `evaluate_with_params` (gebruikt in `src/human.rs:435`) en `extract_linear_trace` (`src/bin/texel_tuner.rs`) lineaire mobiliteit gebruiken. Daarnaast heeft `src/eval_weights.rs` nog een onbegrensde schaal (`MG_VALUE[Pawn] = 76`, `Queen = 1050`, `PASSED_PAWN_MG[3] = -18`, `ROOK_7TH_MG = -9`).
2. **King-Safety klif & blindheid voor losse stukken:** De harde stap `king_attackers >= 2 && has_queen` (`src/eval.rs:859`) veroorzaakt +144 tot +220 cp sprongen in 1 ply zonder veilige schaaks of verzwakte koningsstelling, valt weg zonder dame, en mist stuk-op-stuk dreigingen (*LPDO*).
3. **Lazy-Eval lekt door eindspel-schaling heen:** `try_lazy_eval` (`src/eval.rs:406`) geeft bij `phase >= 2` in `qsearch` (`margin = 300`) ongeschaalde materiaal+PSQT-scores terug in o.a. ongelijke lopers (`55%`) en pionloze eindspelen zoals `K+T+L vs K+T` (`25%`).
4. **`human.rs` straft diepe GM-zetten af & mist `BroadcastJson` bij `HumanMode = false`:** `depth_jump_cp = (d20 - d2).max(0)` (`src/human.rs:251`) bestempelt diepe strategische en tactische GM-zetten als "computerzet", `probe_move_risk` gebruikt een koude `d3`-zoektocht na `tt.clear()`, en `BroadcastJson = true` zendt niets uit zolang `HumanMode = false` staat.
5. **Search & `MultiPV` verlies:** Alleen `pv_idx == 0` gebruikt Aspiration Windows (`src/search.rs:764`), `pv_idx >= 1` mist root-ordening van de vorige iteratie, en op `depth <= 4` snoeien LMP/Futility stille lange-afstandsschaaks buiten de koningsring weg (`src/search.rs:1298`).

---

## 3. Uitgewerkte Roadmap & Takenlijst per Fase

### Fase 0 — `0.18` Benchmark-harness, Suites & `0.17.0` Nulmeting
*Aanbevolen model: **Flash** of **Carbon/Hydrogen (Medium)***

- [x] **0.1 `stability`-subcommando met side-by-side compare in `shamata_arena.rs`:**
  * Diepte-sweep (`d6..d18`, `MultiPV 3`) op een EPD-suite met rapportage van *Mean Eval Volatility* (`|score(d) - score(d-1)|`), aantal grote sprongen (`> 45 cp`), *Best-Move Flip-Flops* (`d10..d18`) en *Equal/Draw Bias*.
  * Ondersteun optioneel een tweede (en derde) engine-pad voor directe side-by-side delta-tabel tegen `release/shamata-0.17.0.exe` en Stockfish.
- [x] **0.2 `gm-match`-subcommando + `HumanMode`-vlag in `shamata_arena.rs`:**
  * Meet **Top-1** en **Top-3 (`MultiPV 3`)** move-matching + cp-afwijking op `tools/gm_studio.epd` én automatisch gefilterde `2700+` GM-partijen uit `data/twic1669..1674.pgn` (zet 12–45), uitgesplitst per stellingstype, zowel in `Objective` als `HumanMode = true`.
  * Voeg aan `shamata_arena match` / `sprt` een UCI-optie-parameter toe zodat we ook `HumanMode = true` rechtstreeks in 100-partijen matches tegen Stockfish `UCI_Elo 2800` kunnen testen.
- [x] **0.3 Benchmark-suites samenstellen in `tools/`:**
  * `tools/stability.epd` (~60 stellingen: gelijke openingen, gesloten structuren, dynamische offers, theoretische eindspelen zoals OCB, toreneindspelen op 1 vleugel, Lucena/Philidor en pionloos `K+T+L vs K+T`).
  * `tools/gm_studio.epd` (~50 kritieke GM/Svidler-beslismomenten: profylaxe, druk houden vs vereenvoudigen, praktische offers, blokkade — eenvoudig uitbreidbaar met eigen FEN's).
  * `tools/tactics.epd` uitbreiden van 12 naar ~120 stellingen (offers, stille lange-afstandsschaaks, verdedigende *only-moves*, eindspel-precisie).
- [x] **0.4 Lokale `0.17.0`-nulmeting (door gebruiker, 0 credits):**
  * Draai `stability`, `gm-match`, `tactics`, `sts` én een ijkingsmatch tegen Stockfish `UCI_Elo 2800` op `release/shamata-0.17.0.exe` en noteer de baseline-scores hieronder.

#### Nulmeting `v0.17.0` (`release/shamata-0.17.0.exe`)
* `stability` (`d6..d18`, 60 pos): `MeanVol = 13.59 cp` | `Jumps(>45) = 21` | `FlipFlops(d10+) = 152` | `DrawBias|cp| = 188.6 cp` | `AllMean|cp| = 167.2 cp` (1409.8s)
* `gm-match` (250 ms/pos, 50 pos):
  * `Objective`: **Top-1 `60.0%` (`30/50`)** | **Top-3 `86.0%` (`43/50`)** | `CP-Dev = 4.0 cp` *(Blockade 6/10, Endgame 5/10, Sac 5/10, Pressure 6/10, Prophylaxis 8/10)*
  * `HumanMode = true`: **Top-1 `50.0%` (`25/50`)** | **Top-3 `76.0%` (`38/50`)** | `CP-Dev = 3.6 cp` *(Blockade 5/10, Endgame 6/10, Sac 7/10, Pressure 3/10, Prophylaxis 4/10)*
* `tactics` (250 ms/pos, 120 pos): **`63/120` (`52.5%`)** in 14.60s
* `sts` (100 ms/pos, 751 pos): **`4944/7510` (`65.8%`)** in 71.4s
* `Stockfish UCI_Elo 2800` ijking (`100 partijen @ 10s+0.1s`, `T=4`, `Book=true`, `Human=false`): **`+46 =17 -37` (`54.5%`)** | **Elo `+31.4 ± 62.9`** | `LOS 83.8%`

---

### Fase 1 — Klassieke GM-Evaluatie, Stukharmonie & `100 cp` Kalibratie
*Aanbevolen model: **Gemini Carbon (Medium)***

- [x] **1.1 Eén geünificeerd evaluatiepad & veilige Lazy Eval:**
  * Synchroniseer `evaluate_core`, `evaluate_with_params` en `extract_linear_trace` in `src/eval.rs` zodat Search, Human-laag en Texel-tuner exact dezelfde functie evalueren.
  * Schakel `try_lazy_eval` uit wanneer `board.phase <= 8`, een zijde `0` pionnen heeft, of er vrijpionnen op de 5e–7e rij staan.
- [x] **1.2 King Safety S-curve met Safe Checks & Shelter-verdediging (A1):**
  * Verzamel per kleur `attacked_by[color][piece]`, `attacked_by_all[color]` en `attacked_by2[color]` tijdens de bestaande mobiliteitslussen.
  * Vervang de harde `attackers >= 2 && has_queen` stap door een vloeiende S-curve (`danger * danger / (4096 + danger)`) op basis van aanvalsgewichten, **safe checks** (veilige dame/toren/loper/paard-schaakvelden), **weak king-zone squares** (aangevallen maar niet gedekt door pion/licht stuk) en pionnenschild-aftrek, inclusief gedempte aanval zonder dame.
- [x] **1.3 Stukdreigingen, Hangende Stukken ("LPDO") & Winnability-demping (B1):**
  * Voeg lichte-stuk-op-toren/dame dreigingen, toren-op-dame dreigingen en straffen voor aangevallen ongedekte/zwak gedekte stukken (*hanging pieces*) toe.
  * Voeg een *Initiative / Winnability*-schaalfactor toe (pion-asymmetrie, pionnen op beide vleugels, koningsinfiltratie vs geblokkeerde symmetrie) zodat steriele gelijke stellingen rustig bij `0.00` blijven.
- [x] **1.4 Hybride `100 cp` Texel-tuning & S-curve ijking:**
  * Update `src/bin/texel_tuner.rs`: filter op **qsearch-stille** posities (`|qsearch - static_eval| <= 35 cp`, niet in schaak) uit `2600+` TWIC-partijen, anker `MG_VALUE[Pawn] ≈ 100 cp`, dwing links-rechts symmetrie-regularisatie af op niet-koning PSQT's en monotone vrijpion-bonussen.
  * Gebruiker draait `texel_tuner` lokaal; ijk daarna King-Safety S-curve & eindspel-schaling op `stability.epd` en `gm_studio.epd`.
- [x] **1.5 Unit tests & Fase 1 Benchmark-gate:**
  * Unit tests voor `evaluate_core == evaluate_with_params`, eindspel-schaling onder Lazy Eval, en gladde King-Safety zonder >50cp klif.
  * Gebruiker draait `stability`, `gm-match`, `tactics`, `sts` en `SPRT [-5, +10]` tegen `0.17.0`.

#### Fase 1 Benchmark-gate (`v0.18` Fase 1 vs `v0.17.0`)
* `SPRT [-5, +10]` (`2s+0.05s`, 4 threads): **`+120 =58 -68` (`60.6%`)** | **Elo `+74.6 ± 38.7`** | `LOS 100.0%` | `LLR +3.01` (**H1 ACCEPTED** na 246 partijen)
* `stability` (`d6..d18`, 60 pos): `MeanVol = 12.29 cp` (`-1.30 cp`) | `Jumps(>45) = 25` (`+4`) | `FlipFlops(d10+) = 111` (`-41`) | `DrawBias|cp| = 174.6 cp` (`-14.0 cp`) | `AllMean|cp| = 152.7 cp` (`-14.5 cp`)
* `gm-match` (250 ms/pos, 50 pos):
  * `Objective`: Top-1 `56.0%` (`28/50`) | Top-3 `78.0%` (`39/50`) | `CP-Dev = 2.3 cp`
  * `HumanMode = true`: Top-1 `52.0%` (`26/50`) | Top-3 `84.0%` (`42/50`) | `CP-Dev = 2.0 cp` *(vs `0.17.0`: Top-1 `50.0%` / Top-3 `78.0%`)*
* `tactics` (250 ms/pos, 120 pos): **`65/120` (`54.2%`)** in 14.47s *(vs `0.17.0`: `63/120`, `52.5%`)*
* `sts` (100 ms/pos, 751 pos): **`4945/7510` (`65.8%`)** in 71.4s *(vs `0.17.0`: `4944/7510`, `65.8%`)*

---

### Fase 2 — `MultiPV` 2.0, Tactische Vangrails & Situationele Diepte (C1)
*Aanbevolen model: **Carbon/Hydrogen (Medium)***

- [x] **2.1 `MultiPV` 2.0 in `src/search.rs`:**
  * Per-lijn Aspiration Windows (`±25 cp` rond `prev_line_scores[pv_idx]`) voor alle `pv_idx = 0..multi_pv`.
  * Orden op de root bij `pv_idx >= 1` de root-zet van die lijn uit `depth - 1` als eerste zet in `MovePicker`.
  * Houd per root-zet zowel `root_nodes` als `depth_scores` (`d1..completed_depth`) bij in `SearchResult`.
- [x] **2.2 Direct Check Guard bij Pre-Move Pruning (`depth <= 4`):**
  * Bereken op `depth <= 4` (niet in schaak) directe `check_masks` in `pvs` en sluit stille schaakzetten uit van LMP, Futility en History Pruning.
- [x] **2.3 Spanningsbewuste Dieptemodulatie & Kritiek-Moment Timemanagement (C1):**
  * Bescherm PV-recaptures, ongebonden 6e/7e-rij vrijpionzetten in het eindspel (`phase <= 8`) en knopen met hoog koningsgevaar tegen LMR; demp ply-oscillaties in kalme knopen.
  * Verfijn timemanagement met **root knoopfractie** (`best_move_nodes / total_nodes`) + **`PV1 - PV2` scorekloof** (`0.45x` tijd bij evidente terugslag, `1.5x–2.0x` op kritieke kruispunten waar kandidaten binnen `25 cp` liggen of de hoofdvariant wisselt).
- [x] **2.4 Unit tests & Fase 2 Benchmark-gate:**
  * Unit tests voor MultiPV-consistentie, lange-afstand stille-schaak tactiek op lage diepte en `SearchResult` telemetrie.
  * Gebruiker verifieert dieptewinst, `tactics`, `stability` en `SPRT [-5, +10]` tegen Fase 1 / `0.17.0`.

#### Fase 2 Benchmark-gate (`v0.18` Fase 2 vs `v0.17.0`)
* `SPRT [-5, +10]` (`2s+0.05s`, 4 threads): **`+116 =52 -65` (`60.9%`)** | **Elo `+77.3 ± 40.2`** | `LOS 100.0%` | `LLR +2.92` (**H1 ACCEPTED** na 233 partijen)
* `gm-match` (250 ms/pos, 50 pos):
  * `Objective`: Top-1 `52.0%` (`26/50`) | Top-3 `78.0%` (`39/50`) | `CP-Dev = 14.5 cp` *(vs `0.17.0`: Top-1 `56.0%` / Top-3 `86.0%`)*
  * `HumanMode = true`: Top-1 `56.0%` (`28/50`) | Top-3 `82.0%` (`41/50`) | `CP-Dev = 10.0 cp` *(vs `0.17.0`: Top-1 `50.0%` / Top-3 `78.0%`)*
* `tactics` (250 ms/pos, 120 pos): **`64/120` (`53.3%`)** in 14.46s *(vs `0.17.0`: `63/120`, `52.5%`)*
* `sts` (100 ms/pos, 751 pos): **`4942/7510` (`65.8%`)** in 71.0s *(vs `0.17.0`: `4944/7510`, `65.8%`)*

---

### Fase 3 — Svidler GM-Beslislaag & Backwards-Compatibele Studio-Telemetrie (D3)
*Aanbevolen model: **Gemini Carbon (Medium)***

- [x] **3.1 Herontwerp `decide_human_move` & TT-warme Pad-Robuustheid in `src/human.rs`:**
  * Verwijder de foutieve `(d20 - d2)` straf op diepe strategische/tactische zetten.
  * Meet *pad-fragiliteit (tightrope risk)* voortaan via: (a) ply-oscillatie in `SearchResult.depth_scores[d8..d_max]`, én (b) een **TT-warme `depth 6–7` MultiPV-2 probe** op de gedeelde hoofd-TT (zónder `tt.clear()`!) om `opp_only_move_gap` (druk op tegenstander) en `own_only_move_gap` (eigen smalle koorddans) op realistische diepte te meten.
- [x] **3.2 Hybride GM-keuzeregel (`<= 12 cp`), `MultiPV 2/3` versnelling & MultiPV Klok/SMP-fix:**
  * Op volle GM-sterkte (`!limit_strength && time_pressure < 40`): `MultiPV = 3` (en adaptief **`MultiPV = 2`** bij snelle klokken `soft_time_ms < 600` zonder `BroadcastJson`), `auto_tp <= 35%`, `OwnBook` + `Syzygy DTZ` actief, SMP-helpers op `MultiPV = 1` zonder root-TT vervuiling, behoud van voltooide `PV1` bij MultiPV-abort, en `0 ms` fast-path buiten de **`<= 12 cp`** Super-GM tie-break band.
  * Op volle GM-sterkte kiest `HumanMode = true` alleen een alternatief boven de objectieve #1 op gelijke diepte binnen `<= 12 cp` (nooit bij geforceerde winst/mat!) én bij een duidelijk robuustheids-, druk- of conversievoordeel.
- [x] **3.3 Backwards-compatibele `SHAMATA_JSON` & `BroadcastJson` bij `HumanMode = false`:**
  * Zorg in `src/uci.rs` en `src/human.rs` dat `BroadcastJson = true` óók wanneer `HumanMode = false` de volledige Studio-analyse en `SHAMATA_JSON` uitstuurt, terwijl `bestmove` strikt `result.best_move` blijft.
  * Behoud **alle** bestaande `SHAMATA_JSON` keys ongewijzigd en voeg nieuwe velden (zoals `volatility_cp`, `own_gap`, `fragility`) uitsluitend additief toe.
- [x] **3.4 Unit tests & `gm-match` Validatie:**
  * Unit tests voor backwards-compatibele `SHAMATA_JSON` parsing, `BroadcastJson=true` + `HumanMode=false`, en het niet weggeven van tactische winst in `HumanMode=true` (40/40 unit tests groen).
  * `gm-match` (250 ms/pos) resultaten:
    * `tools/gm_studio.epd` (50 pos): `0.18-dev` Objective **`52.0%` Top-1 / `78.0%` Top-3 / `14.5 cp` CP-Dev** (`11.5s`), `HumanMode=true` **`52.0%` Top-1 / `80.0%` Top-3 / `13.3 cp` CP-Dev** (`12.9s`) *(vs `0.17.0`: Objective `56.0%` / `86.0%` / `4.0 cp`, `HumanMode=true` `52.0%` / `76.0%` / `3.3 cp`)*.
    * `twic` (100 pos): `0.18-dev` Objective **`47.0%` Top-1 / `71.0%` Top-3 / `9.0 cp` CP-Dev** (`24.4s`), `HumanMode=true` **`47.0%` Top-1 / `70.0%` Top-3 / `8.4 cp` CP-Dev** (`25.8s`).

### Fase 3.5 — Native Rust Lichess Bot (`shamata_lichess.exe`) *(vastgesteld via `/grill-me`)*
*Aanbevolen model: **Gemini Carbon (Medium)***

- [x] **3.5.1 Cargo-feature & Aparte Binary (`src/bin/shamata_lichess.rs`):**
  * Losse binary `shamata_lichess` achter optionele Cargo-feature `lichess` (lichte synchrone HTTP/TLS client zoals `ureq` + JSON/TOML), zodat `shamata.exe` 100% puur UCI blijft zonder netwerkdependencies en de SF-2800 ijking 100% onaangetast blijft.
- [x] **3.5.2 Configuratie via `lichess.toml` + `LICHESS_TOKEN`:**
  * Leest API-token veilig uit omgevingsvariabele `LICHESS_TOKEN` (met optionele override in lokale niet-gecommitte config) + gecommentarieerde `lichess.toml` (en `.gitignore`-bescherming voor persoonlijke tokens).
  * Defaults in `lichess.toml`: `human_mode = true`, `style = "Practical"`, `time_pressure = 0` (gebruikt `auto_tp` van de Lichess-klok), `threads = 4`, `hash_mb = 256`, `move_overhead_ms = 150`, `ponder = true`, `greeting = true`.
- [x] **3.5.3 Hybride Openingsboek & Syzygy (Lokaal + Lichess Cloud 7-piece):**
  * Gebruikt lokaal Polyglot-boek (`books/gm2001.bin`), lokale `syzygy/` (3–5 stukken in search & root), én optionele fallback aan de root naar de **Lichess Cloud Tablebase API** (`tablebase.lichess.ovh/standard`) voor 6–7 stukken eindspelen.
- [x] **3.5.4 Matchmaking, Pondering, GM-Etiquette & Telemetrie:**
  * **1 partij tegelijk** (maximale CPU/TT-focus) met auto-reconnect op `/api/stream/event`.
  * **Challenge-filters (default):** alleen `standard` schaak, vanaf `1+0` Bullet (`initial >= 60s` of `estimated >= 60s`, geen Ultra/Hyperbullet), zowel `rated` als `casual`, zowel `humans` als `bots`.
  * **Achtergrond-pondering (`ponder = true`):** denkt tijdens de beurt van de tegenstander alvast na op `pv[1]` met gedeelde warme TT (directe ponderhit-overname of nette stop bij afwijkende zet).
  * **GM-etiquette:** accepteert remise-aanbod vanaf zet 20 alleen bij `eval <= 0 cp`, geeft standaard nooit zelf op (`allow_resign = false`, configureerbaar), breekt ongestarte partijen na `45s` automatisch af (`abort`), stuurt optioneel een korte chat-begroeting, en logt per zet rijke telemetrie (bron: Book/Local-TB/Cloud-TB/Search, diepte, `cp`/WDL, `HumanMode`-keuze en klok).

---

### Fase 4 — Harde `2700+` Super-GM Bewijsvoering, Documentatie & Release `0.18.0`
*Aanbevolen model: **Flash***

- [x] **4.1 Eindvalidatie & 2× 100-partijen Stockfish `2800` IJking (door gebruiker, 0 credits):**
  ```powershell
  # 1. Side-by-side kwaliteitsrapport tegen 0.17.0 (Stabiliteit, GM-match, Tactiek, STS):
  .\target\release\shamata_arena.exe stability .\target\release\shamata.exe 18 tools\stability.epd .\release\shamata-0.17.0.exe
  .\target\release\shamata_arena.exe gm-match .\target\release\shamata.exe 250 tools\gm_studio.epd .\release\shamata-0.17.0.exe
  .\target\release\shamata_arena.exe tactics .\target\release\shamata.exe 250 tools\tactics.epd
  .\target\release\shamata_arena.exe sts .\target\release\shamata.exe 100 50 tools\sts.epd

  # 2. Harde 2700+ GM-bewijsvoering (100 partijen Objective vs CCRL-geijkte Stockfish UCI_Elo 2800):
  .\target\release\shamata_arena.exe match .\target\release\shamata.exe .\baselines\stockfish\stockfish\stockfish-windows-x86-64-universal.exe 100 10000 100 2800 4 true tools\openings.epd 2

  # 3. Harde 2700+ GM-bewijsvoering in HumanMode=true (100 partijen HumanGM vs Stockfish UCI_Elo 2800):
  .\target\release\shamata_arena.exe match .\target\release\shamata.exe .\baselines\stockfish\stockfish\stockfish-windows-x86-64-universal.exe 100 10000 100 2800 4 true tools\openings.epd 2 human
  ```
  * **Stap 1 resultaten (`0.18-dev` vs `0.17.0`):**
    * `stability` (d6..d18, 60 pos): MeanVol **`13.14 cp`** *(-0.45 cp)*, Flip-Flops **`106`** *(-46)*, DrawBias **`179.5 cp`** *(-9.1 cp)*, Jumps **`24`** *(+3)*, en **`991.4s`** vs `1457.7s` (~32% sneller).
    * `tactics` (250 ms/pos, 120 pos): **`64/120` (`53.3%`)** in `15.25s` *(vs `0.17.0`: `63/120`, `52.5%`)*.
    * `sts` (100 ms/pos, 751 pos): **`5009/7510` (`66.7%`)** in `70.5s` *(vs `0.17.0`: `4944/7510`, `65.8%`)*.
  * **Stap 2 resultaat — 100 partijen `Objective` vs Stockfish `UCI_Elo 2800` (`10s+0.1s`, `T=4`, `Book=true`, `Human=false`):**
    * **`+55 =18 -27` (`64.0%`)** | **Elo `+100.0 ± 64.5`** | **`LOS 99.9%`** *(vs `0.17.0`: `+46 =17 -37`, `54.5%`, `+31.4 ± 62.9`, `LOS 83.8%` — dus **+68.6 Elo** sterker op de Stockfish-2800 schaal!)*.
  * **Stap 3 resultaat — 100 partijen `HumanMode = true` (`HumanGM`) vs Stockfish `UCI_Elo 2800` (`10s+0.1s`, `T=4`, `Book=true`, `Human=true`):**
    * **`+57 =15 -28` (`64.5%`)** | **Elo `+103.7 ± 66.1`** | **`LOS 99.9%`** *(na de MultiPV klok/SMP/fast-path fix van `-148 Elo` naar **+103.7 Elo** boven Stockfish `2800` — zelfs +0.5% / +3.7 Elo boven `Objective`!)*.
- [ ] **4.2 Release `0.18.0` afronden:**
  * Versie bijwerken naar `0.18.0` in `Cargo.toml` en `src/uci.rs`.
  * `README.md` uitvoerig herschrijven (concept/profylaxe/`HumanMode`, uitgebreide `TimePressure`-sectie + drempeltabel, architectuur, nieuwe 100-partijen Stockfish-2800 ijkingstabel voor Objective & `HumanMode=true`, native **Lichess Bot (`shamata_lichess.exe`)** handleiding, en sectie **Benchmarks, Tools & Reproducibility** met `shamata_arena` + EPD-suites; grote trainingsdata/PGN's als losse Release-asset i.p.v. in Git) + GitHub "About"-beschrijving & topics opstellen.
  * `MANUAL.md` en `Docs/ROADMAP.md` bijwerken (incl. `TimePressure` en `shamata_lichess`), plus kant-en-klare **Lichess Bot Bio** en opgemaakte **r/ComputerChess post** opleveren.
  * `release/shamata.exe`, `release/shamata-0.18.0.exe`, `release/shamata_lichess.exe`, `release/lichess.toml` en `release/Shamata-0.18.0-Windows-x64.zip` bijwerken (inclusief ingebed Windows applicatie-icoon via `assets/shamata.ico` & `build.rs`), en `assets/shamata.ico`, `build.rs`, `src/bin/shamata_arena.rs`, `src/bin/shamata_lichess.rs` en `lichess.toml` mee committen via GitHub Desktop (`git.exe`).
  * `cargo build --release --bin shamata_arena` opnieuw bouwen (met live voortgangsindicator voor `stability`) zodra geen `shamata_arena` meer draait.
  * In de aparte Electron-app (`Inectha/Shamata`): ook daar `Shamata app icon.jpeg` instellen als standaard app-/release-icoon in plaats van het Electron-icoon.
