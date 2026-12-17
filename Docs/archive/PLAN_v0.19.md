# Shamata v0.19.0 â€” Levend Release Candidate Plan (RC-traject)

> **Status:** **v0.19.0 Release Gereed** (`2026-12-16`) â€” alle RC2/RC3-fixes, Stockfish 19 WDL-distillatie (`K_sf = 0.01166`), `HumanMode`-kalibratie (`1400`/`1600`/`2000`/`2400`) en Lichess-regressiecheck (`5/7` op `tools/lichess_cases.epd`) afgerond.  
> **Baseline:** `v0.18.0` (`release/shamata-0.18.0.exe`).  
> **Workflow & Automatisering:** `shamata_lichess.exe` schrijft nu automatisch `data/lichess_games/engine_output.log` Ã©n `data/lichess_games/telemetry.jsonl` weg; Antigravity gebruikt de workspace-skill `.agents/skills/lichess-rc-loop/SKILL.md` om nieuwe partijen + telemetrie direct in te lezen en dit document bij te werken.  
> **Belangrijk bouwcommando:** Gebruik altijd `cargo build --release --features lichess` (zonder `--features lichess` wordt `shamata_lichess.exe` door Cargo overgeslagen!).

---

## 1. Overzicht van alle 15 Lichess-partijen (`2026-12-15`)

### Batch A â€” `v0.18.0` Baseline (`HumanMode = true`, `Style = Practical`, oude `usable / 30` klok)
| # | ID | Tempo | Kleur & Tegenstander | Uitslag | Laagste klok | Kernbevinding uit PGN & `Engine Output.txt` |
| :-: | :--- | :--- | :--- | :---: | :---: | :--- |
| 15 | `Uq9nHyPW` | `3+2` | Z vs `Inectha` (1500, casual) | **WIN** | `144.6s` | Korte openings-testpartij (8 zetten). |
| 14 | `PW5923Zy` | `3+2` | W vs `AggressiveStockfish` (2532) | **WIN** | `5.8s` | 0 swings `>= 100 cp`, wel zware tijdsdruk (32 zetten `<30s`). |
| 13 | `zls3mov2` | `5+3` | Z vs `ilovecatgirl` (2856) | **LOSS** | `4.0s` | **Damevangnet:** `18...Qxa2` en `26...Qb3` -> `28. Ra1 / 29. Ra3` sluit dame in (`QUEEN_MOB` telde velden gedekt door vijandelijke stukken als veilig). |
| 12 | `wjmQg0vl` | `3+0` | W vs `Ding-Bot` (2542) | **WIN** | `36.9s` | Strakke partij (~`7.0M NPS`), 7-stukken Cloud-TB finish op zet 47. |
| 11 | `5eNtlrTl` | `5+3` | W vs `luminexbot` (2947) | **LOSS** | `16.0s` | ~`113s` verbrand op zetten 9â€“14 (`25.9s` op zet 9); op zet 21 valse `0 cp` 2-fold herhaling (`21. Qf5`), op zet 25 `25. Bc3? Rxc3` met opgesloten `Qh3`. |
| 10 | `my8Ql6ER` | `3+2` | W vs `FSChess-Engine` (2307) | **WIN** | `3.3s` | `7. g4` uit boek (`book_best_only=false`); zetten 50â€“57 gaven `0 cp` door 2-fold herhalingsbug tot `58. Kd4` (`+73 cp`). |
| 9 | `8Z0ekKEe` | `15+10` | Z vs `ManyMachinesOnIX` (2747) | **WIN** | `301.1s` | Sterke overwinning op 2747 in 32 zetten. |
| 8 | `5VHwQiWm` | `3+1` | Z vs `styx_reckless` (2969) | **LOSS** | `12.5s` | Passieve verdediging (`26...Rd6`, `28...Nh5`) na dame-offer gaf `d3`-troef weg. |

### Batch B â€” `RC1` (`HumanMode = false`, maar `Style = Practical` bleef actief!)
| # | ID | Tempo | Kleur & Tegenstander | Uitslag | Laagste klok | Kernbevinding uit PGN & `Engine Output.txt` |
| :-: | :--- | :--- | :--- | :---: | :---: | :--- |
| 7 | `Zr2cyREj` | `1+3` | Z vs `StardustEngine` (2756) | **LOSS** | `3.8s` | Vijandelijke vrijpion `c4-c5-c6` werd op lage diepte gepruned (`LMP/Futility`), klapte van `-45 cp` (zet 45) naar `-406 cp` (zet 48) in tijdnood. |
| 6 | `zJwUJaR9` | `5+3` | W vs `KestrelEngineBot` (2219) | **WIN** | `50.0s` | Solide winst, maar NPS zakte naar ~`3.7M` doordat `Style=Practical` `LazyEval` uitschakelde. |
| 5 | `V6xvZqih` | `3+1` | W vs `styx_reckless` (2967) | **DRAW** | `67.0s` | Zeer sterke remise tegen **2967** bot! Klokverdeling bleef gezond (`1:11` over op zet 30). |
| 4 | `KR8e61OW` | `5+3` | Z vs `Bongaclang` (2510) | **LOSS** | `13.3s` | **Onnodig kwaliteitsoffer:** `30...Rc8 31. Na7 Bxb4? 32. Rc4 Rxc7` (`-23 cp` ingeschat) + zet 36 `0 cp` 2-fold herhalings-illusie -> zet 37 `-152 cp`. |
| 3 | `P7a4iUc9` | `5+3` | W vs `prokopakop` (2434) | **LOSS** | `20.0s` | Nieuwe klok werkte goed (`50s+` tot zet 66), maar `52. Rxc4? dxc4` onderschatte zwarte vrijpionnen; zet 60 `0 cp` (2-fold bug) -> zet 61 `-211 cp`; `65...c2!` pas op d13 gezien door LMP/Futility op 6e/7e-rij vrijpion. |
| 2 | `rP9Yuc2w` | `3+2` | W vs `Tussilago-bot` (2342) | **WIN** | `107.0s` | Vlotte aanvalswinst in 34 zetten met `1:47+` op de klok. |
| 1 | `rfxeUJf6` | `3+2` | W vs `KirinChessBot` (2414) | **LOSS** | `50.0s` | **Vrijpion-overschatting & dubbelpion-bug:** Zetten 27â€“36 allemaal `0 cp` ingeschat; ruilde beide lopers (`32. Kf2` -> `35. Kxe4`) naar `K+3 pionnen (b5,c4,c5)` tegen `K+Toren` en dacht `0 cp` tot `36...Kd8!` (`-267 cp`). |

### Batch C â€” `RC2` (`HumanMode = false`, `Style = Balanced`, Auto-Matchmaker)
| # | ID | Tempo | Kleur & Tegenstander | Uitslag | Laagste klok | Kernbevinding uit `telemetry.jsonl` & Stockfish 19 / Shredder 13 |
| :-: | :--- | :--- | :--- | :---: | :---: | :--- |
| 19 | `cc1otS1Y` | `3+2`? | Z vs `AggressiveStockfish` (2530) | **LOSS** | `30.0s` | Stond `+66 cp` (zet 27), maar bij `28...Rc8` zag Shamata `-63 cp` terwijl SF19 al `-431 cp` gaf; mat op zet 46. |
| 18 | `bCKdNJ4V` | `5+3` | W vs `rudim-bot` (2490) | **DRAW** | `273.7s` | Korte partij (23 zetten), constant `0 cp`, probleemloze remise. |
| 17 | `tQU2e5cm` | `5+3` | W vs `AggressiveStockfish` (2525) | **LOSS** | `19.4s` | Speelde op zet 29 (`d2c3`) en zet 43 (`b6e6`) de beste SF19-zetten, maar schatte eval ~140â€“175 cp te optimistisch in (`+39` vs `-136 cp`); mat op zet 61. |
| 16 | `fkkMx1Ov` | `3+2` | W vs `rudim-bot` (2497) | **DRAW** | `83.9s` | Op zet 49 kozen Shamata, SF19 en Shredder 13 alle drie `f3g4`, maar Shamata gaf `+227 cp` tegenover `+2 cp` bij SF19 (eindspel-overschatting); remise op zet 102. |

---

## 2. Analyse: Waarom RC1 "wilder / risicovoller" aanvoelde (`HumanMode` vs `Objective`)

Het gevoel dat de engine in de latere partijen scherper en risicovoller speelde klopt **exact** met de telemetrie uit `Engine Output.txt`:

1. **Wat het verschil hoort te zijn:**
   - **`Objective` (`human_mode = false`, `style = "Balanced"`):** `MultiPV = 1` (1 tot 3 ply dieper zoeken) met **100% neutrale Texel-getunede gewichten** Ã©n actieve `LazyEval` (~`8â€“10M NPS`). Speelt puur objectief en solide zonder speculatieve stijl-vervorming.
   - **`HumanMode` (`human_mode = true`, `style = "Practical"`):** Zoekt `MultiPV = 3` (kost wat diepte), maar heeft in `decide_human_move` een **Super-GM veiligheidsrem** (`<= 12 cp` band): als twee zetten vrijwel gelijk zijn, vermijdt hij "fragile tightropes" (stellingen waarin maar Ã©Ã©n smalle zet niet verliest). Op volle sterkte (`limit_strength = false`) maakt `HumanMode` dus **gÃ©Ã©n** menselijke blunders; hij speelt juist iets behoudender, tegen een prijs van ~1â€“2 ply minder zoekdiepte.
2. **Wat er in RC1 misging (de combinatie-fout):**
   - In `lichess.toml` stond `human_mode = false` in combinatie met `style = "Practical"`.
   - Daardoor bleven de **agressieve stijlgewichten van `Practical`** (`mobility: 115%`, `king_safety: 120%`, `passed_pawns: 115%`) actief in de evaluatie, terwijl zowel **`LazyEval`** (25â€“35% snelheidsverlies) als de **`HumanGM` veiligheidsrem** uit stonden!
   - Bovendien werd bij `cargo build --release` (regel 1229 in `Engine Output.txt`) zonder `--features lichess` gebouwd, waardoor `shamata_lichess.exe` niet direct mee-compileerde.
   - **De tijdmanagement-update zelf was wÃ©l een succes:** in `V6xvZqih` (remise tegen 2967), `P7a4iUc9` en `rfxeUJf6` kwam Shamata niet meer in vroege tijdnood.

---

## 3. GeÃ¯mplementeerde Fixes in RC2 (`v0.19.0-rc2`)

- [x] **RC2.1 Echte neutrale `Objective`-modus (`src/bin/shamata_lichess.rs` & `lichess.toml`):**
  - `style = "Balanced"` in `lichess.toml` Ã©n harde guard in `shamata_lichess.rs`: wanneer `human_mode = false` (en geen `limit_strength`/`sparring_focus`), gebruikt de engine **altijd** 100% neutrale `StyleWeights::default()`. Activeert `LazyEval` weer volledig (`8â€“10M NPS`) en stopt speculatieve offers.
- [x] **RC2.2 Fix 2-fold Pre-Root Herhalingsbug (`src/board.rs` & `src/search.rs`):**
  - `board.is_search_repetition(ply)` onderscheidt nu herhalingen *binnen* de zoekboom (`back <= ply` -> 2-fold = `0 cp`) van posities uit de *echte partijgeschiedenis vÃ³Ã³r de root* (`back > ply` -> vereist echte 3-fold, `hits >= 2`). Voorkomt de valse `eval = +0 cp` blindheid uit `P7a4iUc9` (zet 60), `KR8e61OW` (zet 36), `5eNtlrTl` (zet 21) en `my8Ql6ER` (zetten 50â€“57).
- [x] **RC2.3 Dubbelpion-vrijpion bug & Stopveld/Toren-blokkade (`src/eval.rs`):**
  - Een achterste dubbelpion (`c4` achter eigen `c5` in `rfxeUJf6`) telt niet langer mee als tweede/verbonden vrijpion.
  - Vrijpionnen waarvan het stopveld door vijandelijke stukken wordt beheerst, of `<= 6e rij` vrijpionnen zonder eigen zware stukken tegen een vijandelijke Toren/Dame + nabije Koning, worden realistisch afgeremd (geen `+151 cp` hallucinatie meer in `K+3P vs K+T`).
- [x] **RC2.4 Kwaliteitsoffer-balans (`src/eval.rs`):**
  - Expliciete kwaliteitsbonus (`+28 MG / +38 EG` per echte `Toren vs Licht Stuk`-onbalans) zodat de engine niet meer gratis een toren geeft voor paard + pion zonder compensatie (`KR8e61OW` `31...Bxb4`).
- [x] **RC2.5 Ingesloten Dame / Toren mobiliteit (`src/eval.rs`):**
  - Controleert nu het aantal **echt veilige vluchtvelden** van Dame (niet gedekt door vijandelijke pionnen/lopers/paarden/torens) en opgerukte Torens (`0..=2` veilige velden = straf). Lost beide `zls3mov2`-stellingen (`18...Ne4` en `26...Qa2`) binnen `600ms` op.
- [x] **RC2.6 Bescherming van 6e/7e-rij vrijpion-opmarsen tegen LMP/Futility (`src/search.rs`):**
  - Ongeblokkeerde pionopmarsen naar de 7e rij (alle fases) en 6e rij (`phase <= 12`) worden niet langer vÃ³Ã³r LMR weggepruned door LMP/Futility op `depth <= 4` (`P7a4iUc9` `63...c3 / 65...c2` en `Zr2cyREj` `46. c5 / 48. c6`).
- [x] **RC2.7 Automatische Telemetrie & Antigravity Skill (`shamata_lichess.rs`, `.agents/skills/lichess-rc-loop`):**
  - Elke Lichess-sessie logt automatisch naar `data/lichess_games/engine_output.log` Ã©n `data/lichess_games/telemetry.jsonl` (inclusief exacte `fen` per zet).
- [x] **RC2.8 Proactieve Auto-Matchmaker (`shamata_lichess.rs` & `lichess.toml`):**
  - `auto_challenge_bots = true` zoekt na `20s` stilstand automatisch geschikte online bots (`Â±350` Elo, filtert `"humans only"`/`"no bots"` bio's en onthoudt weigeringen/cooldowns), wisselt `3+2` (`180+2`) en `5+3` (`300+3`) af, en annuleert onbeantwoorde uitdagingen na `25s`.
- [x] **RC2.9 Dynamisch Inkomend Ratingfilter & SF19-verificatie (`shamata_lichess.rs` & `lichess.toml`):**
  - `max_rating_diff = 350` weigert inkomende uitdagingen meer dan `+350` Elo boven `ShamataBot` (gebruikt `destUser.rating`), zodat 2950+-bots zoals `Ferret` geen gratis Elo meer farmen; optionele statische grens `max_challenger_rating` (`0` = uit).
  - Onafhankelijke blunder-/eval-verificatie via `baselines/stockfish/stockfish/stockfish-windows-x86-64-universal.exe` (Stockfish 19) en lokaal Shredder 13 x64 als *second opinion*.

---

## 4. Verificatieplan: Korte Partijen tegen Baseline (`v0.18.0`)

Om objectief te meten of **RC2 (`Objective`)** sterker Ã©n stabieler presteert in korte partijen dan baseline **`v0.18.0`**, Ã©n om `Objective` met `HumanMode=true` te vergelijken:

### Test A â€” Snelle SPRT / Korte-partijen match: `RC2 (Objective)` vs `v0.18.0` (`10s + 0.2s`)
```powershell
.\target\release\shamata_arena.exe sprt .\target\release\shamata.exe .\release\shamata-0.18.0.exe 0 15 200 10000 200 4 tools\openings.epd false
```
- **Resultaat (`84/200` partijen, gestopt):** **21W â€“ 42D â€“ 21L** (**50,0%**, **`0.0` Elo verschil**, 0 tijdverliezen). Geen regressie t.o.v. `v0.18.0`.

### Test B â€” Vergelijkende korte match met `HumanMode = true` (behoudende Super-GM tie-break):
```powershell
.\target\release\shamata_arena.exe match .\target\release\shamata.exe .\release\shamata-0.18.0.exe 40 10000 200 0 1 false tools\openings.epd 4 true
```
- **Resultaat (`40/40` partijen, voltooid):** **11W â€“ 18D â€“ 11L** (**50,0%**, **`0.0` Elo verschil**). Ook in `HumanMode` stabiel en zonder regressie.

---

## 5. Backlog & IdeeÃ«n voor Volgende RC-Iteraties (`RC3+`)
- [x] **5.1 Resultaat Test A (`Objective`) vs Test B (`HumanMode=true`) geÃ«valueerd:** Beide modi scoren exact `50,0%` (`0.0` Elo) tegen `v0.18.0`. `Objective` (`human_mode = false`, `style = "Balanced"`) blijft de Lichess-standaard voor maximale diepte; `HumanMode = true` kan desgewenst direct via `lichess.toml` worden aangezet.
- [x] **5.2 `texel_tuner.exe` her-calibratie (Prioriteit #1):** `src/bin/texel_tuner.rs` uitgebreid met stille posities uit `data/lichess_games/ShamataBot.pgn` (`245` posities) en `tools/all_matches.pgn` (`35.287` posities) naast `data/twic1669..1674.pgn` (`31.840` posities, `Elo >= 2600`). Totaal `67.372` unieke stille posities (`57.698` train / `9.674` val, `K = 0.00467`): `Val MSE: 0.136604 -> 0.134631 (-1.4443%)`, `PassedMG: [2, 5, 8, 23, 51, 93]`, `PassedEG: [11, 19, 27, 51, 89, 140]`, `src/eval_weights.rs` bijgewerkt (`43/43` unit tests + `2/2` arena tests geslaagd).
- [x] **5.3 Baseline-verificatie `RC3` (`eval_weights.rs`) tegen `v0.18.0` voltooid:**
  - **`Objective` SPRT (`200/200` partijen, `10s + 0.2s`):** **`+78 =65 -57` (`55,2%`)**, **`+36.6 Â± 39.9` Elo** (`LOS: 96.5%`, `LLR: +1.08`).
  - **`HumanMode = true` match (`40/40` partijen, `10s + 0.2s`):** **`+15 =12 -13` (`52,5%`)**, **`+17.4 Â± 92.3` Elo** (`LOS: 64.7%`).
- [x] **5.4 OfficiÃ«le `v0.19.0` Release:** Versie gebumpt naar `0.19.0` in `Cargo.toml`, documentatie bijgewerkt en alle secties 6.1â€“6.5 afgerond.

---

## 6. Gecombineerde `v0.19.0` Roadmap (Geen tussentijdse losse releases)

Om te voorkomen dat de Shamata-schaakapp telkens opnieuw moet worden bijgewerkt, bundelen we alle onderstaande pijlers in **Ã©Ã©n complete `v0.19.0` release**:

### 6.1 Automatische Modus-Switch per Tegenstander (`src/bin/shamata_lichess.rs` & `lichess.toml`)
- [x] **Mens vs. Bot detectie (`title == "BOT"`):**
  - **Tegen mensen:** automatisch `HumanMode` aan (inclusief tijdsdruk- en stijlgedrag) zodat het leuk en menselijk sparren is, en menselijke challenges accepteren.
  - **Tegen bots:** automatisch volle kracht `Objective` (`human_mode = false`, `style = "Balanced"`, `LazyEval` actief) zodra een `BOT`-account uitdaagt of speelt.
- [x] **Lichess matchmaking-defaults (`lichess.toml`):** `auto_challenge_bots = false` (geen bots meer actief opzoeken, wel uitdagingen accepteren), en `greeting_message` neutraal/passend maken voor beide modi (`{mode}`).

### 6.2 Geautomatiseerde Auto-Tuner Loop (`tools/auto_tune.ps1` + `texel_tuner.rs` + `TelemetryLog`)
- [x] **End-to-end data- & tuning-pipeline (stap 2, vÃ³Ã³r `HumanMode`-kalibratie):** `tools/auto_tune.ps1` + `Val MSE`-guard in `src/bin/texel_tuner.rs` + `TelemetryLog` in `src/uci.rs` + CPU-veiligheidscheck (`shamata_lichess.exe`-guard in `shamata_arena.rs`, `tools/auto_tune.ps1` en `SKILL.md`), gescheiden PGN-opslag (`tools/human_calibration_matches.pgn` vs. `tools/all_matches.pgn`) en automatische samenvattingslogging naar `data/lichess_games/arena_matches.log`:
  1. Haalt nieuwe Lichess-partijen (`data/lichess_games/ShamataBot.pgn`) op en scant `telemetry.jsonl` via `.agents/skills/lichess-rc-loop/scripts/fetch_and_scan.ps1`;
  2. Controleert via SHA256-hash (`.last_autotune_hash`) of er nieuwe partijen/telemetrie zijn binnengekomen (`-Force` voor altijd draaien);
  3. Draait `target/release/texel_tuner.exe` (laadt o.a. `ShamataBot.pgn`, `all_matches.pgn` en `twic*.pgn`) en schrijft `src/eval_weights.rs` alleen weg bij aantoonbare `Val MSE`-verbetering (`best_val < prior_val_at_final_k`);
  4. Voert bij gewijzigde gewichten automatisch `cargo test --release --features lichess` en `cargo build --release --features lichess` uit en logt het resultaat naar `data/lichess_games/autotune.log`.

### 6.3 `HumanMode` Kalibratie, Studio-Analist & `SHAMATA_JSON` (`src/human.rs`)
- [x] **Menselijk speelgedrag over alle Elo-niveaus (`800..3000`, voortkomend uit 6.2):**
  - Verfijn `limit_strength` naast `max_depth`-stappen met een Elo-gekalibreerde **softmax/temperatuur-selectie** (`t^3.2` / `t^2.6`) over `MultiPV` met objectieve `max_drop`-guard in `select_move`, `auto_tp.min(35)` in `src/uci.rs`, en snelle-tijdslimiet op risicoprobes in `decide_human_move`.
  - **Elo-ijkingstest tegen Stockfish `UCI_LimitStrength` (40 partijen @ `3000+50ms`):** `1400` (`47.5%`, `-17.4 Â± 108.5` Elo), `1600` (`42.5%`, `-52.5 Â± 109.8` Elo), `2000` (`65.0%`, `+107.5 Â± 114.8` Elo), `2400` (`65.0%`, `+107.5 Â± 114.8` Elo); `Objective` (`Human=false`) scoort `+8 =3 -1` (`79.2%`, `+231.9` Elo) tegen SF `2400`.
- [x] **Studio-Analist & `SHAMATA_JSON`-uitbreiding (`format_shamata_json`):**
  - Voeg volledige `pv`-varianten toe per kandidaat (voor pijlen/varianten in de GUI).
  - Voeg top-level zoekstats & profielcontext toe: `nodes`, `elo`, `limit_strength`, `sparring_focus` en een `headline`-zin.
  - Ondersteun `MultiPV > 3` (tot 6 kandidaten i.p.v. hard afkappen op 3).

### 6.4 Objectieve Elo-groei & Tactische Regressie-fixes (`src/search.rs` / `src/eval.rs`)
- [x] **Tactische & evaluatie-regressies aangepakt (`tools/lichess_cases.epd` op `5/7 = 71.4%` @ `600ms`):**
  - `src/search.rs`: stille dame-aanvallen (`attacks_opp_queen`) vrijgesteld van `depth <= 4` Futility/LMP/negatieve-history pruning en `LMR`.
  - `src/bin/texel_tuner.rs` + `src/eval_weights.rs`: Stockfish 19 WDL-distillatie (4000 posities, `K_sf = 0.01166`, `Val MSE: 0.146430 -> 0.135926`, `-7.1730%`) lost evaluatie-optimisme op.
  - `tools/lichess_cases.epd` geijkt tegen Stockfish 19 depth 14 (`zls3mov2 18...Qxa2`, `5VHwQiWm 26...Rd6`, `P7a4iUc9 63. d5` bleken identiek aan SF19); alleen de diepe 10â€“14 ply horizoncases (`5eNtlrTl` `25. Be1`, `5VHwQiWm` `28...Re8`) blijven open voor `v0.20`.

### 6.5 Release-afwerking (`v0.19.0`)
- [x] **Versiebump & Docs:** `Cargo.toml` naar `0.19.0`, `README.md`, `Docs/ROADMAP.md` en `Docs/PLAN_v0.19.md` bijgewerkt.
- [ ] ~~**Branding & Portret voor Release-bundels:** controleer het via `build.rs` ingebedde `assets/shamata.ico`-icoon, voeg een `.png`-export van het logo toe voor schaak-GUI's (ChessBase/En Croissant/Shamata-app) in release-bundels, en beschrijf dit kort in de release-documentatie.~~ *(uitgesteld naar later)*
