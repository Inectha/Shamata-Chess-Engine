# Shamata v0.17.0 — Ontwikkelplan & Leidraad

> **Context:** `v0.16.0` is gereleased (`release/shamata-0.16.0.exe`).  
> **Doel van `v0.17.0`:** Shamata doorontwikkelen als snelle (~5M+ n/s), tactisch betrouwbare **tweede opinie & sparringpartner rond d18–d24 naast Stockfish** — niet als blinde Elo-/diepte-race naar d33.

---

## Succescriteria voor v0.17.0
- **Doeldiepte & snelheid:** Stabiele **d18–d24** bij snelle interactieve analyse zonder noemenswaardig n/s-verlies t.o.v. `v0.16.0`.
- **Geen blinde Elo-race:** Wijzigingen die hogere diepte kopen ten koste van tactische breedte of opgeblazen evaluaties worden **niet** geaccepteerd.
- **Klaar om te pushen betekent:** Alle fases hieronder afgerond, `cargo test --release` en `cargo build --release` groen, release-binary (`release/shamata-0.17.0.exe` / `release/shamata.exe`) bijgewerkt en `git status` klaar voor commit & push.

---

## Fase 1 — Evaluatie- & WDL-kalibratie
**Bestanden:** `src/human.rs`, `src/uci.rs`, `src/eval_weights.rs`, `src/bin/texel_tuner.rs`  
**Doel:** Zorgen dat centipawn-scores, *Disagreement*-signalen naast Stockfish en de *White / Draw / Black* WDL-verdeling eerlijk en consistent zijn bij d18–d24.

- [x] **WDL-formule auditen & ijken:** Inspecteer `compute_objective_wdl` en `compute_human_wdl` in `src/human.rs` en de `UCI_ShowWDL`-aansturing in `src/uci.rs`. Controleer dat de cp-naar-WDL-curve bij o.a. +0.50, +1.00 en +2.00 realistische winst/remise/verlies-kansen geeft.
- [x] **WDL unit tests toevoegen:** Test symmetrie (`WDL(+cp)` vs `WDL(-cp)`), som = 1000‰ en plausibele waarden rond `0`, `75`, `150` en `300` cp.
- [x] **Evaluatieschaal controleren:** Controleer in `src/eval_weights.rs` (en zo nodig via `src/bin/texel_tuner.rs`) of er geen structurele schaalafwijkingen zijn die onnodige *Disagreement* met Stockfish veroorzaken in rustige stellingen.

---

## Fase 2 — Zoekbreedte & MultiPV-stabiliteit
**Bestanden:** `src/search.rs`  
**Doel:** Voorkomen dat menselijke/tactische tegenkansen worden weggesnoeid en zorgen voor stabiele 2e/3e MultiPV-lijnen rond d18–d24.

- [x] **LMR & Pruning auditen:** Inspecteer `lmr_table` / `lmr_base`, Reverse Futility Pruning, Futility Pruning en Singular Extensions in `src/search.rs`.
- [x] **Tactische & MultiPV-breedte bewaken:** Beoordeel of in `MultiPV > 1` of bij tactisch onrustige stellingen (bijv. koningsaanval / hoge spanning) LMR of Futility Pruning te scherp staat, en stuur waar nodig conservatiever bij zonder n/s-verlies.
- [x] **MultiPV-rapportage controleren:** Zorg dat bij `MultiPV = 2..5` alle lijnen op gelijke diepte en met consistente score/WDL worden uitgestuurd (belangrijk voor *Game Flow & Review* en *Horizon Minimax*).

---

## Fase 3 — Sparring- & Horizon-laag
**Bestanden:** `src/human.rs`, `src/uci.rs`  
**Doel:** Shamata als volwaardige sparringpartner laten spelen op d18–d24.

- [x] **Sparring-beslislogica nalopen:** Review `HumanConfig`, `adjust_limits` en `decide_human_move` in `src/human.rs`.
- [x] **`SparringFocus` & `Style` op d18–d24:** Controleer of `Normal`, `TestDefense`, `TestEndgame`, `TestTactics` en `Balanced`, `Attack`, `Defense`, `Practical` bij diepere zoekbomen merkbaar en zinvol blijven sturen zonder onrealistische blunders.
- [x] **Unit tests voor Sparring & UCI:** Dek combinaties af zoals `MultiPV` + `HumanMode` en `UCI_ShowWDL` + `SparringFocus`.

---

## Fase 4 — Verificatie, Documentatie & Release-voorbereiding
- [x] **Snelle lokale verificatie (door agent):**
  - `cargo test --release`
  - `cargo build --release`
  - Korte `bench`-check
- [x] **Lange verificatie (lokaal door gebruiker, 0 credits):**
  - Agent levert exacte PowerShell-commando's aan voor `shamata_arena` (`tactics` en een match tegen `release/shamata-0.16.0.exe` of `baselines/shamata-0.16-f0.exe`).
  - Gebruiker draait deze lokaal en koppelt de uitslag terug.
- [x] **Versie & docs bijwerken naar `0.17.0`:**
  - `Cargo.toml` (`version = "0.17.0"`)
  - `src/uci.rs` (`id name Shamata 0.17.0`)
  - `README.md` en `ROADMAP.md` synchroniseren met de werkelijke status
  - `release/shamata.exe` en `release/shamata-0.17.0.exe` bijwerken
  - Git-status controleren met GitHub Desktop's git (`C:\Users\arjan\AppData\Local\GitHubDesktop\app-*\resources\app\git\cmd\git.exe`) zodat alles klaarstaat om te pushen.
