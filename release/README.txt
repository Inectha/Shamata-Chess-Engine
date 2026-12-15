Shamata Chess Engine v0.18.0 — Ready-to-Use Release Package
============================================================

Quick Start in Any UCI Chess GUI (Shredder, Aquarium, Arena, Lucas Chess, ChessBase, En Croissant, Shamata GUI):
1. Add UCI engine -> select: shamata-0.18.0.exe (or shamata.exe)
2. Recommended Tournament Settings (~2950-3000 Elo):
   - Hash: 128 or 256 MB
   - Threads: 4 (or number of physical CPU cores)
   - MultiPV: 1
   - OwnBook: true (uses books\gm2001.bin automatically)
   - SyzygyPath: path to your 3/4/5-piece Syzygy folder (if installed)
   - HumanMode: false
   - UCI_LimitStrength: false

3. Commentator / Broadcast Studio Mode (Svidler / Leko Mode):
   - HumanMode: true
   - UCI_ShowWDL: true
   - BroadcastJson: true
   - Style: Practical (or Balanced / Attack / Defense)
   - TimePressure: 0..100 (0 = auto-scales from game clock wtime/btime)
   -> Emits live UCI `info string` explanations (`ShamataLive`, `Candidate`, `Why`, `Shamata Choice`) AND structured `SHAMATA_JSON` telemetry!

4. Human-Like Sparring Partner Mode:
   - HumanMode: true
   - UCI_LimitStrength: true
   - UCI_Elo: 800..3000
   - Style: Balanced / Attack / Defense / Practical
   - SparringFocus: Normal / TestDefense / TestEndgame / TestTactics

5. Native Lichess Bot (shamata_lichess.exe):
   - Set $env:LICHESS_TOKEN = "lip_..." (or create lichess.local.toml)
   - Verify with: shamata_lichess.exe --check-config
   - Run: shamata_lichess.exe

Full documentation: MANUAL.md
License: GNU GPLv3 (LICENSE)
