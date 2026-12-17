# Shamata vX.Y.Z — Release Candidate Plan

## 1. Dashboard

| Onderdeel | Status |
| :--- | :--- |
| **Versie / Fase** | `vX.Y.Z-RC1` (`YYYY-MM-DD`) |
| **Baseline** | `release/shamata-X.Y.Z.exe` |
| **SPRT vs Baseline** | *Nog te draaien* (zie [EXPERIMENTS.md](EXPERIMENTS.md)) |
| **Tactics (`lichess_cases.epd`)** | `X/Y (Z%)` @ `600ms` |
| **Volgende stap** | *Korte actie in 1 zin* |

---

## 2. Doelen & Checklist

- [ ] **Doel 1:** Korte beschrijving in 1 regel.
- [ ] **Doel 2:** Korte beschrijving in 1 regel.

---

## 3. Lichess-sessies

| Datum | Versie | W / D / L (Score) | Gem. Opp Elo | Kernbevinding |
| :--- | :--- | :---: | :---: | :--- |
| `YYYY-MM-DD` | `vX.Y.Z` | `0 / 0 / 0` (`0%`) | `—` | Korte samenvatting |

### Belangrijkste aandachtspunten uit partijen
- **Thema 1:** Korte toelichting + partij-ID's.

---

## 4. Verificatie

- **Tactics regressie:** `.\target\release\shamata_arena.exe tactics .\target\release\shamata.exe 600 tools\lichess_cases.epd`
- **SPRT vs Baseline:** (volledige resultaten in [EXPERIMENTS.md](EXPERIMENTS.md))

```powershell
& "<pad>\target\release\shamata_arena.exe" sprt "<pad>\target\release\shamata.exe" "<pad>\release\shamata-X.Y.Z.exe" 0 15 200 10000 200 4 "<pad>\tools\openings.epd" false
```

---

## 5. Release-checklist (`vX.Y.Z`)

- [ ] `powershell -ExecutionPolicy Bypass -File tools\release_audit.ps1` geslaagd
- [ ] `Cargo.toml`, `README.md` en `Docs/ROADMAP.md` bijgewerkt
- [ ] Release-binary opgeslagen in `release\shamata-X.Y.Z.exe`
