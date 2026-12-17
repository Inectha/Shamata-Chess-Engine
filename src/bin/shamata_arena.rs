//! Shamata Arena: Automated UCI Match Runner, Elo/LOS/SPRT Calculator, and Tactical Suite.
//!
//! Usage:
//!   shamata_arena tactics <engine_path> [movetime_ms] [suite_path]
//!   shamata_arena match <engine_a> <engine_b> [games] [base_ms] [inc_ms] [openings_path]

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use shamata::bitboard::{file_of, rank_of, square_to_uci};
use shamata::board::Board;
use shamata::eval::{evaluate_with_params, EvalParams, StyleWeights};
use shamata::movegen::generate_legal_moves;
use shamata::search::{run_parallel_search, SearchLimits};
use shamata::tt::TranspositionTable;
use shamata::types::{Color, Move, Piece};

struct UciEngine {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    name: String,
}

impl UciEngine {
    fn spawn(
        path: &str,
        hash_mb: usize,
        threads: usize,
        limit_elo: Option<u16>,
        own_book: bool,
    ) -> Result<Self, String> {
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to spawn '{path}': {e}"))?;

        let stdin = child.stdin.take().ok_or("No stdin")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("No stdout")?);
        let mut eng = Self {
            child,
            stdin,
            stdout,
            name: path.to_string(),
        };

        eng.send("uci")?;
        eng.read_uci_header()?;
        eng.send(&format!("setoption name Hash value {hash_mb}"))?;
        eng.send(&format!("setoption name Threads value {threads}"))?;
        if own_book {
            eng.send("setoption name OwnBook value true")?;
            eng.send("setoption name BookFile value books/gm2001.bin")?;
        }
        if let Some(elo) = limit_elo {
            eng.send("setoption name UCI_LimitStrength value true")?;
            eng.send(&format!("setoption name UCI_Elo value {elo}"))?;
        }
        eng.send("isready")?;
        eng.wait_for("readyok")?;
        Ok(eng)
    }

    fn set_option(&mut self, name: &str, value: &str) -> Result<(), String> {
        self.send(&format!("setoption name {name} value {value}"))?;
        self.send("isready")?;
        self.wait_for("readyok")
    }

    fn read_uci_header(&mut self) -> Result<(), String> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .stdout
                .read_line(&mut line)
                .map_err(|e| format!("Read error: {e}"))?;
            if n == 0 {
                return Err("Engine exited unexpectedly during uci handshake".to_string());
            }
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("id name ") {
                self.name = rest.trim().to_string();
            }
            if trimmed == "uciok" {
                return Ok(());
            }
        }
    }

    fn send(&mut self, cmd: &str) -> Result<(), String> {
        writeln!(self.stdin, "{cmd}").map_err(|e| format!("Write error: {e}"))?;
        self.stdin.flush().map_err(|e| format!("Flush error: {e}"))
    }

    fn wait_for(&mut self, token: &str) -> Result<(), String> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .stdout
                .read_line(&mut line)
                .map_err(|e| format!("Read error: {e}"))?;
            if n == 0 {
                return Err(format!(
                    "Engine exited unexpectedly while waiting for '{token}'"
                ));
            }
            if line.trim() == token {
                return Ok(());
            }
        }
    }

    fn new_game(&mut self) -> Result<(), String> {
        self.send("ucinewgame")?;
        self.send("isready")?;
        self.wait_for("readyok")
    }

    fn go_movetime(
        &mut self,
        fen: &str,
        moves: &[String],
        movetime_ms: u64,
    ) -> Result<String, String> {
        self.set_position(fen, moves)?;
        self.send(&format!("go movetime {movetime_ms}"))?;
        self.read_bestmove()
    }

    fn go_clock(
        &mut self,
        fen: &str,
        moves: &[String],
        wtime: u64,
        btime: u64,
        winc: u64,
        binc: u64,
    ) -> Result<String, String> {
        self.set_position(fen, moves)?;
        self.send(&format!(
            "go wtime {wtime} btime {btime} winc {winc} binc {binc}"
        ))?;
        self.read_bestmove()
    }

    fn set_position(&mut self, fen: &str, moves: &[String]) -> Result<(), String> {
        if moves.is_empty() {
            self.send(&format!("position fen {fen}"))
        } else {
            self.send(&format!("position fen {fen} moves {}", moves.join(" ")))
        }
    }

    fn read_bestmove(&mut self) -> Result<String, String> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .stdout
                .read_line(&mut line)
                .map_err(|e| format!("Read error: {e}"))?;
            if n == 0 {
                return Err("Engine closed stdout before bestmove".to_string());
            }
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("bestmove ") {
                if let Some(mv) = rest.split_whitespace().next() {
                    return Ok(mv.to_string());
                }
            }
        }
    }

    fn go_collect(&mut self, fen: &str, go_cmd: &str) -> Result<(String, Vec<UciInfo>), String> {
        self.set_position(fen, &[])?;
        self.send(go_cmd)?;
        let mut infos = Vec::new();
        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .stdout
                .read_line(&mut line)
                .map_err(|e| format!("Read error: {e}"))?;
            if n == 0 {
                return Err("Engine closed stdout before bestmove".to_string());
            }
            let trimmed = line.trim();
            if trimmed.starts_with("info ") {
                if let Some(info) = parse_uci_info(trimmed) {
                    infos.push(info);
                }
            } else if let Some(rest) = trimmed.strip_prefix("bestmove ") {
                if let Some(mv) = rest.split_whitespace().next() {
                    return Ok((mv.to_string(), infos));
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
struct UciInfo {
    depth: u8,
    multipv: usize,
    score_cp: i32,
    pv_move: String,
}

fn parse_uci_info(line: &str) -> Option<UciInfo> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let mut depth: Option<u8> = None;
    let mut multipv: usize = 1;
    let mut score_cp: Option<i32> = None;
    let mut pv_move: Option<String> = None;
    let mut is_bound = false;

    let mut i = 1usize;
    while i < tokens.len() {
        match tokens[i] {
            "depth" if i + 1 < tokens.len() => {
                depth = tokens[i + 1].parse::<u8>().ok();
                i += 2;
            }
            "multipv" if i + 1 < tokens.len() => {
                multipv = tokens[i + 1].parse::<usize>().unwrap_or(1).max(1);
                i += 2;
            }
            "score" if i + 2 < tokens.len() => {
                match tokens[i + 1] {
                    "cp" => {
                        score_cp = tokens[i + 2].parse::<i32>().ok();
                    }
                    "mate" => {
                        if let Ok(m) = tokens[i + 2].parse::<i32>() {
                            score_cp = Some(if m > 0 {
                                30000 - m * 10
                            } else {
                                -30000 - m * 10
                            });
                        }
                    }
                    _ => {}
                }
                i += 3;
            }
            "upperbound" | "lowerbound" => {
                is_bound = true;
                i += 1;
            }
            "pv" if i + 1 < tokens.len() => {
                pv_move = Some(tokens[i + 1].to_string());
                break;
            }
            _ => {
                i += 1;
            }
        }
    }

    if is_bound {
        return None;
    }
    Some(UciInfo {
        depth: depth?,
        multipv,
        score_cp: score_cp?,
        pv_move: pv_move?,
    })
}

impl Drop for UciEngine {
    fn drop(&mut self) {
        let _ = self.send("quit");
        let _ = self.child.wait();
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
enum GameResult {
    WhiteWin,
    BlackWin,
    Draw,
}

fn move_to_san(board: &mut Board, mv: Move) -> String {
    if mv.flag() == Move::FLAG_KING_CASTLE {
        let mut s = "O-O".to_string();
        if let Some(undo) = board.make_move(mv) {
            if board.in_check(board.side) {
                let has_legal = !generate_legal_moves(board).is_empty();
                s.push(if has_legal { '+' } else { '#' });
            }
            board.unmake_move(mv, undo);
        }
        return s;
    }
    if mv.flag() == Move::FLAG_QUEEN_CASTLE {
        let mut s = "O-O-O".to_string();
        if let Some(undo) = board.make_move(mv) {
            if board.in_check(board.side) {
                let has_legal = !generate_legal_moves(board).is_empty();
                s.push(if has_legal { '+' } else { '#' });
            }
            board.unmake_move(mv, undo);
        }
        return s;
    }

    let from = mv.from_sq();
    let to = mv.to_sq();
    let piece = board.mailbox[from as usize].map_or(Piece::Pawn, |(_, p)| p);
    let mut san = String::with_capacity(8);

    if piece == Piece::Pawn {
        if mv.is_capture() {
            san.push((b'a' + file_of(from)) as char);
            san.push('x');
        }
        san.push_str(&square_to_uci(to));
        if let Some(promo) = mv.promo_piece() {
            san.push('=');
            san.push(match promo {
                Piece::Queen => 'Q',
                Piece::Rook => 'R',
                Piece::Bishop => 'B',
                Piece::Knight => 'N',
                _ => 'Q',
            });
        }
    } else {
        san.push(match piece {
            Piece::Knight => 'N',
            Piece::Bishop => 'B',
            Piece::Rook => 'R',
            Piece::Queen => 'Q',
            Piece::King => 'K',
            Piece::Pawn => ' ',
        });
        // Check disambiguation against other legal moves of the same piece to the same square
        let legal = generate_legal_moves(board);
        let mut same_file = false;
        let mut same_rank = false;
        let mut ambiguous = false;
        for other in legal {
            if other == mv || other.to_sq() != to {
                continue;
            }
            if board.mailbox[other.from_sq() as usize].map(|(_, p)| p) == Some(piece) {
                ambiguous = true;
                if file_of(other.from_sq()) == file_of(from) {
                    same_file = true;
                }
                if rank_of(other.from_sq()) == rank_of(from) {
                    same_rank = true;
                }
            }
        }
        if ambiguous {
            if !same_file {
                san.push((b'a' + file_of(from)) as char);
            } else if !same_rank {
                san.push((b'1' + rank_of(from)) as char);
            } else {
                san.push((b'a' + file_of(from)) as char);
                san.push((b'1' + rank_of(from)) as char);
            }
        }
        if mv.is_capture() {
            san.push('x');
        }
        san.push_str(&square_to_uci(to));
    }

    if let Some(undo) = board.make_move(mv) {
        if board.in_check(board.side) {
            let has_legal = !generate_legal_moves(board).is_empty();
            san.push(if has_legal { '+' } else { '#' });
        }
        board.unmake_move(mv, undo);
    }
    san
}

fn format_san_movetext(fen: &str, uci_moves: &[String]) -> String {
    let Ok(mut board) = Board::from_fen(fen) else {
        return uci_moves.join(" ");
    };
    let mut out = Vec::with_capacity(uci_moves.len() * 2);
    let mut move_num = board.fullmove.max(1);
    let mut first = true;

    for mv_str in uci_moves {
        let Some(mv) = board.parse_uci_move(mv_str) else {
            break;
        };
        let san = move_to_san(&mut board, mv);
        if board.side == Color::White {
            out.push(format!("{move_num}. {san}"));
        } else {
            if first {
                out.push(format!("{move_num}... {san}"));
            } else {
                out.push(san);
            }
            move_num += 1;
        }
        first = false;
        if board.make_move(mv).is_none() {
            break;
        }
    }
    out.join(" ")
}

fn current_pgn_date() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Civil date from Unix days (Howard Hinnant algorithm)
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}.{m:02}.{d:02}")
}

fn clean_legacy_player_name(raw: &str) -> String {
    if raw.contains("stockfish") {
        if let Some(idx) = raw.find("@ Elo") {
            format!("Stockfish ({})", raw[idx..].trim())
        } else {
            "Stockfish (Elo 2800)".to_string()
        }
    } else if raw.contains("shamata-0.10.0") {
        "Shamata 0.10.0".to_string()
    } else if raw.contains("shamata-0.9.0") {
        "Shamata 0.9.0".to_string()
    } else if raw.contains("shamata.exe") {
        "Shamata".to_string()
    } else {
        raw.to_string()
    }
}

fn fix_pgn_file(path: &str) {
    let Ok(content) = fs::read_to_string(path) else {
        eprintln!("Could not read '{path}'");
        return;
    };
    let today = current_pgn_date();
    let mut fixed = String::with_capacity(content.len() + 4096);
    let mut headers: Vec<String> = Vec::new();
    let mut fen = Board::START_FEN.to_string();
    let mut has_setup = false;
    let mut has_site = false;
    let mut has_date = false;
    let mut converted_games = 0usize;

    let flush_game = |headers: &mut Vec<String>,
                      fen: &mut String,
                      has_setup: &mut bool,
                      has_site: &mut bool,
                      has_date: &mut bool,
                      moveline: &str,
                      fixed: &mut String,
                      converted_games: &mut usize| {
        if headers.is_empty() && moveline.trim().is_empty() {
            return;
        }
        for h in headers.iter() {
            let cleaned = if let Some(w) = extract_quoted_tag(h, "[White ") {
                format!("[White \"{}\"]", clean_legacy_player_name(w))
            } else if let Some(b) = extract_quoted_tag(h, "[Black ") {
                format!("[Black \"{}\"]", clean_legacy_player_name(b))
            } else {
                h.clone()
            };
            fixed.push_str(&cleaned);
            fixed.push('\n');
            if h.starts_with("[Event ") {
                if !*has_site {
                    fixed.push_str("[Site \"Shamata Local Arena\"]\n");
                }
                if !*has_date {
                    fixed.push_str(&format!("[Date \"{today}\"]\n"));
                }
            }
            if h.starts_with("[FEN ") && !*has_setup {
                fixed.push_str("[SetUp \"1\"]\n");
            }
        }
        fixed.push('\n');

        let tokens: Vec<String> = moveline.split_whitespace().map(String::from).collect();
        let mut result_tok = "*".to_string();
        let mut raw_moves: Vec<String> = Vec::new();
        for tok in tokens {
            if tok == "1-0" || tok == "0-1" || tok == "1/2-1/2" || tok == "*" {
                result_tok = tok;
            } else {
                raw_moves.push(tok);
            }
        }
        let is_raw_uci = !raw_moves.is_empty()
            && !raw_moves[0].contains('.')
            && raw_moves[0].len() >= 4
            && raw_moves[0].len() <= 5
            && raw_moves[0].as_bytes()[0].is_ascii_lowercase()
            && raw_moves[0].as_bytes()[1].is_ascii_digit();

        let body = if is_raw_uci {
            format_san_movetext(fen, &raw_moves)
        } else {
            raw_moves.join(" ")
        };
        fixed.push_str(&body);
        if !body.is_empty() {
            fixed.push(' ');
        }
        fixed.push_str(&result_tok);
        fixed.push_str("\n\n");

        headers.clear();
        *fen = Board::START_FEN.to_string();
        *has_setup = false;
        *has_site = false;
        *has_date = false;
        *converted_games += 1;
    };

    let mut movetext = String::new();
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() {
            if !movetext.is_empty() {
                flush_game(
                    &mut headers,
                    &mut fen,
                    &mut has_setup,
                    &mut has_site,
                    &mut has_date,
                    &movetext,
                    &mut fixed,
                    &mut converted_games,
                );
                movetext.clear();
            }
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if !movetext.is_empty() {
                flush_game(
                    &mut headers,
                    &mut fen,
                    &mut has_setup,
                    &mut has_site,
                    &mut has_date,
                    &movetext,
                    &mut fixed,
                    &mut converted_games,
                );
                movetext.clear();
            }
            if let Some(f) = extract_quoted_tag(line, "[FEN ") {
                fen = f.to_string();
            }
            if line.starts_with("[SetUp ") {
                has_setup = true;
            }
            if line.starts_with("[Site ") {
                has_site = true;
            }
            if line.starts_with("[Date ") {
                has_date = true;
            }
            headers.push(line.to_string());
        } else {
            if !movetext.is_empty() {
                movetext.push(' ');
            }
            movetext.push_str(line);
        }
    }
    if !movetext.is_empty() || !headers.is_empty() {
        flush_game(
            &mut headers,
            &mut fen,
            &mut has_setup,
            &mut has_site,
            &mut has_date,
            &movetext,
            &mut fixed,
            &mut converted_games,
        );
    }

    fs::write(path, fixed).expect("failed to write fixed PGN");
    println!("Converted {converted_games} game(s) in '{path}' to standard SAN PGN.");
}

fn play_game(
    white: &mut UciEngine,
    black: &mut UciEngine,
    fen: &str,
    base_ms: u64,
    inc_ms: u64,
) -> Result<(GameResult, String, Vec<String>), String> {
    white.new_game()?;
    black.new_game()?;

    let mut board = Board::from_fen(fen)?;
    let mut moves: Vec<String> = Vec::with_capacity(160);
    let mut wtime = base_ms as i64;
    let mut btime = base_ms as i64;

    for ply in 0..400 {
        let legal = generate_legal_moves(&mut board);
        if legal.is_empty() {
            if board.in_check(board.side) {
                let res = if board.side == Color::White {
                    GameResult::BlackWin
                } else {
                    GameResult::WhiteWin
                };
                return Ok((res, "checkmate".to_string(), moves));
            }
            return Ok((GameResult::Draw, "stalemate".to_string(), moves));
        }

        if board.halfmove >= 100 {
            return Ok((GameResult::Draw, "50-move".to_string(), moves));
        }
        if board.is_insufficient_material() {
            return Ok((GameResult::Draw, "insufficient-material".to_string(), moves));
        }
        // Adjudicate threefold repetition
        if ply >= 6 {
            let count = board.history.iter().filter(|&&h| h == board.hash).count();
            if count >= 3 {
                return Ok((GameResult::Draw, "repetition".to_string(), moves));
            }
        }

        let is_white = board.side == Color::White;
        let engine = if is_white { &mut *white } else { &mut *black };
        let t0 = Instant::now();
        let mv_str = engine.go_clock(
            fen,
            &moves,
            wtime.max(10) as u64,
            btime.max(10) as u64,
            inc_ms,
            inc_ms,
        )?;
        let elapsed = t0.elapsed().as_millis() as i64;

        if is_white {
            wtime = wtime - elapsed + inc_ms as i64;
            if wtime < -500 {
                return Ok((GameResult::BlackWin, "white-timeout".to_string(), moves));
            }
        } else {
            btime = btime - elapsed + inc_ms as i64;
            if btime < -500 {
                return Ok((GameResult::WhiteWin, "black-timeout".to_string(), moves));
            }
        }

        let Some(mv) = board.parse_uci_move(&mv_str) else {
            let res = if is_white {
                GameResult::BlackWin
            } else {
                GameResult::WhiteWin
            };
            return Ok((res, format!("illegal-move({mv_str})"), moves));
        };

        board.make_move(mv).ok_or("Legal move failed make_move")?;
        moves.push(mv_str);
    }

    Ok((GameResult::Draw, "max-plies".to_string(), moves))
}

fn run_tactics(engine_path: &str, movetime_ms: u64, suite_path: &str) {
    let content = fs::read_to_string(suite_path).expect("failed to read tactics file");
    let mut engine =
        UciEngine::spawn(engine_path, 32, 1, None, false).expect("failed to start engine");

    let mut total = 0usize;
    let mut solved = 0usize;
    let start = Instant::now();

    println!("=== Shamata Tactical Suite ({engine_path}, {movetime_ms} ms/pos) ===");
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('|').map(|s| s.trim()).collect();
        if parts.len() < 3 {
            continue;
        }
        let fen = parts[0];
        let expected: Vec<&str> = parts[1].split_whitespace().collect();
        let name = parts[2];

        total += 1;
        engine.new_game().expect("new_game failed");
        let mv = engine
            .go_movetime(fen, &[], movetime_ms)
            .expect("go_movetime failed");
        let ok = expected.contains(&mv.as_str());
        if ok {
            solved += 1;
        }
        println!(
            "[{:4}] {:30} | got {:6} | expected {}",
            if ok { "PASS" } else { "FAIL" },
            name,
            mv,
            parts[1]
        );
    }
    println!(
        "=== Result: {solved}/{total} solved ({:.1}%) in {:.2}s ===",
        if total > 0 {
            (solved as f64 * 100.0) / total as f64
        } else {
            0.0
        },
        start.elapsed().as_secs_f64()
    );
}

fn erf_approx(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * ax);
    let y = 1.0
        - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
            * t
            * (-ax * ax).exp();
    sign * y
}

#[derive(Copy, Clone, Debug)]
struct SprtConfig {
    elo0: f64,
    elo1: f64,
    alpha: f64,
    beta: f64,
}

impl SprtConfig {
    fn bounds(self) -> (f64, f64) {
        let lower = (self.beta / (1.0 - self.alpha)).ln();
        let upper = ((1.0 - self.beta) / self.alpha).ln();
        (lower, upper)
    }
}

fn elo_to_score(elo: f64) -> f64 {
    1.0 / (1.0 + 10.0_f64.powf(-elo / 400.0))
}

fn sprt_llr(wins: u32, draws: u32, losses: u32, elo0: f64, elo1: f64) -> f64 {
    let n = (wins + draws + losses) as f64;
    if n < 2.0 {
        return 0.0;
    }
    let w = wins as f64 / n;
    let d = draws as f64 / n;
    let l = losses as f64 / n;
    let s = w + 0.5 * d;
    let var = (w * (1.0 - s).powi(2) + d * (0.5 - s).powi(2) + l * (0.0 - s).powi(2)).max(1e-6);
    let s0 = elo_to_score(elo0);
    let s1 = elo_to_score(elo1);
    n * ((s - s0).powi(2) - (s - s1).powi(2)) / (2.0 * var)
}

fn format_stats(wins: u32, draws: u32, losses: u32, sprt: Option<SprtConfig>) -> Option<String> {
    let total = (wins + draws + losses) as f64;
    if total == 0.0 {
        return None;
    }
    let score = (wins as f64 + 0.5 * draws as f64) / total;
    let clamped = score.clamp(0.001, 0.999);
    let elo = -400.0 * (1.0 / clamped - 1.0).log10();

    // Standard error & 95% confidence interval
    let w_p = wins as f64 / total;
    let d_p = draws as f64 / total;
    let l_p = losses as f64 / total;
    let var =
        w_p * (1.0 - score).powi(2) + d_p * (0.5 - score).powi(2) + l_p * (0.0 - score).powi(2);
    let se = (var / total).sqrt();
    let elo_lo = -400.0 * (1.0 / (score - 1.96 * se).clamp(0.001, 0.999) - 1.0).log10();
    let elo_hi = -400.0 * (1.0 / (score + 1.96 * se).clamp(0.001, 0.999) - 1.0).log10();
    let err = (elo_hi - elo_lo) / 2.0;

    // Likelihood of Superiority (LOS)
    let wl = (wins + losses) as f64;
    let los = if wl > 0.0 {
        0.5 * (1.0 + erf_approx((wins as f64 - losses as f64) / (2.0 * wl).sqrt())) * 100.0
    } else {
        50.0
    };

    if let Some(cfg) = sprt {
        let llr = sprt_llr(wins, draws, losses, cfg.elo0, cfg.elo1);
        let (lo, hi) = cfg.bounds();
        Some(format!(
            "Score: +{wins} ={draws} -{losses} ({:.1}%) | Elo: {:+.1} +/- {:.1} | LOS: {:.1}% | LLR: {:+.2} [{:.2}, {:.2}]",
            score * 100.0,
            elo,
            err,
            los,
            llr,
            lo,
            hi
        ))
    } else {
        Some(format!(
            "Score: +{wins} ={draws} -{losses} ({:.1}%) | Elo: {:+.1} +/- {:.1} | LOS: {:.1}%",
            score * 100.0,
            elo,
            err,
            los
        ))
    }
}

fn print_stats(wins: u32, draws: u32, losses: u32, sprt: Option<SprtConfig>) {
    if let Some(line) = format_stats(wins, draws, losses, sprt) {
        println!("{line}");
    }
}

#[allow(clippy::too_many_arguments)]
fn run_match(
    engine_a_path: &str,
    engine_b_path: &str,
    num_games: usize,
    base_ms: u64,
    inc_ms: u64,
    openings_path: &str,
    elo_b: Option<u16>,
    threads_a: usize,
    book_a: bool,
    concurrency: usize,
    sprt: Option<SprtConfig>,
    human_a: bool,
    elo_a: Option<u16>,
) {
    let openings: Vec<String> = fs::read_to_string(openings_path)
        .expect("failed to read openings file")
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .collect();
    assert!(!openings.is_empty(), "openings file is empty");

    let workers = concurrency.max(1).min(num_games.max(1));
    let mut wins = 0u32;
    let mut draws = 0u32;
    let mut losses = 0u32;
    let mut pgn_file = File::create("data/last_match.pgn").ok();
    // Keep Texel tuner's data/all_matches.pgn clean of deliberate low-Elo HumanMode mistakes.
    let archive_pgn_path = if human_a || elo_a.is_some() || elo_b.is_some() {
        "data/human_calibration_matches.pgn"
    } else {
        "data/all_matches.pgn"
    };
    let mut all_pgn_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(archive_pgn_path)
        .ok();

    let b_label = match elo_b {
        Some(e) => format!("{engine_b_path} @ Elo {e}"),
        None => engine_b_path.to_string(),
    };
    let a_label = match elo_a {
        Some(e) => format!("{engine_a_path} @ Elo {e}"),
        None => engine_a_path.to_string(),
    };
    if let Some(cfg) = sprt {
        println!(
            "=== Shamata Arena SPRT: A ({a_label}, T={threads_a}, Book={book_a}, Human={human_a}) vs B ({b_label}) | H0={:+.1}, H1={:+.1} | max {num_games} games @ {base_ms}+{inc_ms}ms | C={workers} ===",
            cfg.elo0, cfg.elo1
        );
    } else {
        println!(
            "=== Shamata Arena Match: A ({a_label}, T={threads_a}, Book={book_a}, Human={human_a}) vs B ({b_label}) | {num_games} games @ {base_ms}+{inc_ms}ms | C={workers} ==="
        );
    }

    let next_game = AtomicUsize::new(0);
    let stop_flag = AtomicBool::new(false);
    let (tx, rx) = mpsc::channel::<(usize, GameResult, String, Vec<String>, String, String)>();

    std::thread::scope(|s| {
        for _ in 0..workers {
            let tx = tx.clone();
            let openings = &openings;
            let next_game = &next_game;
            let stop_flag = &stop_flag;
            s.spawn(move || {
                let mut eng_a = UciEngine::spawn(engine_a_path, 64, threads_a, elo_a, book_a)
                    .expect("failed to spawn Engine A");
                if human_a {
                    eng_a
                        .set_option("HumanMode", "true")
                        .expect("failed to set HumanMode=true on Engine A");
                }
                let mut eng_b = UciEngine::spawn(engine_b_path, 64, 1, elo_b, false)
                    .expect("failed to spawn Engine B");
                let a_display = match elo_a {
                    Some(e) => format!("{} (Elo {e})", eng_a.name),
                    None => eng_a.name.clone(),
                };
                let b_display = match elo_b {
                    Some(e) => format!("{} (Elo {e})", eng_b.name),
                    None => eng_b.name.clone(),
                };

                while !stop_flag.load(Ordering::Relaxed) {
                    let g = next_game.fetch_add(1, Ordering::Relaxed);
                    if g >= num_games {
                        break;
                    }
                    let fen = &openings[(g / 2) % openings.len()];
                    let a_is_white = g.is_multiple_of(2);
                    let (res, reason, moves) = if a_is_white {
                        play_game(&mut eng_a, &mut eng_b, fen, base_ms, inc_ms).expect("game error")
                    } else {
                        play_game(&mut eng_b, &mut eng_a, fen, base_ms, inc_ms).expect("game error")
                    };
                    if tx
                        .send((g, res, reason, moves, a_display.clone(), b_display.clone()))
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        drop(tx);

        let mut completed = 0usize;
        let mut sprt_verdict: Option<&'static str> = None;
        for (g, res, reason, moves, a_display, b_display) in rx {
            completed += 1;
            let fen = &openings[(g / 2) % openings.len()];
            let a_is_white = g % 2 == 0;

            let a_outcome = match (res, a_is_white) {
                (GameResult::WhiteWin, true) | (GameResult::BlackWin, false) => {
                    wins += 1;
                    "A wins"
                }
                (GameResult::BlackWin, true) | (GameResult::WhiteWin, false) => {
                    losses += 1;
                    "B wins"
                }
                (GameResult::Draw, _) => {
                    draws += 1;
                    "Draw"
                }
            };

            let pgn_res = match res {
                GameResult::WhiteWin => "1-0",
                GameResult::BlackWin => "0-1",
                GameResult::Draw => "1/2-1/2",
            };
            let white_name = if a_is_white { &a_display } else { &b_display };
            let black_name = if a_is_white { &b_display } else { &a_display };
            let san_movetext = format_san_movetext(fen, &moves);
            let pgn_date = current_pgn_date();
            let tc_str = format!(
                "{:.2}+{:.2}",
                (base_ms as f64) / 1000.0,
                (inc_ms as f64) / 1000.0
            );
            let pgn_block = format!(
                "[Event \"Shamata Arena Match ({a_display} vs {b_display})\"]\n\
                 [Site \"Shamata Local Arena\"]\n\
                 [Date \"{pgn_date}\"]\n\
                 [Round \"{}\"]\n\
                 [White \"{white_name}\"]\n\
                 [Black \"{black_name}\"]\n\
                 [Result \"{pgn_res}\"]\n\
                 [TimeControl \"{tc_str}\"]\n\
                 [SetUp \"1\"]\n\
                 [FEN \"{fen}\"]\n\
                 [Termination \"{reason}\"]\n\
                 [Annotator \"Shamata Arena (Threads={threads_a}, Book={book_a}, Hash=64MB)\"]\n\n\
                 {san_movetext} {pgn_res}\n\n",
                g + 1
            );
            if let Some(ref mut f) = pgn_file {
                let _ = f.write_all(pgn_block.as_bytes());
            }
            if let Some(ref mut f) = all_pgn_file {
                let _ = f.write_all(pgn_block.as_bytes());
            }

            println!(
                "Game {:3}/{num_games} (#{}, {}) -> {:6} ({}, {} plies)",
                completed,
                g + 1,
                if a_is_white { "A=W" } else { "A=B" },
                a_outcome,
                reason,
                moves.len()
            );

            if let Some(cfg) = sprt {
                if completed >= 10 {
                    let llr = sprt_llr(wins, draws, losses, cfg.elo0, cfg.elo1);
                    let (lo, hi) = cfg.bounds();
                    if llr >= hi {
                        sprt_verdict = Some("H1 ACCEPTED (pass)");
                        stop_flag.store(true, Ordering::Relaxed);
                    } else if llr <= lo {
                        sprt_verdict = Some("H0 ACCEPTED (fail)");
                        stop_flag.store(true, Ordering::Relaxed);
                    }
                }
            }

            if completed.is_multiple_of(4) || completed == num_games || sprt_verdict.is_some() {
                print_stats(wins, draws, losses, sprt);
            }
        }

        if let Some(verdict) = sprt_verdict {
            println!("=== SPRT Result: {verdict} after {completed} games ===");
        } else if sprt.is_some() {
            println!("=== SPRT Result: INCONCLUSIVE after {completed} games ===");
        }

        if let Some(stats_line) = format_stats(wins, draws, losses, sprt) {
            let _ = fs::create_dir_all("data/lichess_games");
            if let Ok(mut logf) = OpenOptions::new()
                .create(true)
                .append(true)
                .open("data/lichess_games/arena_matches.log")
            {
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                let verdict_str = sprt_verdict.unwrap_or(if sprt.is_some() {
                    "INCONCLUSIVE"
                } else {
                    "MATCH"
                });
                let _ = writeln!(
                    logf,
                    "[ts={ts}] [{verdict_str}] A({a_label}, Human={human_a}) vs B({b_label}) | {completed}/{num_games} @ {base_ms}+{inc_ms}ms | {stats_line}"
                );
            }
        }
    });
}

fn sigmoid(eval_cp: f64, k: f64) -> f64 {
    1.0 / (1.0 + 10.0_f64.powf(-k * eval_cp / 400.0))
}

fn texel_mse(samples: &[(Board, f64)], params: &EvalParams, k: f64) -> f64 {
    let weights = StyleWeights::default();
    let mut sum = 0.0;
    for (board, target) in samples {
        let ev = evaluate_with_params(board, &weights, params, None);
        let white_ev = if board.side == Color::White { ev } else { -ev } as f64;
        let diff = target - sigmoid(white_ev, k);
        sum += diff * diff;
    }
    sum / samples.len().max(1) as f64
}

fn run_texel_tune(num_games: usize, epochs: usize, openings_path: &str) {
    let openings: Vec<String> = fs::read_to_string(openings_path)
        .expect("failed to read openings file")
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .collect();

    println!(
        "=== Shamata Texel Tuner: Generating quiet positions from {num_games} self-play games ==="
    );
    let start = Instant::now();
    let tt = Arc::new(TranspositionTable::new(16));
    let stop = Arc::new(AtomicBool::new(false));
    let mut samples: Vec<(Board, f64)> = Vec::new();

    for g in 0..num_games {
        let fen = &openings[g % openings.len()];
        let mut board = Board::from_fen(fen).expect("valid FEN");
        let mut game_boards: Vec<Board> = Vec::new();
        let mut outcome = 0.5f64;

        for ply in 0..180 {
            let legal = generate_legal_moves(&mut board);
            if legal.is_empty() {
                if board.in_check(board.side) {
                    outcome = if board.side == Color::White { 0.0 } else { 1.0 };
                } else {
                    outcome = 0.5;
                }
                break;
            }
            if board.halfmove >= 100 || board.is_insufficient_material() || board.is_repetition() {
                outcome = 0.5;
                break;
            }

            let limits = SearchLimits {
                max_depth: 5,
                emit_info: false,
                ..Default::default()
            };
            let res = run_parallel_search(
                &board,
                tt.clone(),
                1,
                StyleWeights::default(),
                limits,
                stop.clone(),
                None,
            );
            let mv = res.best_move;
            if mv == shamata::types::Move::NONE {
                break;
            }

            // Record quiet non-check positions after ply 6
            if ply >= 6 && !board.in_check(board.side) && !mv.is_capture() && !mv.is_promotion() {
                game_boards.push(board.clone());
            }

            // Fast adjudication on decisive material/score lead
            if res.score.abs() > 900 && ply > 20 {
                let white_winning = (res.score > 0) == (board.side == Color::White);
                outcome = if white_winning { 1.0 } else { 0.0 };
                break;
            }

            if board.make_move(mv).is_none() {
                break;
            }
        }

        for b in game_boards {
            samples.push((b, outcome));
        }
    }

    println!(
        "Collected {} quiet positions in {:.2}s. Running {epochs} Texel coordinate-descent epochs...",
        samples.len(),
        start.elapsed().as_secs_f64()
    );
    if samples.is_empty() {
        return;
    }

    let k = 1.13;
    let mut params = EvalParams::default();
    let mut best_err = texel_mse(&samples, &params, k);
    println!("Initial MSE: {:.6}", best_err);

    for epoch in 0..epochs {
        let step = if epoch < epochs / 2 { 4 } else { 2 };
        macro_rules! tune_field {
            ($field:expr, $min:expr, $max:expr) => {{
                let orig = $field;
                let mut improved = false;
                if orig + step <= $max {
                    $field = orig + step;
                    let err = texel_mse(&samples, &params, k);
                    if err < best_err {
                        best_err = err;
                        improved = true;
                    } else {
                        $field = orig;
                    }
                }
                if !improved && orig - step >= $min {
                    $field = orig - step;
                    let err = texel_mse(&samples, &params, k);
                    if err < best_err {
                        best_err = err;
                    } else {
                        $field = orig;
                    }
                }
            }};
        }

        for i in 1..5 {
            tune_field!(params.mg_value[i], 100, 1400);
            tune_field!(params.eg_value[i], 100, 1400);
        }
        tune_field!(params.bishop_pair_mg, 5, 100);
        tune_field!(params.bishop_pair_eg, 5, 120);
        tune_field!(params.doubled_mg, -40, 0);
        tune_field!(params.doubled_eg, -50, 0);
        tune_field!(params.isolated_mg, -40, 0);
        tune_field!(params.isolated_eg, -50, 0);
        tune_field!(params.backward_mg, -40, 0);
        tune_field!(params.backward_eg, -40, 0);
        tune_field!(params.phalanx_mg, 0, 35);
        tune_field!(params.phalanx_eg, 0, 35);
        tune_field!(params.rook_open_mg, 0, 60);
        tune_field!(params.rook_open_eg, 0, 50);
        tune_field!(params.rook_semi_mg, 0, 45);
        tune_field!(params.rook_semi_eg, 0, 40);
        tune_field!(params.rook_7th_mg, 0, 65);
        tune_field!(params.rook_7th_eg, 0, 80);
        tune_field!(params.outpost_mg, 0, 70);
        tune_field!(params.outpost_eg, 0, 60);
        tune_field!(params.king_shield_mg, 0, 40);
        tune_field!(params.king_attack_scale, 40, 200);
        tune_field!(params.tempo, 0, 35);

        println!("Epoch {:2}/{epochs} | MSE: {:.6}", epoch + 1, best_err);
    }

    println!("Tuned EvalParams: {:#?}", params);
}

fn extract_quoted_tag<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    let idx = line.find(tag)?;
    let rest = &line[idx + tag.len()..];
    let q1 = rest.find('"')?;
    let after = &rest[q1 + 1..];
    let q2 = after.find('"')?;
    Some(&after[..q2])
}

fn run_sts(engine_path: &str, movetime_ms: u64, sts_path: &str, max_per_theme: usize) {
    let content = fs::read_to_string(sts_path).expect("failed to read STS EPD file");
    let mut eng =
        UciEngine::spawn(engine_path, 64, 1, None, false).expect("failed to spawn engine");

    let mut theme_stats: BTreeMap<String, (u32, u32, usize)> = BTreeMap::new();
    let mut total_pts = 0u32;
    let mut total_max = 0u32;
    let mut total_pos = 0usize;
    let t0 = Instant::now();

    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let Some(id_str) = extract_quoted_tag(line, "id ") else {
            continue;
        };
        let Some(c8) = extract_quoted_tag(line, "c8 ") else {
            continue;
        };
        let Some(c9) = extract_quoted_tag(line, "c9 ") else {
            continue;
        };

        let theme = id_str
            .split(')')
            .nth(1)
            .unwrap_or(id_str)
            .trim()
            .split('.')
            .next()
            .unwrap_or("Unknown")
            .trim()
            .to_string();

        let entry = theme_stats.entry(theme).or_insert((0, 0, 0));
        if max_per_theme > 0 && entry.2 >= max_per_theme {
            continue;
        }

        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let fen = format!("{} {} {} {} 0 1", parts[0], parts[1], parts[2], parts[3]);
        let scores: Vec<u32> = c8
            .split_whitespace()
            .filter_map(|s| s.parse::<u32>().ok())
            .collect();
        let moves: Vec<&str> = c9.split_whitespace().collect();
        let max_pt = scores.iter().copied().max().unwrap_or(10);

        eng.new_game().expect("new_game failed");
        let got = eng.go_movetime(&fen, &[], movetime_ms).expect("go failed");
        let pts = moves
            .iter()
            .zip(scores.iter())
            .find(|(&m, _)| m == got)
            .map(|(_, &p)| p)
            .unwrap_or(0);

        entry.0 += pts;
        entry.1 += max_pt;
        entry.2 += 1;
        total_pts += pts;
        total_max += max_pt;
        total_pos += 1;
    }

    let pct = if total_max > 0 {
        (total_pts as f64) * 100.0 / (total_max as f64)
    } else {
        0.0
    };
    println!(
        "=== Shamata STS Strategic Radar ({engine_path}, {movetime_ms}ms/pos, {total_pos} positions in {:.1}s) ===",
        t0.elapsed().as_secs_f64()
    );
    for (theme, (pts, max_p, cnt)) in &theme_stats {
        let tpct = (*pts as f64) * 100.0 / (*max_p).max(1) as f64;
        println!(
            "  {:<30} | {:4}/{:4} ({:5.1}%) [{cnt} pos]",
            theme, pts, max_p, tpct
        );
    }
    println!("=== TOTAL STS SCORE: {total_pts}/{total_max} ({pct:.1}%) ===");
}

#[derive(Clone, Debug)]
struct StabilityPos {
    fen: String,
    category: String,
    label: String,
    is_draw_or_equal: bool,
}

#[derive(Clone, Debug, Default)]
struct StabilityReport {
    engine_label: String,
    mean_volatility_cp: f64,
    large_jumps: usize,
    flip_flops: usize,
    equal_draw_bias_cp: f64,
    overall_abs_cp: f64,
    elapsed_s: f64,
}

fn load_stability_suite(suite_path: &str) -> Vec<StabilityPos> {
    let content = fs::read_to_string(suite_path).expect("failed to read stability suite");
    let mut out = Vec::new();
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
        let fen = parts[0].to_string();
        let category = if parts.len() >= 2 && !parts[1].is_empty() {
            parts[1].to_string()
        } else {
            "General".to_string()
        };
        let label = if parts.len() >= 3 && !parts[2].is_empty() {
            parts[2].to_string()
        } else {
            category.clone()
        };
        let cat_lower = category.to_lowercase();
        let lbl_lower = label.to_lowercase();
        let is_draw_or_equal = [
            "equal",
            "draw",
            "ocb",
            "philidor",
            "lucena",
            "fortress",
            "endgame",
            "k+r+b",
            "k+t+l",
            "rook_1wing",
        ]
        .iter()
        .any(|kw| cat_lower.contains(kw) || lbl_lower.contains(kw));
        out.push(StabilityPos {
            fen,
            category,
            label,
            is_draw_or_equal,
        });
    }
    out
}

fn eval_stability_engine(
    engine_path: &str,
    max_depth: u8,
    positions: &[StabilityPos],
) -> StabilityReport {
    let mut eng =
        UciEngine::spawn(engine_path, 64, 1, None, false).expect("failed to spawn engine");
    eng.set_option("MultiPV", "3")
        .expect("failed to set MultiPV 3");

    let t0 = Instant::now();
    let mut total_delta = 0.0f64;
    let mut delta_count = 0usize;
    let mut large_jumps = 0usize;
    let mut flip_flops = 0usize;
    let mut equal_abs_sum = 0.0f64;
    let mut equal_count = 0usize;
    let mut overall_abs_sum = 0.0f64;

    println!(
        "--- Stability Sweep: {} (d6..d{}, MultiPV 3, {} positions) ---",
        eng.name,
        max_depth,
        positions.len()
    );

    for (idx, pos) in positions.iter().enumerate() {
        print!(
            "\r  [{:02}/{}] [{:<14}] {:<28} ...   ",
            idx + 1,
            positions.len(),
            pos.category,
            pos.label
        );
        let _ = std::io::stdout().flush();

        eng.new_game().expect("new_game failed");
        let go_cmd = format!("go depth {max_depth}");
        let (_best, infos) = eng
            .go_collect(&pos.fen, &go_cmd)
            .expect("go_collect failed");

        // Keep latest PV1 info per depth (6..=max_depth)
        let mut by_depth: BTreeMap<u8, (i32, String)> = BTreeMap::new();
        for info in infos {
            if info.multipv == 1 && info.depth >= 6 && info.depth <= max_depth {
                by_depth.insert(info.depth, (info.score_cp, info.pv_move));
            }
        }

        let mut prev_d: Option<u8> = None;
        let mut prev_cp = 0i32;
        let mut prev_mv = String::new();
        let mut pos_jumps = 0usize;
        let mut pos_flips = 0usize;
        let mut last_cp = 0i32;

        for (&d, (cp, mv)) in &by_depth {
            last_cp = *cp;
            if let Some(pd) = prev_d {
                if d == pd + 1 {
                    let diff = (*cp - prev_cp).abs();
                    total_delta += diff as f64;
                    delta_count += 1;
                    if diff > 45 {
                        large_jumps += 1;
                        pos_jumps += 1;
                    }
                    if d >= 10 && *mv != prev_mv {
                        flip_flops += 1;
                        pos_flips += 1;
                    }
                }
            }
            prev_d = Some(d);
            prev_cp = *cp;
            prev_mv = mv.clone();
        }

        let abs_final = last_cp.abs() as f64;
        overall_abs_sum += abs_final;
        if pos.is_draw_or_equal {
            equal_abs_sum += abs_final;
            equal_count += 1;
        }

        if idx < 10 || pos_jumps > 0 || pos_flips >= 2 {
            println!(
                "\r  #{:02} [{:<14}] {:<28} | d{}={:+5}cp | jumps(>45)={} flips(d10+)={}",
                idx + 1,
                pos.category,
                pos.label,
                max_depth,
                last_cp,
                pos_jumps,
                pos_flips
            );
        }
    }
    print!("\r{:85}\r", "");
    let _ = std::io::stdout().flush();

    let mean_vol = if delta_count > 0 {
        total_delta / delta_count as f64
    } else {
        0.0
    };
    let eq_bias = if equal_count > 0 {
        equal_abs_sum / equal_count as f64
    } else {
        0.0
    };
    let overall_abs = if !positions.is_empty() {
        overall_abs_sum / positions.len() as f64
    } else {
        0.0
    };

    StabilityReport {
        engine_label: format!("{} ({})", eng.name, engine_path),
        mean_volatility_cp: mean_vol,
        large_jumps,
        flip_flops,
        equal_draw_bias_cp: eq_bias,
        overall_abs_cp: overall_abs,
        elapsed_s: t0.elapsed().as_secs_f64(),
    }
}

fn run_stability(
    eng1: &str,
    max_depth: u8,
    suite_path: &str,
    eng2: Option<&str>,
    eng3: Option<&str>,
) {
    let positions = load_stability_suite(suite_path);
    assert!(!positions.is_empty(), "stability suite is empty");

    let mut reports = Vec::new();
    reports.push(eval_stability_engine(eng1, max_depth, &positions));
    if let Some(e2) = eng2 {
        reports.push(eval_stability_engine(e2, max_depth, &positions));
    }
    if let Some(e3) = eng3 {
        reports.push(eval_stability_engine(e3, max_depth, &positions));
    }

    println!(
        "\n=== Stability Summary (d6..d{}, {} positions) ===",
        max_depth,
        positions.len()
    );
    println!(
        "{:<36} | {:>10} | {:>11} | {:>10} | {:>12} | {:>11} | {:>7}",
        "Engine", "MeanVol", "Jumps(>45)", "FlipFlops", "DrawBias|cp|", "AllMean|cp|", "Time(s)"
    );
    println!("{}", "-".repeat(112));
    for r in &reports {
        let name = if r.engine_label.len() > 36 {
            &r.engine_label[..36]
        } else {
            &r.engine_label
        };
        println!(
            "{:<36} | {:>8.2}cp | {:>11} | {:>10} | {:>10.1}cp | {:>9.1}cp | {:>6.1}s",
            name,
            r.mean_volatility_cp,
            r.large_jumps,
            r.flip_flops,
            r.equal_draw_bias_cp,
            r.overall_abs_cp,
            r.elapsed_s
        );
    }

    if reports.len() >= 2 {
        let base = &reports[1];
        let cand = &reports[0];
        println!("\n--- Side-by-Side Delta (Candidate vs Baseline) ---");
        println!(
            "  Mean Eval Volatility : {:+.2} cp (lower is more stable)",
            cand.mean_volatility_cp - base.mean_volatility_cp
        );
        println!(
            "  Large Jumps (>45 cp) : {:+} (lower is smoother)",
            cand.large_jumps as isize - base.large_jumps as isize
        );
        println!(
            "  Flip-Flops (d10+)    : {:+} (lower is steadier)",
            cand.flip_flops as isize - base.flip_flops as isize
        );
        println!(
            "  Equal/Draw Bias      : {:+.1} cp (closer to 0 is better)",
            cand.equal_draw_bias_cp - base.equal_draw_bias_cp
        );
    }
}

#[derive(Clone, Debug)]
struct GmPos {
    fen: String,
    expected_uci: Vec<String>,
    category: String,
}

#[derive(Clone, Debug, Default)]
struct GmCatStats {
    total: usize,
    top1: usize,
    top3: usize,
    cp_dev_sum: f64,
    cp_dev_count: usize,
}

#[derive(Clone, Debug)]
struct GmSummary {
    label: String,
    total: usize,
    top1: usize,
    top3: usize,
    mean_cp_dev: f64,
    elapsed_s: f64,
}

fn move_to_uci_str(mv: Move) -> String {
    let mut s = format!(
        "{}{}",
        square_to_uci(mv.from_sq()),
        square_to_uci(mv.to_sq())
    );
    if let Some(promo) = mv.promo_piece() {
        s.push(match promo {
            Piece::Queen => 'q',
            Piece::Rook => 'r',
            Piece::Bishop => 'b',
            Piece::Knight => 'n',
            _ => 'q',
        });
    }
    s
}

fn strip_san_decorators(s: &str) -> String {
    s.trim_end_matches(['+', '#', '!', '?']).to_string()
}

fn san_to_move(board: &mut Board, token: &str) -> Option<Move> {
    let target = strip_san_decorators(token);
    if target.is_empty() {
        return None;
    }
    let legal = generate_legal_moves(board);
    for mv in legal {
        let san = strip_san_decorators(&move_to_san(board, mv));
        if san == target {
            return Some(mv);
        }
    }
    None
}

fn load_gm_epd(path: &str) -> Vec<GmPos> {
    let content = fs::read_to_string(path).expect("failed to read gm_studio EPD file");
    let mut out = Vec::new();
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
        if parts.len() < 2 {
            continue;
        }
        let fen = parts[0].to_string();
        let mut board = match Board::from_fen(&fen) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let mut expected_uci = Vec::new();
        for tok in parts[1].split_whitespace() {
            if tok.len() >= 4
                && tok.as_bytes()[0].is_ascii_lowercase()
                && tok.as_bytes()[1].is_ascii_digit()
                && tok.as_bytes()[2].is_ascii_lowercase()
                && tok.as_bytes()[3].is_ascii_digit()
            {
                expected_uci.push(tok.to_lowercase());
            } else if let Some(mv) = san_to_move(&mut board, tok) {
                expected_uci.push(move_to_uci_str(mv));
            }
        }
        if expected_uci.is_empty() {
            continue;
        }
        let category = if parts.len() >= 3 && !parts[2].is_empty() {
            parts[2].to_string()
        } else {
            "GM".to_string()
        };
        out.push(GmPos {
            fen,
            expected_uci,
            category,
        });
    }
    out
}

fn clean_pgn_movetext(raw: &str) -> Vec<String> {
    let mut cleaned = String::with_capacity(raw.len());
    let mut brace_depth = 0usize;
    let mut paren_depth = 0usize;
    for ch in raw.chars() {
        match ch {
            '{' => brace_depth += 1,
            '}' => brace_depth = brace_depth.saturating_sub(1),
            '(' if brace_depth == 0 => paren_depth += 1,
            ')' if brace_depth == 0 => paren_depth = paren_depth.saturating_sub(1),
            _ if brace_depth == 0 && paren_depth == 0 => cleaned.push(ch),
            _ => {}
        }
    }
    cleaned
        .split_whitespace()
        .filter(|tok| {
            !tok.is_empty()
                && !tok.starts_with('$')
                && !tok.ends_with('.')
                && !matches!(*tok, "1-0" | "0-1" | "1/2-1/2" | "*")
        })
        .map(|s| s.to_string())
        .collect()
}

fn load_gm_twic_pgn(path_or_twic: &str, max_positions: usize) -> Vec<GmPos> {
    let files: Vec<String> = if path_or_twic.eq_ignore_ascii_case("twic") {
        (1669..=1674)
            .map(|n| format!("data/twic{n}.pgn"))
            .filter(|p| std::path::Path::new(p).exists())
            .collect()
    } else {
        vec![path_or_twic.to_string()]
    };

    let mut positions = Vec::new();
    for file_path in files {
        let Ok(content) = fs::read_to_string(&file_path) else {
            continue;
        };
        let mut white_elo = 0u32;
        let mut black_elo = 0u32;
        let mut start_fen: Option<String> = None;
        let mut movetext = String::new();
        let mut in_moves = false;

        let process_game =
            |w_elo: u32, b_elo: u32, s_fen: &Option<String>, mtxt: &str, out: &mut Vec<GmPos>| {
                if w_elo < 2700 || b_elo < 2700 || mtxt.trim().is_empty() {
                    return;
                }
                let mut board = match s_fen {
                    Some(f) => match Board::from_fen(f) {
                        Ok(b) => b,
                        Err(_) => return,
                    },
                    None => Board::startpos(),
                };
                let tokens = clean_pgn_movetext(mtxt);
                for (ply, tok) in tokens.iter().enumerate() {
                    if out.len() >= max_positions {
                        break;
                    }
                    let fullmove = (ply / 2) + 1;
                    if fullmove > 45 {
                        break;
                    }
                    // Strip leading move number if attached like "12.Nf3"
                    let san_tok = tok.rsplit('.').next().unwrap_or(tok);
                    let Some(mv) = san_to_move(&mut board, san_tok) else {
                        break;
                    };
                    if (12..=45).contains(&fullmove) && ply % 7 == 0 {
                        let fen = board.to_fen();
                        let phase_est = board.phase;
                        let cat = if phase_est <= 8 {
                            "TWIC-2700+ Endgame".to_string()
                        } else {
                            "TWIC-2700+ Middlegame".to_string()
                        };
                        out.push(GmPos {
                            fen,
                            expected_uci: vec![move_to_uci_str(mv)],
                            category: cat,
                        });
                    }
                    if board.make_move(mv).is_none() {
                        break;
                    }
                }
            };

        for raw in content.lines() {
            let line = raw.trim();
            if line.starts_with('[') && line.ends_with(']') {
                if in_moves {
                    process_game(white_elo, black_elo, &start_fen, &movetext, &mut positions);
                    if positions.len() >= max_positions {
                        break;
                    }
                    white_elo = 0;
                    black_elo = 0;
                    start_fen = None;
                    movetext.clear();
                    in_moves = false;
                }
                if let Some(v) = extract_quoted_tag(line, "WhiteElo ") {
                    white_elo = v.parse().unwrap_or(0);
                } else if let Some(v) = extract_quoted_tag(line, "BlackElo ") {
                    black_elo = v.parse().unwrap_or(0);
                } else if let Some(v) = extract_quoted_tag(line, "FEN ") {
                    start_fen = Some(v.to_string());
                }
            } else if !line.is_empty() {
                in_moves = true;
                movetext.push(' ');
                movetext.push_str(line);
            }
        }
        if in_moves && positions.len() < max_positions {
            process_game(white_elo, black_elo, &start_fen, &movetext, &mut positions);
        }
        if positions.len() >= max_positions {
            break;
        }
    }
    positions
}

fn eval_gm_engine(
    engine_path: &str,
    movetime_ms: u64,
    positions: &[GmPos],
    human_mode: bool,
) -> GmSummary {
    let mut eng =
        UciEngine::spawn(engine_path, 64, 1, None, false).expect("failed to spawn engine");
    eng.set_option("MultiPV", "3")
        .expect("failed to set MultiPV 3");
    if human_mode {
        let _ = eng.set_option("HumanMode", "true");
    } else {
        let _ = eng.set_option("HumanMode", "false");
    }

    let mode_tag = if human_mode {
        "HumanMode=true"
    } else {
        "Objective"
    };
    let label = format!("{} [{}]", eng.name, mode_tag);
    println!(
        "\n--- GM-Match: {label} ({movetime_ms} ms/pos, {} positions) ---",
        positions.len()
    );

    let t0 = Instant::now();
    let mut cats: BTreeMap<String, GmCatStats> = BTreeMap::new();
    let mut total_top1 = 0usize;
    let mut total_top3 = 0usize;
    let mut total_cp_dev = 0.0f64;
    let mut total_cp_cnt = 0usize;

    for pos in positions {
        eng.new_game().expect("new_game failed");
        let (bestmove, infos) = eng
            .go_collect(&pos.fen, &format!("go movetime {movetime_ms}"))
            .expect("go_collect failed");

        let max_d = infos.iter().map(|i| i.depth).max().unwrap_or(0);
        let mut pvs: [Option<(i32, String)>; 3] = [None, None, None];
        for info in infos {
            if info.depth == max_d && (1..=3).contains(&info.multipv) {
                pvs[info.multipv - 1] = Some((info.score_cp, info.pv_move));
            }
        }

        let top1_hit = pos.expected_uci.contains(&bestmove);
        let mut top3_hit = top1_hit;
        let mut gm_cp: Option<i32> = None;
        for slot in pvs.iter().flatten() {
            if pos.expected_uci.contains(&slot.1) {
                top3_hit = true;
                if gm_cp.is_none() {
                    gm_cp = Some(slot.0);
                }
            }
        }
        let best_cp = pvs
            .iter()
            .flatten()
            .find(|(_, m)| *m == bestmove)
            .map(|(cp, _)| *cp)
            .or_else(|| pvs[0].as_ref().map(|(cp, _)| *cp));

        let entry = cats.entry(pos.category.clone()).or_default();
        entry.total += 1;
        if top1_hit {
            entry.top1 += 1;
            total_top1 += 1;
        }
        if top3_hit {
            entry.top3 += 1;
            total_top3 += 1;
        }
        if let (Some(b_cp), Some(g_cp)) = (best_cp, gm_cp) {
            let dev = (b_cp - g_cp).abs() as f64;
            entry.cp_dev_sum += dev;
            entry.cp_dev_count += 1;
            total_cp_dev += dev;
            total_cp_cnt += 1;
        }
    }

    println!(
        "  {:<26} | {:>5} | {:>12} | {:>12} | {:>12}",
        "Category", "Pos", "Top-1 Match", "Top-3 Match", "Top3 CP-Dev"
    );
    println!("  {}", "-".repeat(76));
    for (cat, st) in &cats {
        let p1 = st.top1 as f64 * 100.0 / st.total.max(1) as f64;
        let p3 = st.top3 as f64 * 100.0 / st.total.max(1) as f64;
        let dev = if st.cp_dev_count > 0 {
            st.cp_dev_sum / st.cp_dev_count as f64
        } else {
            0.0
        };
        println!(
            "  {:<26} | {:>5} | {:>4}/{:<4} ({:>4.1}%) | {:>4}/{:<4} ({:>4.1}%) | {:>9.1} cp",
            cat, st.total, st.top1, st.total, p1, st.top3, st.total, p3, dev
        );
    }

    let n = positions.len().max(1);
    let mean_dev = if total_cp_cnt > 0 {
        total_cp_dev / total_cp_cnt as f64
    } else {
        0.0
    };
    println!(
        "  TOTAL [{label}]: Top-1 {}/{} ({:.1}%), Top-3 {}/{} ({:.1}%), Mean Top3 CP-Dev {:.1} cp in {:.1}s",
        total_top1,
        positions.len(),
        total_top1 as f64 * 100.0 / n as f64,
        total_top3,
        positions.len(),
        total_top3 as f64 * 100.0 / n as f64,
        mean_dev,
        t0.elapsed().as_secs_f64()
    );

    GmSummary {
        label,
        total: positions.len(),
        top1: total_top1,
        top3: total_top3,
        mean_cp_dev: mean_dev,
        elapsed_s: t0.elapsed().as_secs_f64(),
    }
}

fn run_gm_match(
    engine_path: &str,
    movetime_ms: u64,
    suite_or_pgn: &str,
    baseline_path: Option<&str>,
    mode: &str,
) {
    let positions = if suite_or_pgn.eq_ignore_ascii_case("twic")
        || suite_or_pgn.to_lowercase().ends_with(".pgn")
    {
        load_gm_twic_pgn(suite_or_pgn, 100)
    } else {
        load_gm_epd(suite_or_pgn)
    };
    assert!(!positions.is_empty(), "GM suite/PGN produced 0 positions");

    let run_obj = !mode.eq_ignore_ascii_case("human");
    let run_hum = !mode.eq_ignore_ascii_case("objective");

    let mut summaries = Vec::new();
    if run_obj {
        summaries.push(eval_gm_engine(engine_path, movetime_ms, &positions, false));
    }
    if run_hum {
        summaries.push(eval_gm_engine(engine_path, movetime_ms, &positions, true));
    }
    if let Some(base) = baseline_path {
        if run_obj {
            summaries.push(eval_gm_engine(base, movetime_ms, &positions, false));
        }
        if run_hum {
            summaries.push(eval_gm_engine(base, movetime_ms, &positions, true));
        }
    }

    println!(
        "\n=== GM-Match Overall Summary ({} positions @ {} ms) ===",
        positions.len(),
        movetime_ms
    );
    for s in &summaries {
        let n = s.total.max(1) as f64;
        println!(
            "  {:<42} | Top-1 {:>5.1}% ({}/{}) | Top-3 {:>5.1}% ({}/{}) | CP-Dev {:>5.1} cp | {:.1}s",
            s.label,
            s.top1 as f64 * 100.0 / n,
            s.top1,
            s.total,
            s.top3 as f64 * 100.0 / n,
            s.top3,
            s.total,
            s.mean_cp_dev,
            s.elapsed_s
        );
    }
}

fn check_lichess_bot_not_running(args: &[String]) {
    if args.iter().any(|a| a == "--allow-lichess")
        || std::env::var("SHAMATA_ALLOW_ARENA_WITH_LICHESS").is_ok_and(|v| v == "1")
    {
        return;
    }
    #[cfg(windows)]
    {
        if let Ok(out) = std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq shamata_lichess.exe", "/NH"])
            .output()
        {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if stdout.contains("shamata_lichess.exe") {
                eprintln!(
                    "WAARSCHUWING: shamata_lichess.exe draait momenteel op Lichess! \
                     Stop eerst de Lichess-bot voordat je SPRT- of engine-tests start, \
                     of geef --allow-lichess mee als je dit bewust wilt negeren."
                );
                std::process::exit(1);
            }
        }
    }
}

fn main() {
    shamata::attacks::init_attacks();
    let args: Vec<String> = std::env::args().collect();
    if !matches!(args.get(1).map(String::as_str), None | Some("fixpgn")) {
        check_lichess_bot_not_running(&args);
    }
    match args.get(1).map(String::as_str) {
        Some("fixpgn") => {
            let p = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("data/all_matches.pgn");
            fix_pgn_file(p);
        }
        Some("sts") => {
            let engine = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("target/release/shamata.exe");
            let movetime: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(50);
            let max_per_theme: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(10);
            let suite = args.get(5).map(String::as_str).unwrap_or("tools/sts.epd");
            run_sts(engine, movetime, suite, max_per_theme);
        }
        Some("tactics") => {
            let engine = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("target/release/shamata.exe");
            let movetime: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(200);
            let suite = args
                .get(4)
                .map(String::as_str)
                .unwrap_or("tools/tactics.epd");
            run_tactics(engine, movetime, suite);
        }
        Some("stability") => {
            let engine = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("target/release/shamata.exe");
            let max_depth: u8 = args
                .get(3)
                .and_then(|s| s.parse().ok())
                .unwrap_or(18)
                .max(6);
            let suite = args
                .get(4)
                .map(String::as_str)
                .unwrap_or("tools/stability.epd");
            let eng2 = args.get(5).map(String::as_str);
            let eng3 = args.get(6).map(String::as_str);
            run_stability(engine, max_depth, suite, eng2, eng3);
        }
        Some("gm-match") => {
            let engine = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("target/release/shamata.exe");
            let movetime: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(250);
            let suite = args
                .get(4)
                .map(String::as_str)
                .unwrap_or("tools/gm_studio.epd");
            let arg5 = args.get(5).map(String::as_str);
            let (baseline, mode) = match arg5 {
                Some(m) if matches!(m.to_lowercase().as_str(), "human" | "objective" | "both") => {
                    (None, m)
                }
                Some(b) => (Some(b), args.get(6).map(String::as_str).unwrap_or("both")),
                None => (None, "both"),
            };
            run_gm_match(engine, movetime, suite, baseline, mode);
        }
        Some("match") => {
            let eng_a = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("target/release/shamata.exe");
            let eng_b = args
                .get(3)
                .map(String::as_str)
                .unwrap_or("baselines/shamata-0.7.1.exe");
            let games: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(10);
            let base_ms: u64 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(2000);
            let inc_ms: u64 = args.get(6).and_then(|s| s.parse().ok()).unwrap_or(50);
            let elo_b: Option<u16> = args
                .get(7)
                .and_then(|s| s.parse::<u16>().ok())
                .filter(|&e| e >= 800);
            let threads_a: usize = args.get(8).and_then(|s| s.parse().ok()).unwrap_or(1);
            let book_a: bool = args
                .get(9)
                .map(|s| s == "book" || s == "true")
                .unwrap_or(false);
            let openings = args
                .get(10)
                .map(String::as_str)
                .unwrap_or("tools/openings.epd");
            let concurrency: usize = args.get(11).and_then(|s| s.parse().ok()).unwrap_or(1);
            let human_a: bool = args
                .get(12)
                .map(|s| {
                    let l = s.to_lowercase();
                    l == "human" || l == "true" || l == "humanmode=true"
                })
                .unwrap_or(false);
            let elo_a: Option<u16> = args
                .get(13)
                .and_then(|s| s.parse::<u16>().ok())
                .filter(|&e| e >= 800);
            run_match(
                eng_a,
                eng_b,
                games,
                base_ms,
                inc_ms,
                openings,
                elo_b,
                threads_a,
                book_a,
                concurrency,
                None,
                human_a,
                elo_a,
            );
        }
        Some("sprt") => {
            let eng_a = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("target/release/shamata.exe");
            let eng_b = args
                .get(3)
                .map(String::as_str)
                .unwrap_or("release/Archive/shamata-0.15.0.exe");
            let elo0: f64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let elo1: f64 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(15.0);
            let max_games: usize = args.get(6).and_then(|s| s.parse().ok()).unwrap_or(400);
            let base_ms: u64 = args.get(7).and_then(|s| s.parse().ok()).unwrap_or(2000);
            let inc_ms: u64 = args.get(8).and_then(|s| s.parse().ok()).unwrap_or(50);
            let concurrency: usize = args.get(9).and_then(|s| s.parse().ok()).unwrap_or(4);
            let openings = args
                .get(10)
                .map(String::as_str)
                .unwrap_or("tools/openings.epd");
            let human_a: bool = args
                .get(11)
                .map(|s| {
                    let l = s.to_lowercase();
                    l == "human" || l == "true" || l == "humanmode=true"
                })
                .unwrap_or(false);
            let sprt = SprtConfig {
                elo0,
                elo1,
                alpha: 0.05,
                beta: 0.05,
            };
            run_match(
                eng_a,
                eng_b,
                max_games,
                base_ms,
                inc_ms,
                openings,
                None,
                1,
                false,
                concurrency,
                Some(sprt),
                human_a,
                None,
            );
        }
        Some("tune") => {
            let games: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
            let epochs: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(6);
            let openings = args
                .get(4)
                .map(String::as_str)
                .unwrap_or("tools/openings.epd");
            run_texel_tune(games, epochs, openings);
        }
        _ => {
            println!("Usage:");
            println!("  shamata_arena stability <engine> [max_depth] [suite_path] [baseline_engine] [third_engine]");
            println!("  shamata_arena gm-match <engine> [movetime_ms] [suite_or_pgn|twic] [baseline|mode] [objective|human|both]");
            println!("  shamata_arena tactics <engine> [movetime_ms] [suite_path]");
            println!("  shamata_arena sts <engine> [movetime_ms] [max_per_theme] [suite_path]");
            println!("  shamata_arena match <engine_a> <engine_b> [games] [base_ms] [inc_ms] [elo_b] [threads_a] [book_a] [openings_path] [concurrency] [human]");
            println!("  shamata_arena sprt <engine_a> <engine_b> [elo0] [elo1] [max_games] [base_ms] [inc_ms] [concurrency] [openings_path] [human]");
            println!("  shamata_arena tune [selfplay_games] [epochs] [openings_path]");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_uci_info_extracts_multipv_cp_and_mate() {
        let info = parse_uci_info(
            "info depth 14 seldepth 20 multipv 2 score cp -45 nodes 12345 pv e2e4 e7e5",
        )
        .expect("should parse cp line");
        assert_eq!(info.depth, 14);
        assert_eq!(info.multipv, 2);
        assert_eq!(info.score_cp, -45);
        assert_eq!(info.pv_move, "e2e4");

        let mate = parse_uci_info("info depth 10 multipv 1 score mate 3 pv d1d8")
            .expect("should parse mate line");
        assert_eq!(mate.score_cp, 29970);
        assert_eq!(mate.pv_move, "d1d8");

        assert!(parse_uci_info("info depth 10 score cp 20 upperbound pv e2e4").is_none());
    }

    fn validate_legal_fen(suite: &str, fen: &str, errs: &mut Vec<String>) -> Option<Vec<String>> {
        match Board::from_fen(fen) {
            Ok(mut b) => {
                let wk = b.pieces[Color::White as usize][Piece::King as usize].count_ones();
                let bk = b.pieces[Color::Black as usize][Piece::King as usize].count_ones();
                if wk != 1 || bk != 1 {
                    errs.push(format!(
                        "Invalid king count (W={wk}, B={bk}) in {suite} FEN '{fen}'"
                    ));
                    return None;
                }
                let pawns = b.pieces[Color::White as usize][Piece::Pawn as usize]
                    | b.pieces[Color::Black as usize][Piece::Pawn as usize];
                if pawns & 0xFF00_0000_0000_00FF != 0 {
                    errs.push(format!("Pawn on rank 1 or 8 in {suite} FEN '{fen}'"));
                }
                if b.in_check(b.side.opposite()) {
                    errs.push(format!("Opponent already in check in {suite} FEN '{fen}'"));
                }
                let legal: Vec<String> = generate_legal_moves(&mut b)
                    .into_iter()
                    .map(move_to_uci_str)
                    .collect();
                if legal.is_empty() {
                    errs.push(format!("No legal moves in {suite} FEN '{fen}'"));
                }
                Some(legal)
            }
            Err(e) => {
                errs.push(format!("Invalid {suite} FEN '{fen}': {e}"));
                None
            }
        }
    }

    #[test]
    fn benchmark_suites_have_valid_fens_and_legal_moves() {
        shamata::attacks::init_attacks();

        let mut errs = Vec::new();

        let stab = load_stability_suite("tools/stability.epd");
        if stab.len() < 60 {
            errs.push(format!(
                "expected >= 60 stability positions, got {}",
                stab.len()
            ));
        }
        for p in &stab {
            validate_legal_fen("stability", &p.fen, &mut errs);
        }

        let gm = load_gm_epd("tools/gm_studio.epd");
        if gm.len() < 50 {
            errs.push(format!(
                "expected >= 50 gm_studio positions, got {}",
                gm.len()
            ));
        }
        for p in &gm {
            if let Some(legal) = validate_legal_fen("gm", &p.fen, &mut errs) {
                for m in &p.expected_uci {
                    if !legal.contains(m) {
                        errs.push(format!("Illegal gm move '{m}' in FEN '{}'", p.fen));
                    }
                }
            }
        }

        let tactics_raw = fs::read_to_string("tools/tactics.epd").expect("read tactics.epd");
        let mut t_count = 0usize;
        for line in tactics_raw.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = t.split('|').map(|s| s.trim()).collect();
            if parts.len() < 3 {
                continue;
            }
            if let Some(legal) = validate_legal_fen("tactics", parts[0], &mut errs) {
                for m in parts[1].split_whitespace() {
                    if !legal.contains(&m.to_string()) {
                        errs.push(format!("Illegal tactics move '{m}' in FEN '{}'", parts[0]));
                    }
                }
            }
            t_count += 1;
        }
        if t_count < 115 {
            errs.push(format!("expected >= 115 tactics positions, got {t_count}"));
        }
        assert!(
            errs.is_empty(),
            "Suite validation errors:\n{}",
            errs.join("\n")
        );
    }
}
