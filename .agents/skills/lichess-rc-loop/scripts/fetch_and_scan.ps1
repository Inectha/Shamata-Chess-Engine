# Fetches latest Lichess games for the configured bot account and scans telemetry.jsonl for eval drops & clock scrambles.
$ErrorActionPreference = "Stop"

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot "..\..\..\..")
Set-Location $repoRoot

$outDir = Join-Path $repoRoot "data\lichess_games"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$tok = $env:LICHESS_TOKEN
if (-not $tok -and (Test-Path "lichess.local.toml")) {
    $rawLocal = Get-Content "lichess.local.toml" -Raw
    if ($rawLocal -match 'token\s*=\s*"([^"]+)"') {
        $tok = $matches[1]
    }
}

if ($tok) {
    $headers = @{ Authorization = "Bearer $tok" }
    $acc = Invoke-RestMethod -Uri "https://lichess.org/api/account" -Headers $headers
    $u = $acc.username
    $pgnPath = Join-Path $outDir "$u.pgn"
    Invoke-WebRequest -Uri "https://lichess.org/api/games/user/$($u)?clocks=true&evals=true&opening=true" `
        -Headers @{ Authorization = "Bearer $tok"; Accept = "application/x-chess-pgn" } `
        -OutFile $pgnPath
    Write-Output "=== Downloaded PGN: $pgnPath ($((Get-Item $pgnPath).Length) bytes) ==="

    $rawPgn = Get-Content $pgnPath -Raw
    $blocks = $rawPgn -split "(?=\[Event )"
    $idx = 0
    foreach ($b in $blocks) {
        if ($b.Trim() -eq "") { continue }
        $idx++
        $w = if ($b -match '\[White "([^"]+)"\]') { $matches[1] } else { "" }
        $bl = if ($b -match '\[Black "([^"]+)"\]') { $matches[1] } else { "" }
        $we = if ($b -match '\[WhiteElo "([^"]+)"\]') { $matches[1] } else { "" }
        $be = if ($b -match '\[BlackElo "([^"]+)"\]') { $matches[1] } else { "" }
        $res = if ($b -match '\[Result "([^"]+)"\]') { $matches[1] } else { "" }
        $gid = if ($b -match '\[GameId "([^"]+)"\]') { $matches[1] } else { "" }
        $dt = if ($b -match '\[UTCDate "([^"]+)"\]') { $matches[1] } else { "" }
        $tm = if ($b -match '\[UTCTime "([^"]+)"\]') { $matches[1] } else { "" }
        $tc = if ($b -match '\[TimeControl "([^"]+)"\]') { $matches[1] } else { "" }
        Write-Output ("#{0}: [{1}] {2} ({3}) vs {4} ({5}) | {6} | {7} {8} | TC:{9}" -f $idx, $gid, $w, $we, $bl, $be, $res, $dt, $tm, $tc)
    }
} else {
    Write-Output "[WARN] No Lichess token found in LICHESS_TOKEN or lichess.local.toml; skipping API download."
}

$sfPath = Join-Path $repoRoot "baselines\stockfish\stockfish\stockfish-windows-x86-64-universal.exe"
function Invoke-StockfishCheck {
    param([string]$Fen, [int]$MoveTimeMs = 400)
    if (-not (Test-Path $sfPath) -or [string]::IsNullOrWhiteSpace($Fen)) { return $null }
    $cmds = "uci`nisready`nposition fen $Fen`ngo movetime $MoveTimeMs`nquit`n"
    $out = $cmds | & $sfPath 2>$null
    $bestLine = ($out | Where-Object { $_ -match '^info .* score (cp|mate) ' } | Select-Object -Last 1)
    $bmLine = ($out | Where-Object { $_ -match '^bestmove ' } | Select-Object -Last 1)
    $bm = if ($bmLine -match '^bestmove\s+(\S+)') { $matches[1] } else { "?" }
    $sc = if ($bestLine -match 'score (cp -?\d+|mate -?\d+)') { $matches[1] } else { "?" }
    return "SF19: best=$bm ($sc)"
}

$telemetryFiles = @(
    @{ Label = "Lichess Bot"; Path = (Join-Path $outDir "telemetry.jsonl") },
    @{ Label = "Standalone UCI Engine"; Path = (Join-Path $repoRoot "data\engine_logs\uci_telemetry.jsonl") }
)

foreach ($tf in $telemetryFiles) {
    $jsonlPath = $tf.Path
    if (Test-Path $jsonlPath) {
        Write-Output "`n=== Telemetry Scan [$($tf.Label)] (eval drops >= 90 cp or clock < 10s) ==="
        $prevEval = @{}
        $prevMove = @{}
        $sfChecks = 0
        $malformedLines = 0
        foreach ($line in Get-Content $jsonlPath) {
            if ($line.Trim() -eq "") { continue }
            try {
                $ev = $line | ConvertFrom-Json
            } catch {
                $malformedLines++
                continue
            }
            if ($ev.event -eq "move" -and $null -ne $ev.eval_cp) {
                $gid = $ev.game_id
                $cur = [int]$ev.eval_cp
                if ($prevEval.ContainsKey($gid)) {
                    $p = $prevEval[$gid]
                    $drop = $p - $cur
                    if ($drop -ge 90 -and $p -gt -600) {
                        $sfInfo = ""
                        if ($sfChecks -lt 10 -and $ev.fen) {
                            $resSf = Invoke-StockfishCheck -Fen $ev.fen -MoveTimeMs 400
                            if ($resSf) { $sfInfo = " | $resSf"; $sfChecks++ }
                        }
                        Write-Output ("  [DROP -{0} cp] game={1} m{2} ({3}): {4:+} -> {5:+} cp | prev={6}{7} | fen={8}" -f $drop, $gid, $ev.fullmove, $ev.uci, $p, $cur, $prevMove[$gid], $sfInfo, $ev.fen)
                    }
                }
                if ($null -ne $ev.our_time_ms -and [int]$ev.our_time_ms -lt 10000) {
                    Write-Output ("  [LOW CLOCK {0}ms] game={1} m{2} ({3}) eval={4:+} cp" -f $ev.our_time_ms, $gid, $ev.fullmove, $ev.uci, $cur)
                }
                $prevEval[$gid] = $cur
                $prevMove[$gid] = "m$($ev.fullmove):$($ev.uci)"
            }
        }
    }
}
