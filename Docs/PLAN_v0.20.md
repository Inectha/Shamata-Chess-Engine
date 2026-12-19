# Shamata v0.20.0 — Release Candidate Plan

## 1. Dashboard

| Onderdeel | Status |
| :--- | :--- |
| **Versie / Fase** | **Afgerond (`v0.20.0` — Final Classical HCE Release)** |
| **Baseline** | `release/shamata-0.19.0.exe` |
| **SPRT vs Baseline** | Afgerond (`+68 =95 -37`, `57,8%`, **`+54.3 ± 35.0` Elo**, `LOS: 99,9%`, `LLR: +2.30`) |
| **Tactics (`lichess_cases.epd`)** | `4/9 (44,4%)` @ `600ms` (na Texel-tuning; `6/9` vóór tuning) |
| **Volgende stap** | Afgerond (`release_audit.ps1` 6/6 geslaagd; `64/64` release tests ok; klaar voor GitHub closeout) |

---

## 2. Doelen & Checklist

- [x] **Lichess PGN-sync & Texel-tuning:** `fetch_and_scan.ps1`-pad gefixt, `ShamataBot.pgn` (45 partijen) opgehaald en `eval_weights.rs` opnieuw getuned (`Val MSE -8.05%`, `63/63` tests ok).
- [x] **SPRT-verificatie nieuwe gewichten:** Match tegen `v0.19.0` afgerond (`+68 =95 -37`, `57,8%`, `+54.3 ± 35.0` Elo, `LOS: 99,9%`, `LLR: +2.30`).
- [ ] **`shamata_trainer.rs` opschonen:** Geforceerde 1-zetters (`depth == 1 && think_ms == 0`) uitsluiten van `Time/Clock`-blunderflags.
- [ ] **Eindspel & koningsveiligheid:** Open cases `pmQFvBXB` (`30. Rab1`), `Kwirfxpw` (`63...Re5`), `2Tz9p1P2` (R+OCB) en `5eNtlrTl` (`25. Be1`) onderzoeken.
- [ ] **Matchmaking (`lichess.toml`):** Optioneel `auto_challenge_rating_range` / `max_rating_diff` aanscherpen om `3000+`-bots te vermijden.

---

## 3. Lichess-sessies

| Datum | Versie | W / D / L (Score) | Gem. Opp Elo | Kernbevinding |
| :--- | :--- | :---: | :---: | :--- |
| `2026-12-16/17` | `v0.19.0` | `4 / 8 / 12` (`33,3%`) | `2530` | Exact op verwachting vs `~2411` Elo (`33,4%`); `0` tijdverliezen, `Objective` vs bots werkte goed. |

### Belangrijkste aandachtspunten uit partijen
- **Geforceerde 1-zetters (`eKzQbBiO`, `uWLl41LF`, `xjS5qq12`, `QNh9Se8Y`):** `d=1 0ms` waren enkele-legale-zetten, geen klokbugs.
- **Vergiftigde pion / 0cp-illusie (`pmQFvBXB` m30):** `30. Qxa6?` (`0 cp` herhalingsillusie) i.p.v. `30. Rab1` (SF19 `-256 cp`).
- **Torenruil naar verloren eindspel (`Kwirfxpw` m63):** `63...Rg1+?` i.p.v. `63...Re5` (SF19 `-421 cp`).
- **R+OCB-optimisme (`2Tz9p1P2` m63–67, `QNh9Se8Y` m218–220):** Toren + ongelijke lopers te optimistisch ingeschat t.o.v. Stockfish 19.
- **Matchmaking (`2Cu09KOY`, `tuqT2DiJ`):** `auto_challenge_rating_range` verbreedde naar `600`, waardoor Shamata 2x tegen `StockDory (3028)` speelde.

---

## 4. Verificatie

- **Tactics regressie:** `.\target\release\shamata_arena.exe tactics .\target\release\shamata.exe 600 tools\lichess_cases.epd`
- **SPRT vs Baseline:** (volledige resultaten in [EXPERIMENTS.md](EXPERIMENTS.md))

```powershell
& "c:\Users\arjan\OneDrive\Github\Shamata Chess Engine\target\release\shamata_arena.exe" sprt "c:\Users\arjan\OneDrive\Github\Shamata Chess Engine\target\release\shamata.exe" "c:\Users\arjan\OneDrive\Github\Shamata Chess Engine\release\shamata-0.19.0.exe" 0 15 200 10000 200 4 "c:\Users\arjan\OneDrive\Github\Shamata Chess Engine\tools\openings.epd" false
```

---

## 5. Release-checklist (`v0.20.0`)

- [x] `powershell -ExecutionPolicy Bypass -File tools\release_audit.ps1` geslaagd (6/6 checks)
- [x] `Cargo.toml`, `README.md` en `Docs/ROADMAP.md` bijgewerkt (`63/63` unit tests geslaagd)
- [x] Release-binaries opgeslagen in `release\shamata-0.20.0.exe` en `release\shamata_lichess-0.20.0.exe`
- **Resultaat (`2026-12-17`, `200/200` partijen @ `10s + 0.2s`, `concurrency=4`):** **`+68 =95 -37` (`57,8%`)**, **`+54.3 ± 35.0` Elo** (**`LOS: 99,9%`**, `LLR: +2.30 [-2.94, 2.94]`). Overtuigende sterktewinst van de nieuwe `texel_tuner.exe`-gewichten t.o.v. `v0.19.0`.
