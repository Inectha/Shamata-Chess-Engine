# Shamata — Experimentenlogboek (`SPRT` & `shamata_trainer`)

> **Doel:** Kort, scanbaar overzicht van alle geïsoleerde engine-experimenten, SPRT-uitslagen en besluiten.  
> **Conventie:** Nieuwste iteratie bovenaan · Eén hoofdtabel voor snel overzicht · Details van afgeronde/teruggedraaide experimenten in `<details>`-blokken · Roadmaps en Lichess-sessies staan in `Docs/PLAN_v*.md`.

---

## 1. Overzichtstabel (Alle Experimenten)

| ID | Datum | Iteratie | Hypothese / Scope | Tijdcontrole | Score (`W/D/L`) | Elo (`±95%`) | LLR | Besluit |
| :-: | :--- | :--- | :--- | :--- | :--- | :---: | :---: | :--- |
| **Exp 5** | 2026-12-17 | `v0.20` | **Texel Tuning** (`84.221` pos incl. `ShamataBot.pgn` + `12k` SF19 WDL) | `10000+200ms` | `+68 =95 -37` (`57.8%`) | `+54.3 ± 35.0` | `+2.30` | ✅ **Behouden** (`LOS 99.9%`, 200g, `63/63` tests) |
| **Exp 4** | 2026-12-16 | `v0.19` | `HumanMode=true` vs `Objective` tegen bots | `5000+100ms` | `+46 =93 -61` (`46.2%`) | `-26.1 ± 35.4` | `-1.34` | ❌ **Behoud `Objective` vs bots** (`INCONCLUSIVE`, 200g) |
| **Exp 2** | 2026-12-16 | `v0.19` | `src/uci.rs`: milde klokconservering middenspel (`mtg`/`hard_cap`) | `5000+100ms` | `+43 =109 -48` (`48.8%`) | `-8.7 ± 32.6` | `-0.61` | ❌ **Teruggedraaid** (`INCONCLUSIVE`, 200g) |
| **Exp 3** | 2026-12-16 | `v0.19` | `src/search.rs`: pruning-bescherming bij koningsaanvallen | `2000+50ms` | `+111 =176 -113` (`49.8%`) | `-1.7 ± 25.5` | `-0.38` | ❌ **Teruggedraaid** (`INCONCLUSIVE`, 400g) |
| **Exp 1** | 2026-12-16 | `v0.19` | `src/eval.rs`: handmatige OCB & Rook+OCB eindspelschaling | `2000+50ms` | `+95 =192 -113` (`47.8%`) | `-15.6 ± 24.6` | `-1.74` | ❌ **Teruggedraaid** (`INCONCLUSIVE`, 400g) |
| **Exp 1–3** | 2026-12-16 | `v0.19` | Gecombineerde run (`eval` + `uci` + `search`) | `2000+50ms` | `+84 =160 -115` (`45.7%`) | `-30.1 ± 26.8` | `-3.06` | ❌ **Verworpen** (`H0 ACCEPTED`, 359g) |

---

## 2. Afgeronde Iteratie — `v0.20` (`2026-12-17`)

### Exp 5 — Datagedreven Texel Tuning (`src/eval_weights.rs`)
- **Aanleiding:** Conclusie uit Iteratie 1 dat handmatige eindspelschaling en klok-afknijping contraproductief waren; structurele eval-winst moet uit `texel_tuner.exe` komen.
- **Wijziging:** `texel_tuner.exe` gedraaid met `ShamataBot.pgn` (`777` posities uit 45 Lichess-partijen), `all_matches.pgn` (`51.494` posities) en `TWIC >= 2600` (`84.221` unieke posities totaal + `12.000` Stockfish 19 WDL-distillaties).
- **Offline metriek:** `Val MSE: 0.137709 -> 0.126622 (-8.0514% vs Prior)` · `63/63` tests geslaagd · `lichess_cases.epd`: `4/9` (`44.4%`) @ `600ms`.
- **SPRT-verificatie (tegen `release/shamata-0.19.0.exe`):** `H0=+0.0`, `H1=+15.0`, `10000+200ms`, `C=4` → **`+68 =95 -37` (`57.8%`) | Elo: `+54.3 ± 35.0` | LOS: `99.9%` | LLR: `+2.30 [-2.94, 2.94]`** (200g).
- **Release-binaries:** `release/shamata-0.20.0.exe` en `release/shamata_lichess-0.20.0.exe` gebouwd (`63/63` unit tests geslaagd).

---

## 3. Afgeronde Iteratie — `v0.19` (`2026-12-16`)

**Kernconclusie:** Geen van de drie handmatige heuristieken (`Exp 1–3`) of `HumanMode` tegen bots (`Exp 4`) leverde Elo-winst op in geïsoleerde SPRT. Codebase bleef op de schone `v0.19.0`-baseline met `auto_mode_by_opponent = true` (`Objective` tegen `BOT`s).

<details>
<summary><strong>Baseline Observatie — 2026-12-16 (12 partijen, 718 zetten)</strong></summary>

- **Score:** `1 / 4 / 7` (`25.0%`) — `v0.18.0`: `1/2/3` (`33.3%`), `v0.19.0`: `0/2/4` (`16.7%`). Wit `0/3/3`, Zwart `1/1/4`.
- **Telemetrie:** `avg_depth = 15.8`, `avg_think = 3890 ms`, `avg_nps = 5,457,314`, `ponder_hit = 50.9%` (`322/633`), `low_clock (<10s) = 98` zetten.
- **Swings (20 geflagd):** Opening `0`, Middlegame `9`, Endgame `11`. Oorzaak (top 10 SF 400ms): `Search/Tactic = 4`, `Eval/Positional = 2`, `Time/Clock = 1`, `Unverified = 13`.

</details>

<details>
<summary><strong>Exp 1 — OCB & Rook+OCB Eindspelschaling (src/eval.rs) — Teruggedraaid (-15.6 Elo)</strong></summary>

- **Diagnose:** In pure OCB (`mg_phase == 2`, `fkkMx1Ov` m49/50) gaf `ocb_pct = 45%` nog `+227 cp` bij een TB-remise (`SF +17 cp`). In Rook+OCB (`mg_phase == 6`, `2Tz9p1P2` m67/68) dempte `rocb_pct = 70%` ook bij een beslissende vrijpion (`h5`).
- **Geteste wijziging:** Pure OCB aangescherpt (`22% / 28% / 45% / 58%`); Rook+OCB alleen gedempt zonder vrijpionnen (`72% / 80% / 90%`, met vrijpion `92% / 100%`).
- **SPRT:** `shamata_arena sprt shamata.exe shamata-0.19.0.exe -5 10 400 2000 50 4 tools\openings.epd` → `+95 =192 -113 (47.8%) | Elo: -15.6 ± 24.6 | LOS: 10.6% | LLR: -1.74` (**INCONCLUSIVE**, 400g).

</details>

<details>
<summary><strong>Exp 2 — Tijdnood- & Middenspel-klokbeheer (src/uci.rs) — Teruggedraaid (-8.7 Elo)</strong></summary>

- **Diagnose:** In `tuqT2DiJ` (m70–78) zakte de klok naar `2050..2140 ms` doordat `mtg = 32` en `raw_inc = 75%` de increment opmaakten.
- **Geteste wijziging:** `mtg` verhoogd (`48/44/40/38/36/34`), `raw_inc` naar `2/3`, strenge `<10s`/`<5s` increment- en `soft_cap`/`hard_cap`-limieten.
- **SPRT:** `shamata_arena sprt shamata.exe shamata-0.19.0.exe -5 10 200 5000 100 4 tools\openings.epd` → `+43 =109 -48 (48.8%) | Elo: -8.7 ± 32.6 | LOS: 30.0% | LLR: -0.61` (**INCONCLUSIVE**, 200g).

</details>

<details>
<summary><strong>Exp 3 — Middenspel Tactische Pruning bij Koningsaanvallen (src/search.rs) — Teruggedraaid (-1.7 Elo)</strong></summary>

- **Diagnose (`cc1otS1Y` m32–34, `tQU2e5cm` m48–50):** Verdedigingen in `own_king_ring` bij `own_high_danger` werden bij `depth <= 4` nog gepruned door LMP/Futility/History/SEE, en `high_danger` gold pas vanaf `depth >= 3`.
- **Geteste wijziging:** `high_danger` vanaf `depth >= 2`, `futility_base + 120 cp`, `own_king_ring`-zetten vrijgesteld van LMP/Futility/History/SEE-pruning.
- **SPRT:** `shamata_arena sprt shamata.exe shamata-0.19.0.exe -5 10 400 2000 50 4 tools\openings.epd` → `+111 =176 -113 (49.8%) | Elo: -1.7 ± 25.5 | LOS: 44.7% | LLR: -0.38` (**INCONCLUSIVE**, 400g).

</details>

<details>
<summary><strong>Exp 1+2+3 Gecombineerd — Verworpen (-30.1 Elo, H0 ACCEPTED)</strong></summary>

- **SPRT (`2000+50ms`, `C=4`):** `+84 =160 -115 (45.7%) | Elo: -30.1 ± 26.8 | LOS: 1.4% | LLR: -3.06 [-2.94, 2.94]` → **H0 ACCEPTED** na 359 partijen. Op `2s+0.05s` viel de hele partij onder `<5s`, waardoor Exp 2 de engine ~30–40% minder denktijd gaf.

</details>

<details>
<summary><strong>Exp 4 — HumanMode=true vs Objective tegen bots — Verworpen (-26.1 Elo)</strong></summary>

- **Hypothese:** `HumanMode = true` (`style = "Balanced"`, `limit_strength = false`) zou via praktische zetvariatie tegen bots op `d=15..20` beter scoren.
- **SPRT (`5000+100ms`, `C=4`):** `shamata_arena sprt shamata.exe shamata-0.19.0.exe -5 10 200 5000 100 4 tools\openings.epd human` → `+46 =93 -61 (46.2%) | Elo: -26.1 ± 35.4 | LOS: 7.4% | LLR: -1.34` (**INCONCLUSIVE**, 200g; begon `+8 =7 -1` maar verloor daarna terrein door `MultiPV = 3`-diepteverlies en `<= 25 cp`-concessies).

</details>

---

## Sjabloon voor nieuw experiment

```markdown
### Exp N — <Korte titel> (`<bestand>`)
- **Hypothese:** <Wat testen we en waarom?>
- **Wijziging:** <Korte samenvatting van de code-/config-aanpassing>
- **SPRT:** `<commando>` → `<score> | Elo: <x ± y> | LLR: <llr>` (**<VERDICT>**)
- **Besluit:** <Behouden / Teruggedraaid + 1 zin waarom>
```


---

## Experiment 5 — Datagedreven Texel Tuning + Lichess `v0.19.0` Partijen (`2026-12-17`)
- **Hypothese:** Her-calibratie van `src/eval_weights.rs` via `texel_tuner.exe` met de 45 Lichess-partijen (`ShamataBot.pgn`, `777` stille posities) + `data/all_matches.pgn` (`51.494`) + `TWIC >= 2600` (`84.221` totaal) en `12.000` Stockfish 19 WDL-distillaties levert directe Elo-winst op tegen `v0.19.0`.
- **Tuning-resultaat:** `Val MSE: 0.137709 -> 0.126622 (-8.0514% vs Prior)` in `300` epochs (`K = 0.01165`).
- **Lokale SPRT-verificatie (`shamata.exe` vs `release/shamata-0.19.0.exe`, `10000+200ms`, `concurrency=4`, `H0=0, H1=15`, max `200` partijen):**
  - **Uitslag:** **`Score: +68 =95 -37 (57.8%) | Elo: +54.3 +/- 35.0 | LOS: 99.9% | LLR: +2.30 [-2.94, 2.94]`** (gestopt op max 200 partijen; statistisch **`99.9%` LOS** en **`+54.3` Elo** sterker dan `v0.19.0`).
- **Conclusie:** Grote, datagedreven sprong voorwaarts — de nieuwe gewichten blijven behouden voor `v0.20.0` (`release/shamata-0.20.0.exe` en `release/shamata_lichess-0.20.0.exe` gebouwd, `63/63` unit tests geslaagd).
