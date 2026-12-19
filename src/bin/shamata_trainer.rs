use serde::Deserialize;
use std::collections::HashMap;
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

const DEFAULT_TELEMETRY: &str = "data/lichess_games/telemetry.jsonl";
const DEFAULT_UCI_TELEMETRY: &str = "data/engine_logs/uci_telemetry.jsonl";
const DEFAULT_ENGINE_LOG: &str = "data/lichess_games/engine_output.log";
const DEFAULT_PGN: &str = "data/lichess_games/ShamataBot.pgn";
const DEFAULT_SF: &str = "baselines/stockfish/stockfish/stockfish-windows-x86-64-universal.exe";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum GamePhase {
    Opening,
    Middlegame,
    Endgame,
}

impl GamePhase {
    fn label(self) -> &'static str {
        match self {
            GamePhase::Opening => "Opening",
            GamePhase::Middlegame => "Middlegame",
            GamePhase::Endgame => "Endgame",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum RootCause {
    TimeScramble,
    SearchTactic,
    EvalPositional,
    HumanMode,
    Unverified,
}

impl RootCause {
    fn label(self) -> &'static str {
        match self {
            RootCause::TimeScramble => "Time/Clock",
            RootCause::SearchTactic => "Search/Tactic",
            RootCause::EvalPositional => "Eval/Positional",
            RootCause::HumanMode => "HumanMode",
            RootCause::Unverified => "Unverified",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SwingKind {
    EvalDrop,
    HorizonDrop,
    HumanDeviation,
}

impl SwingKind {
    fn label(self) -> &'static str {
        match self {
            SwingKind::EvalDrop => "EVAL_DROP",
            SwingKind::HorizonDrop => "HORIZON_DROP",
            SwingKind::HumanDeviation => "HUMAN_DEV",
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawEvent {
    event: String,
    game_id: Option<String>,
    version: Option<String>,
    our_color: Option<String>,
    white: Option<String>,
    black: Option<String>,
    rated: Option<bool>,
    human_mode: Option<bool>,
    style: Option<String>,
    status: Option<String>,
    winner: Option<String>,
    fullmove: Option<u32>,
    src: Option<String>,
    fen: Option<String>,
    uci: Option<String>,
    best_uci: Option<String>,
    eval_cp: Option<i32>,
    depth: Option<u32>,
    nodes: Option<u64>,
    think_ms: Option<u64>,
    ponder_hit: Option<bool>,
    our_time_ms: Option<u64>,
    effective_tp: Option<i32>,
}

#[derive(Debug, Default, Clone)]
struct PgnMeta {
    game_id: String,
    time_control: String,
    opening: String,
    eco: String,
    termination: String,
    result: String,
}

#[derive(Debug, Default, Clone)]
struct GameSummary {
    version: String,
    our_color: String,
    white: String,
    black: String,
    rated: bool,
    human_mode: bool,
    style: String,
    status: String,
    winner: Option<String>,
    pgn: Option<PgnMeta>,
    engine_moves: u32,
    book_moves: u32,
    ponder_hits: u32,
    ponder_eligible: u32,
    low_clock_moves: u32,
    total_depth: u64,
    total_think_ms: u64,
    total_nodes: u64,
}

impl GameSummary {
    fn outcome_for_us(&self) -> Option<&'static str> {
        let win = self.winner.as_deref();
        if let Some(w) = win {
            if w.eq_ignore_ascii_case(&self.our_color) {
                return Some("W");
            }
            if w.eq_ignore_ascii_case("white") || w.eq_ignore_ascii_case("black") {
                return Some("L");
            }
        }
        if self.status == "draw" || self.status == "stalemate" {
            return Some("D");
        }
        if let Some(pgn) = &self.pgn {
            return match (pgn.result.as_str(), self.our_color.as_str()) {
                ("1-0", "White") | ("0-1", "Black") => Some("W"),
                ("0-1", "White") | ("1-0", "Black") => Some("L"),
                ("1/2-1/2", _) => Some("D"),
                _ => None,
            };
        }
        None
    }

    fn time_control(&self) -> &str {
        self.pgn
            .as_ref()
            .map(|p| p.time_control.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("unknown")
    }
}

#[derive(Debug, Clone)]
struct SfEval {
    best_uci: String,
    score_cp: Option<i32>,
    mate: Option<i32>,
}

impl SfEval {
    fn display_score(&self) -> String {
        if let Some(m) = self.mate {
            format!("mate {m}")
        } else if let Some(cp) = self.score_cp {
            format!("{cp:+} cp")
        } else {
            "?".to_string()
        }
    }

    fn effective_cp(&self) -> i32 {
        if let Some(m) = self.mate {
            if m > 0 {
                10_000 - m
            } else {
                -10_000 - m
            }
        } else {
            self.score_cp.unwrap_or(0)
        }
    }
}

#[derive(Debug, Clone)]
struct SwingEvent {
    game_id: String,
    version: String,
    time_control: String,
    phase: GamePhase,
    fullmove: u32,
    fen: String,
    uci: String,
    best_uci: Option<String>,
    prev_cp: i32,
    cur_cp: i32,
    drop_cp: i32,
    depth: Option<u32>,
    think_ms: Option<u64>,
    our_time_ms: Option<u64>,
    kind: SwingKind,
    sf: Option<SfEval>,
    cause: RootCause,
}

#[derive(Debug)]
struct Config {
    telemetry_path: String,
    uci_telemetry_path: String,
    engine_log_path: String,
    pgn_path: String,
    sf_path: String,
    sf_top: usize,
    sf_ms: u64,
    min_drop: i32,
    include_uci: bool,
    export_epd: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            telemetry_path: DEFAULT_TELEMETRY.to_string(),
            uci_telemetry_path: DEFAULT_UCI_TELEMETRY.to_string(),
            engine_log_path: DEFAULT_ENGINE_LOG.to_string(),
            pgn_path: DEFAULT_PGN.to_string(),
            sf_path: DEFAULT_SF.to_string(),
            sf_top: 10,
            sf_ms: 400,
            min_drop: 90,
            include_uci: false,
            export_epd: None,
        }
    }
}

#[derive(Debug, Default)]
struct Wdl {
    wins: u32,
    draws: u32,
    losses: u32,
    unknown: u32,
}

impl Wdl {
    fn record(&mut self, outcome: Option<&str>) {
        match outcome {
            Some("W") => self.wins += 1,
            Some("D") => self.draws += 1,
            Some("L") => self.losses += 1,
            _ => self.unknown += 1,
        }
    }

    fn total_decided(&self) -> u32 {
        self.wins + self.draws + self.losses
    }

    fn score_pct(&self) -> f64 {
        let tot = self.total_decided();
        if tot == 0 {
            return 0.0;
        }
        ((self.wins as f64) + 0.5 * (self.draws as f64)) * 100.0 / (tot as f64)
    }
}

fn parse_args(args: &[String]) -> Result<Option<Config>, String> {
    let mut cfg = Config::default();
    let mut i = 0;
    if args.first().map(|s| s.as_str()) == Some("analyze") {
        i = 1;
    }
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_usage();
                return Ok(None);
            }
            "--telemetry" => {
                i += 1;
                cfg.telemetry_path = args.get(i).ok_or("--telemetry requires a path")?.clone();
            }
            "--uci-telemetry" => {
                i += 1;
                cfg.uci_telemetry_path = args
                    .get(i)
                    .ok_or("--uci-telemetry requires a path")?
                    .clone();
            }
            "--engine-log" => {
                i += 1;
                cfg.engine_log_path = args.get(i).ok_or("--engine-log requires a path")?.clone();
            }
            "--include-uci" => {
                cfg.include_uci = true;
            }
            "--pgn" => {
                i += 1;
                cfg.pgn_path = args.get(i).ok_or("--pgn requires a path")?.clone();
            }
            "--sf" => {
                i += 1;
                cfg.sf_path = args.get(i).ok_or("--sf requires a path")?.clone();
            }
            "--sf-top" => {
                i += 1;
                cfg.sf_top = args
                    .get(i)
                    .ok_or("--sf-top requires a number")?
                    .parse()
                    .map_err(|_| "invalid --sf-top number")?;
            }
            "--sf-ms" => {
                i += 1;
                cfg.sf_ms = args
                    .get(i)
                    .ok_or("--sf-ms requires a number")?
                    .parse()
                    .map_err(|_| "invalid --sf-ms number")?;
            }
            "--min-drop" => {
                i += 1;
                cfg.min_drop = args
                    .get(i)
                    .ok_or("--min-drop requires a number")?
                    .parse()
                    .map_err(|_| "invalid --min-drop number")?;
            }
            "--export-epd" => {
                i += 1;
                cfg.export_epd = Some(args.get(i).ok_or("--export-epd requires a path")?.clone());
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    Ok(Some(cfg))
}

fn print_usage() {
    println!(
        "shamata_trainer — Correlate Shamata telemetry, Lichess PGNs, and Stockfish\n\n\
         USAGE:\n  shamata_trainer [analyze] [OPTIONS]\n\n\
         OPTIONS:\n  \
         --telemetry <path>      Lichess telemetry JSONL (default: {DEFAULT_TELEMETRY})\n  \
         --uci-telemetry <path>  Local UCI telemetry JSONL (default: {DEFAULT_UCI_TELEMETRY})\n  \
         --engine-log <path>     Lichess bot engine output log (default: {DEFAULT_ENGINE_LOG})\n  \
         --include-uci           Include local UCI swings in Top Critical Swings & SF/EPD\n  \
         --pgn <path>            Lichess PGN archive (default: {DEFAULT_PGN})\n  \
         --sf <path>          Stockfish binary (default: {DEFAULT_SF})\n  \
         --sf-top <N>         Check top N swings with Stockfish (default: 10, 0 disables)\n  \
         --sf-ms <ms>         Stockfish movetime per position in ms (default: 400)\n  \
         --min-drop <cp>      Minimum eval drop in cp to flag (default: 90)\n  \
         --export-epd <path>  Export flagged positions to an EPD file\n  \
         -h, --help           Show this help"
    );
}

fn classify_phase(fen: &str, fullmove: u32) -> GamePhase {
    let board = fen.split_whitespace().next().unwrap_or("");
    let mut non_pawn_material = 0u32;
    for ch in board.chars() {
        non_pawn_material += match ch {
            'N' | 'n' | 'B' | 'b' => 3,
            'R' | 'r' => 5,
            'Q' | 'q' => 9,
            _ => 0,
        };
    }
    if non_pawn_material <= 24 {
        GamePhase::Endgame
    } else if fullmove <= 10 && non_pawn_material >= 48 {
        GamePhase::Opening
    } else {
        GamePhase::Middlegame
    }
}

fn extract_tag_value(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') {
        return None;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let space = inner.find(' ')?;
    let key = &inner[..space];
    let rest = inner[space + 1..].trim();
    let val = rest.strip_prefix('"')?.strip_suffix('"')?;
    Some((key, val))
}

fn parse_pgn_metadata(path: &Path) -> HashMap<String, PgnMeta> {
    let mut map = HashMap::new();
    let Ok(file) = File::open(path) else {
        return map;
    };
    let reader = BufReader::new(file);
    let mut cur = PgnMeta::default();

    let flush = |meta: &mut PgnMeta, map: &mut HashMap<String, PgnMeta>| {
        if !meta.game_id.is_empty() {
            map.insert(meta.game_id.clone(), meta.clone());
        }
        *meta = PgnMeta::default();
    };

    for line in reader.lines().map_while(Result::ok) {
        if let Some((key, val)) = extract_tag_value(&line) {
            if key == "Event" && !cur.game_id.is_empty() {
                flush(&mut cur, &mut map);
            }
            match key {
                "GameId" => cur.game_id = val.to_string(),
                "Site" if cur.game_id.is_empty() => {
                    if let Some(id) = val.rsplit('/').next() {
                        if !id.is_empty() {
                            cur.game_id = id.to_string();
                        }
                    }
                }
                "TimeControl" => cur.time_control = val.to_string(),
                "Opening" => cur.opening = val.to_string(),
                "ECO" => cur.eco = val.to_string(),
                "Termination" => cur.termination = val.to_string(),
                "Result" => cur.result = val.to_string(),
                _ => {}
            }
        }
    }
    flush(&mut cur, &mut map);
    map
}

fn parse_sf_uci_output(lines: &[String]) -> Option<SfEval> {
    let mut score_cp = None;
    let mut mate = None;
    let mut best_uci = None;

    for line in lines {
        if line.starts_with("info ") && line.contains(" score ") {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            for w in tokens.windows(3) {
                if w[0] == "score" && w[1] == "cp" {
                    if let Ok(v) = w[2].parse::<i32>() {
                        score_cp = Some(v);
                        mate = None;
                    }
                } else if w[0] == "score" && w[1] == "mate" {
                    if let Ok(v) = w[2].parse::<i32>() {
                        mate = Some(v);
                        score_cp = None;
                    }
                }
            }
        } else if let Some(rest) = line.strip_prefix("bestmove ") {
            if let Some(mv) = rest.split_whitespace().next() {
                best_uci = Some(mv.to_string());
            }
        }
    }

    best_uci.map(|bm| SfEval {
        best_uci: bm,
        score_cp,
        mate,
    })
}

struct StockfishSession {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
}

impl StockfishSession {
    fn spawn(path: &Path) -> Result<Self, String> {
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to spawn Stockfish: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("no stdin on Stockfish")?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or("no stdout on Stockfish")?);

        writeln!(stdin, "uci").map_err(|e| e.to_string())?;
        writeln!(stdin, "isready").map_err(|e| e.to_string())?;
        stdin.flush().map_err(|e| e.to_string())?;

        let mut line = String::new();
        loop {
            line.clear();
            let n = stdout.read_line(&mut line).map_err(|e| e.to_string())?;
            if n == 0 || line.trim() == "readyok" {
                break;
            }
        }
        Ok(Self {
            child,
            stdin,
            stdout,
        })
    }

    fn evaluate_fen(&mut self, fen: &str, movetime_ms: u64) -> Option<SfEval> {
        writeln!(self.stdin, "ucinewgame").ok()?;
        writeln!(self.stdin, "position fen {fen}").ok()?;
        writeln!(self.stdin, "go movetime {movetime_ms}").ok()?;
        self.stdin.flush().ok()?;

        let mut lines = Vec::new();
        let mut line = String::new();
        loop {
            line.clear();
            let n = self.stdout.read_line(&mut line).ok()?;
            if n == 0 {
                break;
            }
            let trimmed = line.trim().to_string();
            let is_done = trimmed.starts_with("bestmove ");
            lines.push(trimmed);
            if is_done {
                break;
            }
        }
        parse_sf_uci_output(&lines)
    }
}

impl Drop for StockfishSession {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, "quit");
        let _ = self.stdin.flush();
        let _ = self.child.wait();
    }
}

fn classify_root_cause(ev: &SwingEvent) -> RootCause {
    let forced_one_legal = ev.depth.is_some_and(|d| d <= 1) && ev.think_ms.is_some_and(|t| t == 0);
    if !forced_one_legal
        && (ev.our_time_ms.is_some_and(|t| t > 0 && t < 10_000)
            || (ev.our_time_ms.is_some_and(|t| t > 0) && ev.think_ms.is_some_and(|t| t < 150)))
    {
        return RootCause::TimeScramble;
    }
    if ev.kind == SwingKind::HumanDeviation {
        return RootCause::HumanMode;
    }
    if let Some(sf) = &ev.sf {
        let sf_cp = sf.effective_cp();
        let diff = (sf_cp - ev.cur_cp).abs();
        let same_move = sf.best_uci == ev.uci;
        if !same_move && (ev.depth.unwrap_or(0) < 14 || diff >= 150) {
            return RootCause::SearchTactic;
        }
        if ev.depth.unwrap_or(0) >= 14 && diff >= 80 {
            return RootCause::EvalPositional;
        }
    }
    RootCause::Unverified
}

#[derive(Debug, Default)]
struct EngineLogSummary {
    games_logged: usize,
    warnings_or_errors: usize,
    game_modes: HashMap<String, String>,
    game_colors: HashMap<String, String>,
    game_outcomes: HashMap<String, (String, Option<String>)>,
}

fn parse_engine_log_lines<I: Iterator<Item = String>>(lines: I) -> EngineLogSummary {
    let mut summary = EngineLogSummary::default();
    let mut seen_games = std::collections::HashSet::new();

    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("[warn]")
            || lower.contains("[error]")
            || lower.contains("timeout")
            || lower.contains("panic")
        {
            summary.warnings_or_errors += 1;
        }

        if let Some(rest) = trimmed.strip_prefix("[GAME ") {
            if let Some((gid, msg)) = rest.split_once(']') {
                let gid = gid.trim().to_string();
                seen_games.insert(gid.clone());
                let msg = msg.trim();

                if let Some(idx) = msg.find("Playing as ") {
                    let after = &msg[idx + "Playing as ".len()..];
                    let color = after
                        .split(|c: char| c == '|' || c.is_whitespace())
                        .next()
                        .unwrap_or("");
                    if !color.is_empty() {
                        summary.game_colors.insert(gid.clone(), color.to_string());
                    }
                }
                if let Some(idx) = msg.find("Mode: ") {
                    let mode = msg[idx + "Mode: ".len()..].trim();
                    if !mode.is_empty() {
                        summary.game_modes.insert(gid.clone(), mode.to_string());
                    }
                }
                if let Some(idx) = msg.find("status: ") {
                    let after = &msg[idx + "status: ".len()..];
                    let status = after.split_whitespace().next().unwrap_or("").to_string();
                    let winner = after.find("(winner: ").and_then(|w_idx| {
                        let w_rest = &after[w_idx + "(winner: ".len()..];
                        w_rest.split(')').next().map(|s| s.trim().to_string())
                    });
                    if !status.is_empty() {
                        summary.game_outcomes.insert(gid, (status, winner));
                    }
                }
            }
        }
    }

    summary.games_logged = seen_games.len();
    summary
}

fn parse_engine_log(path: &Path) -> Option<EngineLogSummary> {
    let file = File::open(path).ok()?;
    let reader = BufReader::new(file);
    Some(parse_engine_log_lines(reader.lines().map_while(Result::ok)))
}

#[derive(Debug, Default)]
struct UciTelemetrySummary {
    sessions: usize,
    moves: u64,
    malformed_lines: usize,
    total_depth: u64,
    total_think_ms: u64,
    total_nodes: u64,
    drops_by_phase: [usize; 3],
}

fn analyze_uci_telemetry_lines<I: Iterator<Item = String>>(
    lines: I,
    min_drop: i32,
    collect_swings: bool,
) -> (UciTelemetrySummary, Vec<SwingEvent>) {
    let mut summary = UciTelemetrySummary::default();
    let mut seen_gids = std::collections::HashSet::new();
    let mut prev_eval: HashMap<String, i32> = HashMap::new();
    let mut prev_fullmove: HashMap<String, u32> = HashMap::new();
    let mut swings = Vec::new();

    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(ev) = serde_json::from_str::<RawEvent>(trimmed) else {
            summary.malformed_lines += 1;
            continue;
        };
        if ev.event != "move" {
            continue;
        }
        let gid = ev
            .game_id
            .clone()
            .unwrap_or_else(|| "uci-unknown".to_string());
        if seen_gids.insert(gid.clone()) {
            summary.sessions += 1;
        }
        summary.moves += 1;
        if let Some(d) = ev.depth {
            summary.total_depth += d as u64;
        }
        if let Some(t) = ev.think_ms {
            summary.total_think_ms += t;
        }
        if let Some(n) = ev.nodes {
            summary.total_nodes += n;
        }

        let fullmove = ev.fullmove.unwrap_or(0);
        if fullmove > 0 {
            if let Some(&pf) = prev_fullmove.get(&gid) {
                if fullmove < pf {
                    prev_eval.remove(&gid);
                    summary.sessions += 1;
                }
            }
            prev_fullmove.insert(gid.clone(), fullmove);
        }
        let fen = ev.fen.clone().unwrap_or_default();
        let phase = classify_phase(&fen, fullmove);
        let phase_idx = match phase {
            GamePhase::Opening => 0,
            GamePhase::Middlegame => 1,
            GamePhase::Endgame => 2,
        };

        if let Some(cur_cp) = ev.eval_cp {
            if let Some(&p_cp) = prev_eval.get(&gid) {
                let drop = p_cp - cur_cp;
                if drop >= min_drop && p_cp > -600 {
                    summary.drops_by_phase[phase_idx] += 1;
                    if collect_swings {
                        swings.push(SwingEvent {
                            game_id: gid.clone(),
                            version: ev.version.unwrap_or_else(|| "local-uci".to_string()),
                            time_control: "local-uci".to_string(),
                            phase,
                            fullmove,
                            fen,
                            uci: ev.uci.unwrap_or_default(),
                            best_uci: ev.best_uci,
                            prev_cp: p_cp,
                            cur_cp,
                            drop_cp: drop,
                            depth: ev.depth,
                            think_ms: ev.think_ms,
                            our_time_ms: None,
                            kind: SwingKind::EvalDrop,
                            sf: None,
                            cause: RootCause::Unverified,
                        });
                    }
                }
            }
            prev_eval.insert(gid, cur_cp);
        }
    }

    (summary, swings)
}

fn analyze_uci_telemetry(
    path: &Path,
    min_drop: i32,
    collect_swings: bool,
) -> Option<(UciTelemetrySummary, Vec<SwingEvent>)> {
    let file = File::open(path).ok()?;
    let reader = BufReader::new(file);
    Some(analyze_uci_telemetry_lines(
        reader.lines().map_while(Result::ok),
        min_drop,
        collect_swings,
    ))
}

fn analyze(cfg: &Config) -> Result<(), String> {
    let pgn_map = parse_pgn_metadata(Path::new(&cfg.pgn_path));
    let engine_log = parse_engine_log(Path::new(&cfg.engine_log_path));
    let file = File::open(&cfg.telemetry_path)
        .map_err(|e| format!("cannot open telemetry '{}': {e}", cfg.telemetry_path))?;
    let reader = BufReader::new(file);

    let mut games: HashMap<String, GameSummary> = HashMap::new();
    let mut game_order: Vec<String> = Vec::new();
    let mut prev_eval: HashMap<String, i32> = HashMap::new();
    let mut swings: Vec<SwingEvent> = Vec::new();
    let mut malformed_lines = 0usize;

    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(ev) = serde_json::from_str::<RawEvent>(trimmed) else {
            malformed_lines += 1;
            continue;
        };
        let Some(gid) = ev.game_id.clone() else {
            continue;
        };

        let entry = games.entry(gid.clone()).or_insert_with(|| {
            game_order.push(gid.clone());
            GameSummary {
                pgn: pgn_map.get(&gid).cloned(),
                ..Default::default()
            }
        });

        match ev.event.as_str() {
            "game_start" => {
                entry.version = ev.version.unwrap_or_else(|| "unknown".to_string());
                entry.our_color = ev.our_color.unwrap_or_else(|| "unknown".to_string());
                entry.white = ev.white.unwrap_or_default();
                entry.black = ev.black.unwrap_or_default();
                entry.rated = ev.rated.unwrap_or(false);
                entry.human_mode = ev.human_mode.unwrap_or(false);
                entry.style = ev.style.unwrap_or_else(|| "unknown".to_string());
            }
            "game_end" => {
                entry.status = ev.status.unwrap_or_default();
                entry.winner = ev.winner;
            }
            "move" => {
                if ev.src.as_deref() == Some("Book") {
                    entry.book_moves += 1;
                    continue;
                }
                entry.engine_moves += 1;
                if let Some(d) = ev.depth {
                    entry.total_depth += d as u64;
                }
                if let Some(t) = ev.think_ms {
                    entry.total_think_ms += t;
                }
                if let Some(n) = ev.nodes {
                    entry.total_nodes += n;
                }
                if let Some(hit) = ev.ponder_hit {
                    entry.ponder_eligible += 1;
                    if hit {
                        entry.ponder_hits += 1;
                    }
                }
                if ev.our_time_ms.is_some_and(|t| t < 10_000) {
                    entry.low_clock_moves += 1;
                }

                let fullmove = ev.fullmove.unwrap_or(0);
                let fen = ev.fen.clone().unwrap_or_default();
                let uci = ev.uci.clone().unwrap_or_default();
                let phase = classify_phase(&fen, fullmove);

                if let Some(cur_cp) = ev.eval_cp {
                    if let Some(&p_cp) = prev_eval.get(&gid) {
                        let drop = p_cp - cur_cp;
                        let is_horizon = p_cp.abs() <= 25 && cur_cp <= -120;
                        let is_drop = drop >= cfg.min_drop && p_cp > -600;
                        let is_human_dev =
                            entry.human_mode && ev.best_uci.as_deref().is_some_and(|b| b != uci);

                        let kind = if is_horizon {
                            Some(SwingKind::HorizonDrop)
                        } else if is_drop {
                            Some(SwingKind::EvalDrop)
                        } else if is_human_dev && ev.effective_tp.unwrap_or(0).abs() >= 40 {
                            Some(SwingKind::HumanDeviation)
                        } else {
                            None
                        };

                        if let Some(k) = kind {
                            swings.push(SwingEvent {
                                game_id: gid.clone(),
                                version: entry.version.clone(),
                                time_control: entry.time_control().to_string(),
                                phase,
                                fullmove,
                                fen,
                                uci,
                                best_uci: ev.best_uci.clone(),
                                prev_cp: p_cp,
                                cur_cp,
                                drop_cp: drop,
                                depth: ev.depth,
                                think_ms: ev.think_ms,
                                our_time_ms: ev.our_time_ms,
                                kind: k,
                                sf: None,
                                cause: RootCause::Unverified,
                            });
                        }
                    }
                    prev_eval.insert(gid, cur_cp);
                }
            }
            _ => {}
        }
    }

    if let Some(ref log) = engine_log {
        for gid in &game_order {
            if let Some(entry) = games.get_mut(gid) {
                if (entry.our_color.is_empty() || entry.our_color == "unknown")
                    && log.game_colors.contains_key(gid)
                {
                    entry.our_color = log.game_colors[gid].clone();
                }
                if entry.status.is_empty() {
                    if let Some((status, winner)) = log.game_outcomes.get(gid) {
                        entry.status = status.clone();
                        if entry.winner.is_none() {
                            entry.winner = winner.clone();
                        }
                    }
                }
            }
        }
    }

    let uci_summary = analyze_uci_telemetry(
        Path::new(&cfg.uci_telemetry_path),
        cfg.min_drop,
        cfg.include_uci,
    );
    if let Some((_, ref uci_swings)) = uci_summary {
        if cfg.include_uci {
            swings.extend(uci_swings.iter().cloned());
        }
    }

    // Sort swings by severity (largest drop first)
    swings.sort_by_key(|a| std::cmp::Reverse(a.drop_cp));

    // Optional Stockfish verification on top N swings
    if cfg.sf_top > 0 && !swings.is_empty() && Path::new(&cfg.sf_path).exists() {
        match StockfishSession::spawn(Path::new(&cfg.sf_path)) {
            Ok(mut sf) => {
                for sw in swings.iter_mut().take(cfg.sf_top) {
                    if !sw.fen.is_empty() {
                        sw.sf = sf.evaluate_fen(&sw.fen, cfg.sf_ms);
                    }
                    sw.cause = classify_root_cause(sw);
                }
            }
            Err(e) => eprintln!("[WARN] Stockfish skipped: {e}"),
        }
    }
    for sw in &mut swings {
        if sw.cause == RootCause::Unverified {
            sw.cause = classify_root_cause(sw);
        }
    }

    print_report(
        &games,
        &game_order,
        &swings,
        malformed_lines,
        engine_log.as_ref(),
        uci_summary.as_ref().map(|(s, _)| s),
        cfg.include_uci,
    );

    if let Some(epd_path) = &cfg.export_epd {
        export_epd(Path::new(epd_path), &swings, cfg.sf_top.max(10))?;
        println!("\nExported top swings to EPD: {epd_path}");
    }
    Ok(())
}

fn print_report(
    games: &HashMap<String, GameSummary>,
    game_order: &[String],
    swings: &[SwingEvent],
    malformed_lines: usize,
    engine_log: Option<&EngineLogSummary>,
    uci_summary: Option<&UciTelemetrySummary>,
    include_uci: bool,
) {
    let mut by_version: HashMap<String, Wdl> = HashMap::new();
    let mut by_tc: HashMap<String, Wdl> = HashMap::new();
    let mut by_color: HashMap<String, Wdl> = HashMap::new();
    let mut total_wdl = Wdl::default();

    let mut sum_moves = 0u64;
    let mut sum_depth = 0u64;
    let mut sum_think = 0u64;
    let mut sum_nodes = 0u64;
    let mut sum_ponder_hits = 0u64;
    let mut sum_ponder_elig = 0u64;
    let mut sum_low_clock = 0u64;

    for gid in game_order {
        let g = &games[gid];
        let out = g.outcome_for_us();
        total_wdl.record(out);
        let ver = if g.version.is_empty() {
            "unknown"
        } else {
            &g.version
        };
        by_version.entry(ver.to_string()).or_default().record(out);
        by_tc
            .entry(g.time_control().to_string())
            .or_default()
            .record(out);
        let col = if g.our_color.is_empty() {
            "unknown"
        } else {
            &g.our_color
        };
        by_color.entry(col.to_string()).or_default().record(out);

        sum_moves += g.engine_moves as u64;
        sum_depth += g.total_depth;
        sum_think += g.total_think_ms;
        sum_nodes += g.total_nodes;
        sum_ponder_hits += g.ponder_hits as u64;
        sum_ponder_elig += g.ponder_eligible as u64;
        sum_low_clock += g.low_clock_moves as u64;
    }

    println!("=== SHAMATA TRAINER REPORT ===");
    println!(
        "Games: {} | W/D/L: {}/{}/{} ({:.1}% score, {} undecided) | Malformed JSONL lines: {}",
        game_order.len(),
        total_wdl.wins,
        total_wdl.draws,
        total_wdl.losses,
        total_wdl.score_pct(),
        total_wdl.unknown,
        malformed_lines
    );

    if sum_moves > 0 {
        let avg_depth = sum_depth as f64 / sum_moves as f64;
        let avg_think = sum_think as f64 / sum_moves as f64;
        let avg_nps = (sum_nodes * 1000).checked_div(sum_think).unwrap_or(0);
        let ponder_pct = if sum_ponder_elig > 0 {
            (sum_ponder_hits as f64 * 100.0) / sum_ponder_elig as f64
        } else {
            0.0
        };
        println!(
            "Search Telemetry ({sum_moves} engine moves): avg_depth={avg_depth:.1} | avg_think={avg_think:.0}ms | avg_nps={avg_nps} | ponder_hit={ponder_pct:.1}% ({sum_ponder_hits}/{sum_ponder_elig}) | low_clock(<10s)={sum_low_clock}"
        );
    }

    if let Some(log) = engine_log {
        let mut modes: HashMap<&str, usize> = HashMap::new();
        for m in log.game_modes.values() {
            *modes.entry(m.as_str()).or_insert(0) += 1;
        }
        let mut mode_str: Vec<String> =
            modes.into_iter().map(|(k, v)| format!("{k}={v}")).collect();
        mode_str.sort();
        println!(
            "Engine Output Log: games_logged={} | warnings_or_errors={} | modes=[{}]",
            log.games_logged,
            log.warnings_or_errors,
            mode_str.join(", ")
        );
    }

    if let Some(uci) = uci_summary {
        let avg_d = if uci.moves > 0 {
            uci.total_depth as f64 / uci.moves as f64
        } else {
            0.0
        };
        let avg_t = if uci.moves > 0 {
            uci.total_think_ms as f64 / uci.moves as f64
        } else {
            0.0
        };
        let avg_nps = (uci.total_nodes * 1000)
            .checked_div(uci.total_think_ms)
            .unwrap_or(0);
        println!(
            "Local UCI Telemetry ({} sessions, {} moves, malformed={}): avg_depth={avg_d:.1} | avg_think={avg_t:.0}ms | avg_nps={avg_nps} | drops[O/M/E]={}/{}/{} ({})",
            uci.sessions,
            uci.moves,
            uci.malformed_lines,
            uci.drops_by_phase[0],
            uci.drops_by_phase[1],
            uci.drops_by_phase[2],
            if include_uci { "included in swings" } else { "use --include-uci for swings" }
        );
    }

    println!("\n--- Results by Version ---");
    let mut vers: Vec<_> = by_version.into_iter().collect();
    vers.sort_by(|a, b| a.0.cmp(&b.0));
    for (v, w) in vers {
        println!(
            "  {v:<10} : {}/{}/{} ({:.1}%)",
            w.wins,
            w.draws,
            w.losses,
            w.score_pct()
        );
    }

    println!("\n--- Results by Time Control ---");
    let mut tcs: Vec<_> = by_tc.into_iter().collect();
    tcs.sort_by_key(|a| std::cmp::Reverse(a.1.total_decided()));
    for (tc, w) in tcs {
        println!(
            "  {tc:<12} : {}/{}/{} ({:.1}%)",
            w.wins,
            w.draws,
            w.losses,
            w.score_pct()
        );
    }

    println!("\n--- Results by Color ---");
    for (c, w) in by_color {
        println!(
            "  {c:<10} : {}/{}/{} ({:.1}%)",
            w.wins,
            w.draws,
            w.losses,
            w.score_pct()
        );
    }

    let mut by_phase: HashMap<GamePhase, usize> = HashMap::new();
    let mut by_cause: HashMap<RootCause, usize> = HashMap::new();
    for sw in swings {
        *by_phase.entry(sw.phase).or_insert(0) += 1;
        *by_cause.entry(sw.cause).or_insert(0) += 1;
    }

    println!(
        "\n--- Swing / Blunder Patterns ({} flagged) ---",
        swings.len()
    );
    print!("  By Phase : ");
    for p in [
        GamePhase::Opening,
        GamePhase::Middlegame,
        GamePhase::Endgame,
    ] {
        print!("{}={} ", p.label(), by_phase.get(&p).copied().unwrap_or(0));
    }
    println!();
    print!("  By Cause : ");
    for c in [
        RootCause::SearchTactic,
        RootCause::EvalPositional,
        RootCause::TimeScramble,
        RootCause::HumanMode,
        RootCause::Unverified,
    ] {
        print!("{}={} ", c.label(), by_cause.get(&c).copied().unwrap_or(0));
    }
    println!();

    println!("\n--- Top Critical Swings ---");
    for (idx, sw) in swings.iter().take(15).enumerate() {
        let sf_str = sw
            .sf
            .as_ref()
            .map(|s| format!(" | SF: {} ({})", s.best_uci, s.display_score()))
            .unwrap_or_default();
        let best_diff = sw
            .best_uci
            .as_deref()
            .filter(|b| *b != sw.uci)
            .map(|b| format!(" (engine_best={b})"))
            .unwrap_or_default();
        let clk_str = sw
            .our_time_ms
            .map_or_else(|| "n/a".to_string(), |t| format!("{t}ms"));
        println!(
            "#{:<2} [{} | {}] game={} v{} TC={} m{} ({}) {} -> {} (drop {} cp) d={} {}ms clk={} | {}{}{}",
            idx + 1,
            sw.kind.label(),
            sw.cause.label(),
            sw.game_id,
            sw.version,
            sw.time_control,
            sw.fullmove,
            sw.phase.label(),
            sw.prev_cp,
            sw.cur_cp,
            sw.drop_cp,
            sw.depth.unwrap_or(0),
            sw.think_ms.unwrap_or(0),
            clk_str,
            sw.uci,
            best_diff,
            sf_str
        );
        println!("    fen: {}", sw.fen);
    }
}

fn export_epd(path: &Path, swings: &[SwingEvent], limit: usize) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let mut out = File::create(path).map_err(|e| e.to_string())?;
    for sw in swings.iter().take(limit) {
        let fen_parts: Vec<&str> = sw.fen.split_whitespace().collect();
        let epd_board = if fen_parts.len() >= 4 {
            fen_parts[..4].join(" ")
        } else {
            sw.fen.clone()
        };
        let sf_note = sw
            .sf
            .as_ref()
            .map(|s| format!("sf_best={} {}", s.best_uci, s.display_score()))
            .unwrap_or_else(|| "sf=none".to_string());
        writeln!(
            out,
            "{epd_board} id \"lichess-{}-m{}\"; c0 \"drop={}cp cause={} {}\";",
            sw.game_id,
            sw.fullmove,
            sw.drop_cp,
            sw.cause.label(),
            sf_note
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_args(&args) {
        Ok(Some(cfg)) => {
            if let Err(e) = analyze(&cfg) {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
        }
        Ok(None) => {}
        Err(e) => {
            eprintln!("Argument error: {e}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_phase() {
        let start = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
        assert_eq!(classify_phase(start, 1), GamePhase::Opening);

        let mid = "r2q1rk1/2p1bppp/p1n5/1p2Pb2/8/1PPpBN2/1P3PPP/RB1Q1RK1 w - - 3 16";
        assert_eq!(classify_phase(mid, 16), GamePhase::Middlegame);

        let end = "8/5pk1/6p1/8/3R4/6P1/5P1P/6K1 w - - 0 42";
        assert_eq!(classify_phase(end, 42), GamePhase::Endgame);
    }

    #[test]
    fn test_parse_sf_uci_output() {
        let lines = vec![
            "info depth 14 seldepth 20 score cp -145 nodes 12345 pv e7e5".to_string(),
            "bestmove e7e5 ponder g1f3".to_string(),
        ];
        let ev = parse_sf_uci_output(&lines).expect("should parse bestmove");
        assert_eq!(ev.best_uci, "e7e5");
        assert_eq!(ev.score_cp, Some(-145));
        assert_eq!(ev.mate, None);

        let mate_lines = vec![
            "info depth 18 score mate 3 pv d1h5".to_string(),
            "bestmove d1h5".to_string(),
        ];
        let mev = parse_sf_uci_output(&mate_lines).expect("should parse mate");
        assert_eq!(mev.best_uci, "d1h5");
        assert_eq!(mev.mate, Some(3));
        assert!(mev.effective_cp() > 9000);
    }

    #[test]
    fn test_classify_root_cause() {
        let base = SwingEvent {
            game_id: "g1".to_string(),
            version: "0.19.0".to_string(),
            time_control: "180+2".to_string(),
            phase: GamePhase::Middlegame,
            fullmove: 20,
            fen: String::new(),
            uci: "a2a3".to_string(),
            best_uci: Some("a2a3".to_string()),
            prev_cp: 40,
            cur_cp: -120,
            drop_cp: 160,
            depth: Some(16),
            think_ms: Some(1200),
            our_time_ms: Some(60_000),
            kind: SwingKind::EvalDrop,
            sf: Some(SfEval {
                best_uci: "d1h5".to_string(),
                score_cp: Some(120),
                mate: None,
            }),
            cause: RootCause::Unverified,
        };
        assert_eq!(classify_root_cause(&base), RootCause::SearchTactic);

        let mut time_sw = base.clone();
        time_sw.our_time_ms = Some(4000);
        assert_eq!(classify_root_cause(&time_sw), RootCause::TimeScramble);

        let mut eval_sw = base.clone();
        eval_sw.sf = Some(SfEval {
            best_uci: "a2a3".to_string(),
            score_cp: Some(-220),
            mate: None,
        });
        assert_eq!(classify_root_cause(&eval_sw), RootCause::EvalPositional);

        // clk=0ms or unknown (None) with fast think should not be misclassified as Time/Clock.
        let mut no_clk_sw = base.clone();
        no_clk_sw.our_time_ms = None;
        no_clk_sw.think_ms = Some(80);
        assert_eq!(classify_root_cause(&no_clk_sw), RootCause::SearchTactic);

        let mut zero_clk_sw = base.clone();
        zero_clk_sw.our_time_ms = Some(0);
        zero_clk_sw.think_ms = Some(80);
        assert_eq!(classify_root_cause(&zero_clk_sw), RootCause::SearchTactic);

        // Forced 1-legal-move responses (d <= 1, 0ms) should not be flagged as Time/Clock,
        // even when remaining clock is below 10s.
        let mut forced_sw = base;
        forced_sw.depth = Some(1);
        forced_sw.think_ms = Some(0);
        forced_sw.our_time_ms = Some(116_000);
        assert_eq!(classify_root_cause(&forced_sw), RootCause::SearchTactic);

        forced_sw.our_time_ms = Some(4_000);
        assert_eq!(classify_root_cause(&forced_sw), RootCause::SearchTactic);
    }

    #[test]
    fn test_parse_engine_log_lines() {
        let lines = vec![
            "[GAME 2Tz9p1P2] Rated | White: BOT ExcellBot (2417) vs Black: BOT ShamataBot (2456) | Playing as Black | Mode: Objective".to_string(),
            "[GAME 2Tz9p1P2] Finished — status: mate (winner: white)".to_string(),
            "[WARN] transient timeout".to_string(),
        ];
        let summary = parse_engine_log_lines(lines.into_iter());
        assert_eq!(summary.games_logged, 1);
        assert_eq!(summary.warnings_or_errors, 1);
        assert_eq!(
            summary.game_colors.get("2Tz9p1P2").map(String::as_str),
            Some("Black")
        );
        assert_eq!(
            summary.game_modes.get("2Tz9p1P2").map(String::as_str),
            Some("Objective")
        );
        assert_eq!(
            summary.game_outcomes.get("2Tz9p1P2"),
            Some(&("mate".to_string(), Some("white".to_string())))
        );
    }

    #[test]
    fn test_analyze_uci_telemetry_lines() {
        let lines = vec![
            r#"{"event":"move","game_id":"uci-1","fullmove":30,"fen":"8/5pk1/6p1/8/3R4/6P1/5P1P/6K1 w - - 0 30","uci":"d4d7","best_uci":"d4d7","eval_cp":50,"depth":14,"nodes":100000,"think_ms":100}"#.to_string(),
            r#"{"event":"move","game_id":"uci-1","fullmove":31,"fen":"8/5pk1/6p1/8/3R4/6P1/5P1P/6K1 w - - 0 31","uci":"d7a7","best_uci":"d7a7","eval_cp":-120,"depth":14,"nodes":100000,"think_ms":100}"#.to_string(),
            // Session reset: fullmove jumps back to 5 in the same game_id; should not compare eval against -120 or +200->-100 across reset.
            r#"{"event":"move","game_id":"uci-1","fullmove":5,"fen":"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 5","uci":"e2e4","best_uci":"e2e4","eval_cp":-300,"depth":12,"nodes":50000,"think_ms":80}"#.to_string(),
        ];
        let (summary, swings) = analyze_uci_telemetry_lines(lines.into_iter(), 90, true);
        assert_eq!(summary.sessions, 2);
        assert_eq!(summary.moves, 3);
        assert_eq!(summary.drops_by_phase, [0, 0, 1]);
        assert_eq!(swings.len(), 1);
        assert_eq!(swings[0].drop_cp, 170);
        assert_eq!(swings[0].phase, GamePhase::Endgame);
    }
}
