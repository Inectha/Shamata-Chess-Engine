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
                return Err(format!("Engine exited unexpectedly while waiting for '{token}'"));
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

    fn go_movetime(&mut self, fen: &str, moves: &[String], movetime_ms: u64) -> Result<String, String> {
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
    let mut engine = UciEngine::spawn(engine_path, 32, 1, None, false).expect("failed to start engine");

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

fn print_stats(wins: u32, draws: u32, losses: u32, sprt: Option<SprtConfig>) {
    let total = (wins + draws + losses) as f64;
    if total == 0.0 {
        return;
    }
    let score = (wins as f64 + 0.5 * draws as f64) / total;
    let clamped = score.clamp(0.001, 0.999);
    let elo = -400.0 * (1.0 / clamped - 1.0).log10();

    // Standard error & 95% confidence interval
    let w_p = wins as f64 / total;
    let d_p = draws as f64 / total;
    let l_p = losses as f64 / total;
    let var = w_p * (1.0 - score).powi(2) + d_p * (0.5 - score).powi(2) + l_p * (0.0 - score).powi(2);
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
        println!(
            "Score: +{wins} ={draws} -{losses} ({:.1}%) | Elo: {:+.1} +/- {:.1} | LOS: {:.1}% | LLR: {:+.2} [{:.2}, {:.2}]",
            score * 100.0,
            elo,
            err,
            los,
            llr,
            lo,
            hi
        );
    } else {
        println!(
            "Score: +{wins} ={draws} -{losses} ({:.1}%) | Elo: {:+.1} +/- {:.1} | LOS: {:.1}%",
            score * 100.0,
            elo,
            err,
            los
        );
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
    let mut pgn_file = File::create("tools/last_match.pgn").ok();
    let mut all_pgn_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open("tools/all_matches.pgn")
        .ok();

    let b_label = match elo_b {
        Some(e) => format!("{engine_b_path} @ Elo {e}"),
        None => engine_b_path.to_string(),
    };
    if let Some(cfg) = sprt {
        println!(
            "=== Shamata Arena SPRT: A ({engine_a_path}, T={threads_a}, Book={book_a}) vs B ({b_label}) | H0={:+.1}, H1={:+.1} | max {num_games} games @ {base_ms}+{inc_ms}ms | C={workers} ===",
            cfg.elo0, cfg.elo1
        );
    } else {
        println!(
            "=== Shamata Arena Match: A ({engine_a_path}, T={threads_a}, Book={book_a}) vs B ({b_label}) | {num_games} games @ {base_ms}+{inc_ms}ms | C={workers} ==="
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
                let mut eng_a = UciEngine::spawn(engine_a_path, 64, threads_a, None, book_a)
                    .expect("failed to spawn Engine A");
                let mut eng_b = UciEngine::spawn(engine_b_path, 64, 1, elo_b, false)
                    .expect("failed to spawn Engine B");
                let a_display = eng_a.name.clone();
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
                    let a_is_white = g % 2 == 0;
                    let (res, reason, moves) = if a_is_white {
                        play_game(&mut eng_a, &mut eng_b, fen, base_ms, inc_ms)
                            .expect("game error")
                    } else {
                        play_game(&mut eng_b, &mut eng_a, fen, base_ms, inc_ms)
                            .expect("game error")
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

            if completed % 4 == 0 || completed == num_games || sprt_verdict.is_some() {
                print_stats(wins, draws, losses, sprt);
            }
        }

        if let Some(verdict) = sprt_verdict {
            println!("=== SPRT Result: {verdict} after {completed} games ===");
        } else if sprt.is_some() {
            println!("=== SPRT Result: INCONCLUSIVE after {completed} games ===");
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

    println!("=== Shamata Texel Tuner: Generating quiet positions from {num_games} self-play games ===");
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
    let mut eng = UciEngine::spawn(engine_path, 64, 1, None, false).expect("failed to spawn engine");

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
        let Some(id_str) = extract_quoted_tag(line, "id ") else { continue };
        let Some(c8) = extract_quoted_tag(line, "c8 ") else { continue };
        let Some(c9) = extract_quoted_tag(line, "c9 ") else { continue };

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
        println!("  {:<30} | {:4}/{:4} ({:5.1}%) [{cnt} pos]", theme, pts, max_p, tpct);
    }
    println!(
        "=== TOTAL STS SCORE: {total_pts}/{total_max} ({pct:.1}%) ==="
    );
}

fn main() {
    shamata::attacks::init_attacks();
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("fixpgn") => {
            let p = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("tools/all_matches.pgn");
            fix_pgn_file(p);
        }
        Some("sts") => {
            let engine = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("target/release/shamata.exe");
            let movetime: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(50);
            let max_per_theme: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(10);
            let suite = args
                .get(5)
                .map(String::as_str)
                .unwrap_or("tools/sts.epd");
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
            let book_a: bool = args.get(9).map(|s| s == "book" || s == "true").unwrap_or(false);
            let openings = args
                .get(10)
                .map(String::as_str)
                .unwrap_or("tools/openings.epd");
            let concurrency: usize = args.get(11).and_then(|s| s.parse().ok()).unwrap_or(1);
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
                .unwrap_or("baselines/shamata-0.15.0.exe");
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
            println!("  shamata_arena tactics <engine> [movetime_ms] [suite_path]");
            println!("  shamata_arena match <engine_a> <engine_b> [games] [base_ms] [inc_ms] [elo_b] [threads_a] [book_a] [openings_path] [concurrency]");
            println!("  shamata_arena sprt <engine_a> <engine_b> [elo0] [elo1] [max_games] [base_ms] [inc_ms] [concurrency] [openings_path]");
            println!("  shamata_arena tune [selfplay_games] [epochs] [openings_path]");
        }
    }
}
