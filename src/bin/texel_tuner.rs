//! High-speed Adam Texel Evaluation Tuner trained on real TWIC 2600+ Grandmaster PGN databases.
//!
//! Phase 1.4 (`v0.18.0`) calibration features:
//! - Qsearch-quiet filtering (`|qsearch - static_eval| <= 35 cp`, not in check) on 2600+ GM games,
//!   deduplicated by Zobrist hash across both White-to-move and Black-to-move plies.
//! - Centipawn scale anchored to `MG_VALUE[Pawn] ≈ 100 cp` with zero-centered PSQT gauge projection.
//! - Left-right PSQT symmetry regularization on all non-King PSQTs (Pawn, Knight, Bishop, Rook, Queen).
//! - Isotonic (PAVA) monotonic projection on `PASSED_PAWN_MG` and `PASSED_PAWN_EG`.
//!
//! Usage:
//!   texel_tuner [min_elo=2600] [max_positions=120000] [epochs=300]

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Arc;
use std::time::Instant;

use shamata::bitboard::{file_of, rank_of, uci_to_square};
use shamata::board::Board;
use shamata::eval::{
    evaluate_fast, extract_linear_trace, LinearTrace, StyleWeights, IDX_EG_PSQT, IDX_EG_VAL,
    IDX_MG_PSQT, IDX_MG_VAL, IDX_PASS_EG, IDX_PASS_MG, IDX_SCALAR, NUM_TEXEL_PARAMS,
};
use shamata::eval_weights as W;
use shamata::movegen::generate_legal_moves;
use shamata::search::{SearchLimits, Searcher};
use shamata::tt::TranspositionTable;
use shamata::types::{Move, Piece};

fn parse_san_move(board: &mut Board, raw_token: &str) -> Option<Move> {
    let mut s = raw_token.trim();
    // Strip trailing check/mate/annotation characters
    while s.ends_with('+') || s.ends_with('#') || s.ends_with('!') || s.ends_with('?') {
        s = &s[..s.len() - 1];
    }
    if s.is_empty() {
        return None;
    }

    let legal = generate_legal_moves(board);

    if s == "O-O" || s == "0-0" {
        return legal
            .into_iter()
            .find(|m| m.flag() == Move::FLAG_KING_CASTLE);
    }
    if s == "O-O-O" || s == "0-0-0" {
        return legal
            .into_iter()
            .find(|m| m.flag() == Move::FLAG_QUEEN_CASTLE);
    }

    // Parse optional promotion (=Q, =R, =B, =N)
    let mut promo: Option<Piece> = None;
    if let Some(eq_idx) = s.find('=') {
        let pchar = s.as_bytes().get(eq_idx + 1).copied()?;
        promo = match pchar {
            b'Q' | b'q' => Some(Piece::Queen),
            b'R' | b'r' => Some(Piece::Rook),
            b'B' | b'b' => Some(Piece::Bishop),
            b'N' | b'n' => Some(Piece::Knight),
            _ => return None,
        };
        s = &s[..eq_idx];
    }

    let bytes = s.as_bytes();
    if bytes.len() < 2 {
        return None;
    }

    let (piece, rest_start) = match bytes[0] {
        b'N' => (Piece::Knight, 1),
        b'B' => (Piece::Bishop, 1),
        b'R' => (Piece::Rook, 1),
        b'Q' => (Piece::Queen, 1),
        b'K' => (Piece::King, 1),
        _ => (Piece::Pawn, 0),
    };

    let clean: String = s[rest_start..]
        .chars()
        .filter(|&c| c != 'x' && c != 'X')
        .collect();
    if clean.len() < 2 {
        return None;
    }

    let dest_str = &clean[clean.len() - 2..];
    let to_sq = uci_to_square(dest_str)?;
    let disambig = &clean[..clean.len() - 2];

    let mut from_file: Option<u8> = None;
    let mut from_rank: Option<u8> = None;
    for ch in disambig.bytes() {
        if (b'a'..=b'h').contains(&ch) {
            from_file = Some(ch - b'a');
        } else if (b'1'..=b'8').contains(&ch) {
            from_rank = Some(ch - b'1');
        }
    }

    for mv in legal {
        if mv.to_sq() != to_sq {
            continue;
        }
        if mv.promo_piece() != promo {
            continue;
        }
        let Some((_, p)) = board.mailbox[mv.from_sq() as usize] else {
            continue;
        };
        if p != piece {
            continue;
        }
        if let Some(ff) = from_file {
            if file_of(mv.from_sq()) != ff {
                continue;
            }
        }
        if let Some(fr) = from_rank {
            if rank_of(mv.from_sq()) != fr {
                continue;
            }
        }
        return Some(mv);
    }

    None
}

fn tokenize_pgn_movetext(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut paren_depth = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'{' {
            i += 1;
            while i < bytes.len() && bytes[i] != b'}' {
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
            continue;
        }
        if b == b'(' {
            paren_depth += 1;
            i += 1;
            continue;
        }
        if b == b')' {
            paren_depth = paren_depth.saturating_sub(1);
            i += 1;
            continue;
        }
        if paren_depth > 0 || b.is_ascii_whitespace() {
            i += 1;
            continue;
        }

        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'{'
            && bytes[i] != b'('
            && bytes[i] != b')'
        {
            i += 1;
        }
        let tok = &text[start..i];
        // Skip move numbers, NAGs, and result markers
        if tok.starts_with('$') || tok == "1-0" || tok == "0-1" || tok == "1/2-1/2" || tok == "*" {
            continue;
        }
        // Strip leading move number like "12.e4" or "12...Nf6"
        let mv_part = if let Some(dot) = tok.rfind('.') {
            &tok[dot + 1..]
        } else {
            tok
        };
        if !mv_part.is_empty() && !mv_part.bytes().all(|c| c.is_ascii_digit()) {
            tokens.push(mv_part.to_string());
        }
    }
    tokens
}

struct Sample {
    hash: u64,
    fen: String,
    trace: LinearTrace,
    outcome: f32,
    is_val: bool,
}

fn load_twic_samples(min_elo: u16, max_positions: usize) -> Vec<Sample> {
    let mut pgn_sources: Vec<(String, bool)> = Vec::new();
    for extra in ["data/lichess_games/ShamataBot.pgn", "tools/all_matches.pgn"] {
        if std::path::Path::new(extra).exists() {
            pgn_sources.push((extra.to_string(), false));
        }
    }
    let mut twic_files: Vec<String> = fs::read_dir("data")
        .expect("data/ directory missing")
        .filter_map(|e| e.ok())
        .map(|e| e.path().to_string_lossy().to_string())
        .filter(|p| p.ends_with(".pgn"))
        .collect();
    twic_files.sort();
    for p in twic_files {
        pgn_sources.push((p, true));
    }

    let tt = TranspositionTable::new(8);
    let stop = Arc::new(AtomicBool::new(false));
    let nodes = Arc::new(AtomicU64::new(0));
    let weights = StyleWeights::default();
    let mut q_searcher = Searcher::new(
        &tt,
        weights,
        SearchLimits {
            max_depth: 1,
            emit_info: false,
            ..Default::default()
        },
        stop,
        nodes,
        0,
    );

    let mut samples = Vec::with_capacity(max_positions);
    let mut seen_hashes: HashSet<u64> = HashSet::with_capacity(max_positions * 2);
    let mut games_parsed = 0usize;
    let mut games_used = 0usize;
    let mut bucket_counts = [0usize; 3]; // Stratified W / D / L game counters for balanced train/val split
    let mut white_stm_cnt = 0usize;
    let mut black_stm_cnt = 0usize;

    for (path, enforce_elo) in &pgn_sources {
        let Ok(file) = File::open(path) else { continue };
        let reader = BufReader::new(file);
        let samples_before = samples.len();

        let mut white_elo: u16 = 0;
        let mut black_elo: u16 = 0;
        let mut outcome: Option<f32> = None;
        let mut custom_fen: Option<String> = None;
        let mut movetext = String::new();
        let mut in_moves = false;

        let mut process_game = |w_elo: u16,
                                b_elo: u16,
                                out: Option<f32>,
                                fen: Option<&str>,
                                mt: &str,
                                samples: &mut Vec<Sample>,
                                q_searcher: &mut Searcher,
                                games_parsed: &mut usize,
                                games_used: &mut usize| {
            *games_parsed += 1;
            let Some(res) = out else { return };
            let min_player_elo = min_elo.saturating_sub(100);
            if *enforce_elo
                && (((w_elo as u32 + b_elo as u32) / 2) < (min_elo as u32)
                    || w_elo < min_player_elo
                    || b_elo < min_player_elo)
            {
                return;
            }
            if mt.trim().is_empty() {
                return;
            }
            let Ok(mut board) = (match fen {
                Some(f) => Board::from_fen(f),
                None => Ok(Board::startpos()),
            }) else {
                return;
            };

            let tokens = tokenize_pgn_movetext(mt);
            if tokens.len() < 24 {
                return;
            }
            let bucket = if res > 0.75 {
                0
            } else if res < 0.25 {
                2
            } else {
                1
            };
            let is_val_game = (bucket_counts[bucket] % 7) == 0;
            bucket_counts[bucket] += 1;
            *games_used += 1;
            let mut game_samples = 0usize;

            for (ply, tok) in tokens.iter().enumerate() {
                let Some(mv) = parse_san_move(&mut board, tok) else {
                    break;
                };
                // Sample every 3rd ply (alternating W/B side-to-move) up to 20 positions/game
                // so marathon endgames do not dominate and intra-game autocorrelation stays low.
                if (16..=160).contains(&ply)
                    && ply % 3 == 0
                    && game_samples < 20
                    && !board.in_check(board.side)
                    && !mv.is_capture()
                    && !mv.is_promotion()
                    && samples.len() < max_positions
                    && seen_hashes.insert(board.hash)
                {
                    let stat = evaluate_fast(&board, &weights);
                    let qv = q_searcher.qsearch_eval(&mut board);
                    if qv.abs() < 1500 && (qv - stat).abs() <= 35 {
                        if board.side == shamata::types::Color::White {
                            white_stm_cnt += 1;
                        } else {
                            black_stm_cnt += 1;
                        }
                        samples.push(Sample {
                            hash: board.hash,
                            fen: board.to_fen(),
                            trace: extract_linear_trace(&board),
                            outcome: res,
                            is_val: is_val_game,
                        });
                        game_samples += 1;
                    }
                }
                if board.make_move(mv).is_none() {
                    break;
                }
                if samples.len() >= max_positions {
                    break;
                }
            }
        };

        for line_res in reader.lines() {
            let Ok(line) = line_res else { break };
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                if in_moves {
                    process_game(
                        white_elo,
                        black_elo,
                        outcome,
                        custom_fen.as_deref(),
                        &movetext,
                        &mut samples,
                        &mut q_searcher,
                        &mut games_parsed,
                        &mut games_used,
                    );
                    if samples.len() >= max_positions {
                        break;
                    }
                    white_elo = 0;
                    black_elo = 0;
                    outcome = None;
                    custom_fen = None;
                    movetext.clear();
                    in_moves = false;
                }
                if let Some(v) = extract_tag(trimmed, "WhiteElo") {
                    white_elo = v.parse().unwrap_or(0);
                } else if let Some(v) = extract_tag(trimmed, "BlackElo") {
                    black_elo = v.parse().unwrap_or(0);
                } else if let Some(v) = extract_tag(trimmed, "Result") {
                    outcome = match v {
                        "1-0" => Some(1.0),
                        "1/2-1/2" => Some(0.5),
                        "0-1" => Some(0.0),
                        _ => None,
                    };
                } else if let Some(v) = extract_tag(trimmed, "FEN") {
                    custom_fen = Some(v.to_string());
                }
            } else if !trimmed.is_empty() {
                in_moves = true;
                movetext.push(' ');
                movetext.push_str(trimmed);
            }
        }
        if in_moves && samples.len() < max_positions {
            process_game(
                white_elo,
                black_elo,
                outcome,
                custom_fen.as_deref(),
                &movetext,
                &mut samples,
                &mut q_searcher,
                &mut games_parsed,
                &mut games_used,
            );
        }
        println!(
            "  Loaded {} quiet positions from {}",
            samples.len() - samples_before,
            path
        );
        if samples.len() >= max_positions {
            break;
        }
    }

    println!(
        "Scanned {} games across {} PGN file(s) -> used {} games (TWIC Elo >= {}) -> extracted {} unique qsearch-quiet positions (W-stm: {}, B-stm: {})",
        games_parsed,
        pgn_sources.len(),
        games_used,
        min_elo,
        samples.len(),
        white_stm_cnt,
        black_stm_cnt
    );
    samples
}

fn extract_tag<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    let prefix = format!("[{tag} \"");
    let rest = line.strip_prefix(&prefix)?;
    rest.strip_suffix("\"]")
}

fn initial_weights_vec() -> [f64; NUM_TEXEL_PARAMS] {
    let mut w = [0.0f64; NUM_TEXEL_PARAMS];
    for i in 0..5 {
        w[IDX_MG_VAL + i] = W::MG_VALUE[i] as f64;
        w[IDX_EG_VAL + i] = W::EG_VALUE[i] as f64;
    }
    for p in 0..6 {
        for sq in 0..64 {
            w[IDX_MG_PSQT + p * 64 + sq] = W::MG_PSQT[p][sq] as f64;
            w[IDX_EG_PSQT + p * 64 + sq] = W::EG_PSQT[p][sq] as f64;
        }
    }
    for r in 1..7 {
        w[IDX_PASS_MG + r - 1] = W::PASSED_PAWN_MG[r] as f64;
        w[IDX_PASS_EG + r - 1] = W::PASSED_PAWN_EG[r] as f64;
    }
    let scalars = [
        W::BISHOP_PAIR_MG,
        W::BISHOP_PAIR_EG,
        W::DOUBLED_MG,
        W::DOUBLED_EG,
        W::ISOLATED_MG,
        W::ISOLATED_EG,
        W::BACKWARD_MG,
        W::BACKWARD_EG,
        W::PHALANX_MG,
        W::PHALANX_EG,
        W::PROTECTED_MG,
        W::PROTECTED_EG,
        W::ROOK_OPEN_MG,
        W::ROOK_OPEN_EG,
        W::ROOK_SEMI_MG,
        W::ROOK_SEMI_EG,
        W::ROOK_7TH_MG,
        W::ROOK_7TH_EG,
        W::OUTPOST_MG,
        W::OUTPOST_EG,
        W::KING_SHIELD_MG,
        W::KING_OPEN_OWN_MG,
        W::KING_OPEN_BOTH_MG,
        W::THREAT_MINOR_MG,
        W::THREAT_MINOR_EG,
        W::THREAT_ROOK_MG,
        W::THREAT_ROOK_EG,
        W::THREAT_QUEEN_MG,
        W::THREAT_QUEEN_EG,
        W::MOB_KNIGHT_MG,
        W::MOB_KNIGHT_EG,
        W::MOB_BISHOP_MG,
        W::MOB_BISHOP_EG,
        W::MOB_ROOK_MG,
        W::MOB_ROOK_EG,
        W::MOB_QUEEN_MG,
        W::MOB_QUEEN_EG,
        W::ROOK_CONNECTED_MG,
        W::ROOK_CONNECTED_EG,
        W::ROOK_BEHIND_PASSER_MG,
        W::ROOK_BEHIND_PASSER_EG,
        W::BAD_BISHOP_FIXED_MG,
        W::BAD_BISHOP_FIXED_EG,
        W::BISHOP_TWO_FLANK_EG,
        W::KNIGHT_LOCKED_CENTER_MG,
        W::KNIGHT_LOCKED_CENTER_EG,
        W::BISHOP_OUTPOST_MG,
        W::BISHOP_OUTPOST_EG,
        W::BISHOP_LONG_DIAG_MG,
        W::QUEENSIDE_MAJ_MG,
        W::QUEENSIDE_MAJ_EG,
        W::QUEENSIDE_ADV_EG,
        W::CENTER_CTRL_MG,
        W::CENTER_DUO_MG,
        W::CENTER_SPACE_MG,
        W::KING_STORM_MG,
        W::KING_ADJ_OPEN_MG,
        W::KING_EXPOSURE_MG,
        W::KING_ACTIVE_EG,
        W::KING_PAWN_ATTACK_EG,
        W::THREAT_MINOR_ON_ROOK_MG,
        W::THREAT_MINOR_ON_ROOK_EG,
        W::THREAT_MINOR_ON_QUEEN_MG,
        W::THREAT_MINOR_ON_QUEEN_EG,
        W::THREAT_ROOK_ON_QUEEN_MG,
        W::THREAT_ROOK_ON_QUEEN_EG,
        W::HANGING_PIECE_MG,
        W::HANGING_PIECE_EG,
    ];
    for (i, &val) in scalars.iter().enumerate() {
        w[IDX_SCALAR + i] = val as f64;
    }
    w
}

#[inline(always)]
fn eval_trace(trace: &LinearTrace, w: &[f64; NUM_TEXEL_PARAMS]) -> f64 {
    let mut sum = trace.fixed_white_cp as f64;
    for &(idx, coeff) in &trace.features {
        sum += (coeff as f64) * w[idx as usize];
    }
    sum
}

#[inline(always)]
fn sigmoid(eval: f64, k: f64) -> f64 {
    1.0 / (1.0 + (-k * eval).exp())
}

fn dataset_mse(samples: &[Sample], w: &[f64; NUM_TEXEL_PARAMS], k: f64) -> f64 {
    let mut sum = 0.0;
    for s in samples {
        let p = sigmoid(eval_trace(&s.trace, w), k);
        let d = (s.outcome as f64) - p;
        sum += d * d;
    }
    sum / samples.len().max(1) as f64
}

fn find_optimal_k_from_pairs(evals: &[(f64, f64)]) -> f64 {
    let mse_for_k = |k: f64| -> f64 {
        let mut sum = 0.0;
        for &(ev, out) in evals {
            let p = sigmoid(ev, k);
            let d = out - p;
            sum += d * d;
        }
        sum / evals.len().max(1) as f64
    };

    let mut best_k = 0.0058f64;
    let mut best_err = f64::MAX;
    for step in 10..=60 {
        let k = (step as f64) * 0.0002;
        let err = mse_for_k(k);
        if err < best_err {
            best_err = err;
            best_k = k;
        }
    }
    let lo = ((best_k - 0.00025) * 100_000.0).round() as i32;
    let hi = ((best_k + 0.00025) * 100_000.0).round() as i32;
    for step in lo.max(150)..=hi.min(1500) {
        let k = (step as f64) * 0.00001;
        let err = mse_for_k(k);
        if err < best_err {
            best_err = err;
            best_k = k;
        }
    }
    best_k
}

fn find_optimal_k(samples: &[Sample], w: &[f64; NUM_TEXEL_PARAMS]) -> f64 {
    let evals: Vec<(f64, f64)> = samples
        .iter()
        .map(|s| (eval_trace(&s.trace, w), s.outcome as f64))
        .collect();
    find_optimal_k_from_pairs(&evals)
}

const SF19_DEFAULT_PATH: &str =
    "baselines/stockfish/stockfish/stockfish-windows-x86-64-universal.exe";
const SF19_CACHE_PATH: &str = "data/sf19_eval_cache.tsv";

fn load_sf19_cache(path: &str) -> HashMap<u64, (f64, f64)> {
    let mut map = HashMap::new();
    let Ok(file) = File::open(path) else {
        return map;
    };
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        let mut parts = line.split('\t');
        let (Some(h_s), Some(wdl_s), Some(cp_s)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if let (Ok(h), Ok(wdl), Ok(cp)) = (
            h_s.parse::<u64>(),
            wdl_s.parse::<f64>(),
            cp_s.parse::<f64>(),
        ) {
            map.insert(h, (wdl, cp));
        }
    }
    map
}

fn append_sf19_cache(path: &str, entries: &[(u64, f64, f64)]) {
    if entries.is_empty() {
        return;
    }
    if let Some(parent) = std::path::Path::new(path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        for &(h, wdl, cp) in entries {
            let _ = writeln!(file, "{h}\t{wdl:.6}\t{cp:.1}");
        }
    }
}

fn parse_sf_info_line(line: &str, black_to_move: bool) -> Option<(f64, f64)> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let mut cp_stm: Option<f64> = None;
    let mut wdl_stm: Option<(f64, f64, f64)> = None;
    let mut i = 0usize;
    while i < tokens.len() {
        if tokens[i] == "score" && i + 2 < tokens.len() {
            if tokens[i + 1] == "cp" {
                cp_stm = tokens[i + 2].parse::<f64>().ok();
                i += 3;
                continue;
            } else if tokens[i + 1] == "mate" {
                if let Ok(m) = tokens[i + 2].parse::<i32>() {
                    cp_stm = Some(if m > 0 { 1500.0 } else { -1500.0 });
                }
                i += 3;
                continue;
            }
        } else if tokens[i] == "wdl" && i + 3 < tokens.len() {
            if let (Ok(w), Ok(d), Ok(l)) = (
                tokens[i + 1].parse::<f64>(),
                tokens[i + 2].parse::<f64>(),
                tokens[i + 3].parse::<f64>(),
            ) {
                wdl_stm = Some((w, d, l));
                i += 4;
                continue;
            }
        }
        i += 1;
    }
    let (cp, (w, d, l)) = (cp_stm?, wdl_stm?);
    let total = (w + d + l).max(1.0);
    if black_to_move {
        Some(((l + 0.5 * d) / total, -cp))
    } else {
        Some(((w + 0.5 * d) / total, cp))
    }
}

/// Queries Stockfish 19 (with persistent disk cache) on quiet samples, blends WDL targets
/// with real game outcomes, and returns Stockfish's own cp-to-WDL scale `K_sf`.
fn distill_samples_with_stockfish(
    samples: &mut [Sample],
    sf_blend: f64,
    max_new: usize,
) -> Option<f64> {
    if sf_blend <= 0.0 || samples.is_empty() {
        return None;
    }
    let mut cache = load_sf19_cache(SF19_CACHE_PATH);
    let sf_path =
        std::env::var("SHAMATA_SF_PATH").unwrap_or_else(|_| SF19_DEFAULT_PATH.to_string());

    let uncached_indices: Vec<usize> = samples
        .iter()
        .enumerate()
        .filter(|(_, s)| !cache.contains_key(&s.hash))
        .map(|(i, _)| i)
        .collect();

    if max_new > 0 && !uncached_indices.is_empty() && std::path::Path::new(&sf_path).exists() {
        let step = (uncached_indices.len() / max_new).max(1);
        let to_eval: Vec<usize> = uncached_indices
            .into_iter()
            .step_by(step)
            .take(max_new)
            .collect();

        if let Ok(mut child) = Command::new(&sf_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            if let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) {
                let mut reader = BufReader::new(stdout);
                let _ = writeln!(stdin, "uci");
                let _ = writeln!(stdin, "setoption name Threads value 1");
                let _ = writeln!(stdin, "setoption name Hash value 32");
                let _ = writeln!(stdin, "setoption name UCI_ShowWDL value true");
                let _ = writeln!(stdin, "isready");
                let _ = stdin.flush();

                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 {
                    if line.trim() == "readyok" {
                        break;
                    }
                    line.clear();
                }

                let mut new_entries = Vec::with_capacity(to_eval.len());
                for idx in to_eval {
                    let fen = &samples[idx].fen;
                    let black_to_move = fen.split_whitespace().nth(1) == Some("b");
                    let _ = writeln!(stdin, "position fen {fen}");
                    let _ = writeln!(stdin, "go depth 6");
                    let _ = stdin.flush();

                    let mut last_parsed: Option<(f64, f64)> = None;
                    line.clear();
                    while reader.read_line(&mut line).unwrap_or(0) > 0 {
                        let trimmed = line.trim();
                        if trimmed.starts_with("info ") && trimmed.contains(" wdl ") {
                            if let Some(parsed) = parse_sf_info_line(trimmed, black_to_move) {
                                last_parsed = Some(parsed);
                            }
                        } else if trimmed.starts_with("bestmove ") {
                            break;
                        }
                        line.clear();
                    }
                    if let Some((wdl, cp)) = last_parsed {
                        let h = samples[idx].hash;
                        cache.insert(h, (wdl, cp));
                        new_entries.push((h, wdl, cp));
                    }
                }
                let _ = writeln!(stdin, "quit");
                let _ = stdin.flush();
                let _ = child.wait();
                append_sf19_cache(SF19_CACHE_PATH, &new_entries);
                println!(
                    "  Stockfish 19 evaluated {} new quiet positions (total cached: {})",
                    new_entries.len(),
                    cache.len()
                );
            }
        }
    }

    let mut distilled_count = 0usize;
    let mut sf_pairs = Vec::new();
    for s in samples.iter_mut() {
        if let Some(&(wdl, cp)) = cache.get(&s.hash) {
            s.outcome = ((1.0 - sf_blend) * (s.outcome as f64) + sf_blend * wdl) as f32;
            distilled_count += 1;
            if cp.abs() < 1400.0 {
                sf_pairs.push((cp, wdl));
            }
        }
    }

    if sf_pairs.len() >= 100 {
        let k_sf = find_optimal_k_from_pairs(&sf_pairs);
        println!(
            "  Stockfish 19 WDL distillation: {}/{} samples distilled (blend={:.2}) | K_sf={:.5}",
            distilled_count,
            samples.len(),
            sf_blend,
            k_sf
        );
        Some(k_sf)
    } else {
        None
    }
}

/// Exact L2 isotonic (Pool Adjacent Violators) projection enforcing:
/// `vals[0] >= min_first` and `vals[i] >= vals[i - 1] + min_step` for `i = 1..6`.
fn project_monotone_passers(vals: &mut [f64; 6], min_first: f64, min_step: f64) {
    let mut blk_sum = [0.0f64; 6];
    let mut blk_cnt = [0usize; 6];
    let mut n_blk = 0usize;
    for (i, &val) in vals.iter().enumerate() {
        let shifted = val - (i as f64) * min_step;
        blk_sum[n_blk] = shifted;
        blk_cnt[n_blk] = 1;
        n_blk += 1;
        while n_blk >= 2
            && (blk_sum[n_blk - 2] / blk_cnt[n_blk - 2] as f64)
                > (blk_sum[n_blk - 1] / blk_cnt[n_blk - 1] as f64)
        {
            blk_sum[n_blk - 2] += blk_sum[n_blk - 1];
            blk_cnt[n_blk - 2] += blk_cnt[n_blk - 1];
            n_blk -= 1;
        }
    }
    let mut idx = 0usize;
    for b in 0..n_blk {
        let avg = (blk_sum[b] / blk_cnt[b] as f64).max(min_first);
        for _ in 0..blk_cnt[b] {
            vals[idx] = avg + (idx as f64) * min_step;
            idx += 1;
        }
    }
}

/// Builds a clean, smooth classical GM `100 cp`-calibrated prior vector (eliminating legacy `0.17`
/// overfit PSQT artifacts such as `Ke1 > Kg1` or negative central 5th-rank endgame pawns) so L2
/// regularization pulls rare squares toward sound Grandmaster piece placement.
fn build_calibrated_prior() -> [f64; NUM_TEXEL_PARAMS] {
    let mut prior = initial_weights_vec();

    // 1. Standard 100 cp centipawn material priors
    prior[IDX_MG_VAL..IDX_MG_VAL + 5].copy_from_slice(&[100.0, 320.0, 330.0, 500.0, 950.0]);
    prior[IDX_EG_VAL..IDX_EG_VAL + 5].copy_from_slice(&[110.0, 320.0, 330.0, 525.0, 950.0]);

    // 2. Clean monotonic passed-pawn & strategic scalar priors
    prior[IDX_PASS_MG..IDX_PASS_MG + 6].copy_from_slice(&[4.0, 8.0, 16.0, 34.0, 62.0, 95.0]);
    prior[IDX_PASS_EG..IDX_PASS_EG + 6].copy_from_slice(&[12.0, 20.0, 36.0, 62.0, 100.0, 150.0]);

    let clean_scalars: [f64; 68] = [
        38.0, 92.0, // BISHOP_PAIR_MG, BISHOP_PAIR_EG
        -9.0, -10.0, // DOUBLED_MG, DOUBLED_EG
        -10.0, -15.0, // ISOLATED_MG, ISOLATED_EG
        -16.0, -15.0, // BACKWARD_MG, BACKWARD_EG
        8.0, 9.0, // PHALANX_MG, PHALANX_EG
        14.0, 12.0, // PROTECTED_MG, PROTECTED_EG
        24.0, 24.0, // ROOK_OPEN_MG, ROOK_OPEN_EG
        12.0, 22.0, // ROOK_SEMI_MG, ROOK_SEMI_EG
        16.0, 24.0, // ROOK_7TH_MG, ROOK_7TH_EG
        16.0, 18.0, // OUTPOST_MG, OUTPOST_EG
        10.0, -12.0, -22.0, // KING_SHIELD_MG, KING_OPEN_OWN_MG, KING_OPEN_BOTH_MG
        22.0, 24.0, // THREAT_MINOR_MG, THREAT_MINOR_EG
        42.0, 34.0, // THREAT_ROOK_MG, THREAT_ROOK_EG
        54.0, 44.0, // THREAT_QUEEN_MG, THREAT_QUEEN_EG
        4.0, 11.0, 5.0, 8.0, 2.0, 4.0, 1.0, 4.0, // MOB_* (unused linear fallbacks)
        7.0, 6.0, // ROOK_CONNECTED_MG, ROOK_CONNECTED_EG
        14.0, 26.0, // ROOK_BEHIND_PASSER_MG, ROOK_BEHIND_PASSER_EG
        -8.0, -13.0, // BAD_BISHOP_FIXED_MG, BAD_BISHOP_FIXED_EG
        22.0,  // BISHOP_TWO_FLANK_EG
        7.0, 10.0, // KNIGHT_LOCKED_CENTER_MG, KNIGHT_LOCKED_CENTER_EG
        15.0, 12.0, // BISHOP_OUTPOST_MG, BISHOP_OUTPOST_EG
        12.0, // BISHOP_LONG_DIAG_MG
        6.0, 14.0, 7.0, // QUEENSIDE_MAJ_MG, QUEENSIDE_MAJ_EG, QUEENSIDE_ADV_EG
        6.0, 12.0, 3.0, // CENTER_CTRL_MG, CENTER_DUO_MG, CENTER_SPACE_MG
        -12.0, -11.0, -4.0, // KING_STORM_MG, KING_ADJ_OPEN_MG, KING_EXPOSURE_MG
        10.0, 16.0, // KING_ACTIVE_EG, KING_PAWN_ATTACK_EG
        20.0, 18.0, // THREAT_MINOR_ON_ROOK_MG, THREAT_MINOR_ON_ROOK_EG
        28.0, 22.0, // THREAT_MINOR_ON_QUEEN_MG, THREAT_MINOR_ON_QUEEN_EG
        22.0, 18.0, // THREAT_ROOK_ON_QUEEN_MG, THREAT_ROOK_ON_QUEEN_EG
        26.0, 26.0, // HANGING_PIECE_MG, HANGING_PIECE_EG
    ];
    prior[IDX_SCALAR..IDX_SCALAR + 68].copy_from_slice(&clean_scalars);

    // 3. Classical GM Piece-Square Priors (row 0 = 8th rank .. row 7 = 1st rank, col 0..7 = a..h)
    #[rustfmt::skip]
    const PRIOR_MG_PSQT: [[i32; 64]; 6] = [
        // Pawn MG: central d4/e4/c4 & d5/e5 space wedges rewarded; natural starting shelter intact
        [
              0,   0,   0,   0,   0,   0,   0,   0,
             36,  44,  52,  60,  60,  52,  44,  36,
             14,  20,  28,  36,  36,  28,  20,  14,
              2,   6,  14,  22,  22,  14,   6,   2,
             -4,  -1,   8,  16,  16,   8,  -1,  -4,
             -6,  -3,   2,   4,   4,   2,  -3,  -6,
             -6,  -1,   2,  -6,  -6,   2,  -1,  -6,
              0,   0,   0,   0,   0,   0,   0,   0,
        ],
        // Knight MG: smooth central development (c3/f3 > d2/e2) & active outposts without +68 edge spikes
        [
            -42, -26, -16, -12, -12, -16, -26, -42,
            -24,  -8,   4,   8,   8,   4,  -8, -24,
            -10,   8,  20,  24,  24,  20,   8, -10,
             -4,  12,  24,  30,  30,  24,  12,  -4,
             -6,  10,  20,  26,  26,  20,  10,  -6,
            -12,   4,  14,  16,  16,  14,   4, -12,
            -24, -10,   0,   3,   3,   0, -10, -24,
            -36, -22, -14, -12, -12, -14, -22, -36,
        ],
        // Bishop MG: respects fianchetto (b2/g2), Ruy/QGD prophylaxis (e2/d2/b3), and central diagonals
        [
            -22, -12, -10,  -8,  -8, -10, -12, -22,
            -14,  -2,   4,   6,   6,   4,  -2, -14,
             -8,   6,  12,  14,  14,  12,   6,  -8,
             -4,  10,  14,  18,  18,  14,  10,  -4,
             -4,   8,  14,  18,  18,  14,   8,  -4,
             -6,  12,  10,  12,  12,  10,  12,  -6,
             -8,  12,   4,   6,   6,   4,  12,  -8,
            -18, -10, -10, -10, -10, -10, -10, -18,
        ],
        // Rook MG: central back-rank files (c1/d1/e1/f1) & 7th-rank invasion
        [
             12,  14,  18,  22,  22,  18,  14,  12,
             16,  20,  24,  26,  26,  24,  20,  16,
             -4,   4,   8,  10,  10,   8,   4,  -4,
            -10,  -4,   2,   6,   6,   2,  -4, -10,
            -12,  -6,   0,   4,   4,   0,  -6, -12,
            -12,  -6,  -2,   2,   2,  -2,  -6, -12,
            -10,  -4,   0,   4,   4,   0,  -4, -10,
             -8,  -4,   5,  11,  11,   7,  -4,  -8,
        ],
        // Queen MG: flexible 2nd/3rd-rank development (Qc2/Qd2/Qe2/Qf3); avoids premature MG queen raids
        [
            -10,  -6,  -2,   2,   2,  -2,  -6, -10,
             -8,  -2,   2,   4,   4,   2,  -2,  -8,
             -6,   2,   6,   8,   8,   6,   2,  -6,
             -4,   4,   8,  10,  10,   8,   4,  -4,
             -4,   4,   8,  10,  10,   8,   4,  -4,
             -4,   6,   8,  10,  10,   8,   6,  -4,
             -4,   4,   8,   8,   8,   8,   4,  -4,
             -8,  -4,  -2,   4,   4,  -2,  -4,  -8,
        ],
        // King MG: strong castled safety on g1/h1 & b1/c1; penalizes uncastled center (e1/d1/f1) & king walks
        [
            -48, -44, -48, -56, -56, -48, -44, -48,
            -44, -40, -44, -52, -52, -44, -40, -44,
            -38, -36, -42, -50, -50, -42, -36, -38,
            -32, -30, -36, -46, -46, -36, -30, -32,
            -26, -24, -30, -40, -40, -30, -24, -26,
            -16, -14, -22, -32, -32, -22, -14, -16,
              4,  10,  -4, -24, -24, -14,  12,   6,
             14,  28,  22, -18, -14, -16,  30,  18,
        ],
    ];

    #[rustfmt::skip]
    const PRIOR_EG_PSQT: [[i32; 64]; 6] = [
        // Pawn EG: strictly smooth rank progression toward promotion
        [
              0,   0,   0,   0,   0,   0,   0,   0,
             68,  70,  72,  74,  74,  72,  70,  68,
             36,  38,  40,  42,  42,  40,  38,  36,
             14,  16,  18,  20,  20,  18,  16,  14,
              2,   4,   6,   8,   8,   6,   4,   2,
             -6,  -4,  -2,  -2,  -2,  -2,  -4,  -6,
            -10,  -8,  -6,  -6,  -6,  -6,  -8, -10,
              0,   0,   0,   0,   0,   0,   0,   0,
        ],
        // Knight EG: centralized endgame knight
        [
            -36, -24, -16, -12, -12, -16, -24, -36,
            -22, -10,   2,   8,   8,   2, -10, -22,
            -12,   4,  16,  20,  20,  16,   4, -12,
             -8,   8,  20,  26,  26,  20,   8,  -8,
             -8,   8,  20,  26,  26,  20,   8,  -8,
            -12,   4,  14,  18,  18,  14,   4, -12,
            -22, -10,   0,   4,   4,   0, -10, -22,
            -34, -22, -14, -10, -10, -14, -22, -34,
        ],
        // Bishop EG: central long-diagonal control
        [
            -18, -12,  -8,  -6,  -6,  -8, -12, -18,
            -12,  -2,   4,   6,   6,   4,  -2, -12,
             -8,   4,  12,  14,  14,  12,   4,  -8,
             -6,   6,  14,  18,  18,  14,   6,  -6,
             -6,   6,  14,  18,  18,  14,   6,  -6,
             -8,   4,  10,  14,  14,  10,   4,  -8,
            -12,  -2,   2,   6,   6,   2,  -2, -12,
            -18, -12,  -8,  -6,  -6,  -8, -12, -18,
        ],
        // Rook EG: active 6th-8th rank rooks over passive 1st-2nd rank defense
        [
             12,  14,  16,  18,  18,  16,  14,  12,
             14,  16,  18,  20,  20,  18,  16,  14,
              8,  10,  12,  14,  14,  12,  10,   8,
              4,   6,   8,  10,  10,   8,   6,   4,
              0,   2,   4,   6,   6,   4,   2,   0,
             -6,  -4,  -2,   0,   0,  -2,  -4,  -6,
            -10,  -8,  -6,  -4,  -4,  -6,  -8, -10,
            -10,  -8,  -4,  -2,  -2,  -4,  -8, -10,
        ],
        // Queen EG: strong central dominance
        [
            -18, -10,  -4,   0,   0,  -4, -10, -18,
            -10,   4,  12,  16,  16,  12,   4, -10,
             -4,  10,  20,  24,  24,  20,  10,  -4,
              0,  14,  24,  30,  30,  24,  14,   0,
              0,  14,  24,  30,  30,  24,  14,   0,
             -6,   8,  16,  20,  20,  16,   8,  -6,
            -14,  -2,   4,   8,   8,   4,  -2, -14,
            -22, -14,  -8,  -4,  -4,  -8, -14, -22,
        ],
        // King EG: active central fighting piece
        [
            -38, -26, -18, -14, -14, -18, -26, -38,
            -22,  -6,   6,  12,  12,   6,  -6, -22,
            -14,   6,  20,  26,  26,  20,   6, -14,
            -10,  12,  26,  34,  34,  26,  12, -10,
            -10,  12,  26,  34,  34,  26,  12, -10,
            -14,   6,  18,  24,  24,  18,   6, -14,
            -24,  -8,   2,   8,   8,   2,  -8, -24,
            -38, -26, -18, -14, -14, -18, -26, -38,
        ],
    ];

    for p in 0..6 {
        for sq in 0..64 {
            prior[IDX_MG_PSQT + p * 64 + sq] = PRIOR_MG_PSQT[p][sq] as f64;
            prior[IDX_EG_PSQT + p * 64 + sq] = PRIOR_EG_PSQT[p][sq] as f64;
        }
    }

    // Zero-center priors under exact gauge projection
    apply_calibration_constraints(&mut prior);
    prior[IDX_MG_VAL] = 100.0;
    prior
}

/// Projects PSQT mean offsets into `MG_VALUE`/`EG_VALUE` (preserving `VAL + PSQT` invariants),
/// anchors `MG_VALUE[Pawn] ≈ 100 cp`, caps non-King left-right PSQT discrepancy, and enforces
/// isotonic passed-pawn monotonicity and strategic sign semantics.
fn apply_calibration_constraints(w: &mut [f64; NUM_TEXEL_PARAMS]) {
    // 1. Pawn valid-rank boundaries & core-rank (ranks 2..5 = rows 3..=6) zero-mean gauge projection
    for sq in 0..8 {
        w[IDX_MG_PSQT + sq] = 0.0;
        w[IDX_MG_PSQT + 56 + sq] = 0.0;
        w[IDX_EG_PSQT + sq] = 0.0;
        w[IDX_EG_PSQT + 56 + sq] = 0.0;
    }
    let pawn_mg_mean: f64 = w[IDX_MG_PSQT + 24..IDX_MG_PSQT + 56].iter().sum::<f64>() / 32.0;
    for sq in 8..56 {
        w[IDX_MG_PSQT + sq] -= pawn_mg_mean;
    }
    w[IDX_MG_VAL] = (w[IDX_MG_VAL] + pawn_mg_mean).clamp(98.0, 102.0);

    let pawn_eg_mean: f64 = w[IDX_EG_PSQT + 24..IDX_EG_PSQT + 56].iter().sum::<f64>() / 32.0;
    for sq in 8..56 {
        w[IDX_EG_PSQT + sq] -= pawn_eg_mean;
    }
    w[IDX_EG_VAL] = (w[IDX_EG_VAL] + pawn_eg_mean).clamp(100.0, 130.0);

    // 2. Non-pawn pieces (Knight, Bishop, Rook, Queen): exact 64-square zero-mean PSQT projection into MG_VALUE / EG_VALUE
    let mg_bounds = [
        (270.0, 380.0),
        (280.0, 395.0),
        (440.0, 580.0),
        (860.0, 1060.0),
    ];
    let eg_bounds = [
        (270.0, 380.0),
        (280.0, 395.0),
        (460.0, 610.0),
        (880.0, 1080.0),
    ];
    for p in 1..5 {
        let pm = IDX_MG_PSQT + p * 64;
        let mean_mg: f64 = w[pm..pm + 64].iter().sum::<f64>() / 64.0;
        for sq in 0..64 {
            w[pm + sq] -= mean_mg;
        }
        let (mlo, mhi) = mg_bounds[p - 1];
        w[IDX_MG_VAL + p] = (w[IDX_MG_VAL + p] + mean_mg).clamp(mlo, mhi);

        let pe = IDX_EG_PSQT + p * 64;
        let mean_eg: f64 = w[pe..pe + 64].iter().sum::<f64>() / 64.0;
        for sq in 0..64 {
            w[pe + sq] -= mean_eg;
        }
        let (elo, ehi) = eg_bounds[p - 1];
        w[IDX_EG_VAL + p] = (w[IDX_EG_VAL + p] + mean_eg).clamp(elo, ehi);
    }

    // Zero-center King PSQTs (constant cancels between both Kings)
    for base in [IDX_MG_PSQT + 5 * 64, IDX_EG_PSQT + 5 * 64] {
        let km: f64 = w[base..base + 64].iter().sum::<f64>() / 64.0;
        for sq in 0..64 {
            w[base + sq] -= km;
        }
    }

    // 3. Exact left-right mirror symmetry on non-King PSQTs (Pawn, Knight, Bishop, Rook, Queen)
    for p in 0..5 {
        for row in 0..8 {
            if p == 0 && (row == 0 || row == 7) {
                continue;
            }
            for col in 0..4 {
                let l_mg = IDX_MG_PSQT + p * 64 + row * 8 + col;
                let r_mg = IDX_MG_PSQT + p * 64 + row * 8 + (7 - col);
                let avg_mg = 0.5 * (w[l_mg] + w[r_mg]);
                w[l_mg] = avg_mg;
                w[r_mg] = avg_mg;

                let l_eg = IDX_EG_PSQT + p * 64 + row * 8 + col;
                let r_eg = IDX_EG_PSQT + p * 64 + row * 8 + (7 - col);
                let avg_eg = 0.5 * (w[l_eg] + w[r_eg]);
                w[l_eg] = avg_eg;
                w[r_eg] = avg_eg;
            }
        }
    }

    // 4. Monotonically increasing passed pawn bonuses via exact L2 isotonic PAVA projection
    let mut pass_mg = [0.0f64; 6];
    let mut pass_eg = [0.0f64; 6];
    pass_mg.copy_from_slice(&w[IDX_PASS_MG..IDX_PASS_MG + 6]);
    pass_eg.copy_from_slice(&w[IDX_PASS_EG..IDX_PASS_EG + 6]);
    project_monotone_passers(&mut pass_mg, 2.0, 3.0);
    project_monotone_passers(&mut pass_eg, 8.0, 8.0);
    w[IDX_PASS_MG..IDX_PASS_MG + 6].copy_from_slice(&pass_mg);
    w[IDX_PASS_EG..IDX_PASS_EG + 6].copy_from_slice(&pass_eg);

    // 5. Preserve strategic sign semantics for scalar bonuses and penalties
    for &idx in &[
        0, 1, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32,
        33, 34, 35, 36, 37, 38, 39, 40, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 58, 59, 60,
        61, 62, 63, 64, 65, 66, 67,
    ] {
        w[IDX_SCALAR + idx] = w[IDX_SCALAR + idx].max(0.0);
    }
    w[IDX_SCALAR + 18] = w[IDX_SCALAR + 18].max(16.0); // OUTPOST_MG (true unassailable knight outpost)
    w[IDX_SCALAR + 20] = w[IDX_SCALAR + 20].max(8.0); // KING_SHIELD_MG
    w[IDX_SCALAR + 37] = w[IDX_SCALAR + 37].max(4.0); // ROOK_CONNECTED_MG
    w[IDX_SCALAR + 52] = w[IDX_SCALAR + 52].max(3.0); // CENTER_CTRL_MG
    w[IDX_SCALAR + 54] = w[IDX_SCALAR + 54].max(2.0); // CENTER_SPACE_MG
                                                      // Preserve natural piece-value LPDO threat hierarchy (NxQ on attacker's turn is filtered out by qsearch)
    w[IDX_SCALAR + 62] = w[IDX_SCALAR + 62].max(w[IDX_SCALAR + 60] + 6.0); // THREAT_MINOR_ON_QUEEN_MG
    w[IDX_SCALAR + 63] = w[IDX_SCALAR + 63].max(w[IDX_SCALAR + 61] + 4.0); // THREAT_MINOR_ON_QUEEN_EG
    for &idx in &[2, 3, 4, 5, 6, 7, 21, 22, 41, 42, 55, 56, 57] {
        w[IDX_SCALAR + idx] = w[IDX_SCALAR + idx].min(0.0);
    }
}

fn write_eval_weights_file(w: &[f64; NUM_TEXEL_PARAMS], path: &str) {
    let mut f = File::create(path).expect("failed to create eval_weights.rs");
    let r = |x: f64| x.round() as i32;

    writeln!(
        f,
        "//! Texel-tuned evaluation weights for Shamata (trained on TWIC 2026 GM games)."
    )
    .unwrap();
    writeln!(f).unwrap();
    writeln!(
        f,
        "pub const MG_VALUE: [i32; 6] = [{}, {}, {}, {}, {}, 0];",
        r(w[0]),
        r(w[1]),
        r(w[2]),
        r(w[3]),
        r(w[4])
    )
    .unwrap();
    writeln!(
        f,
        "pub const EG_VALUE: [i32; 6] = [{}, {}, {}, {}, {}, 0];",
        r(w[5]),
        r(w[6]),
        r(w[7]),
        r(w[8]),
        r(w[9])
    )
    .unwrap();
    writeln!(f).unwrap();

    let scalar_names = [
        "BISHOP_PAIR_MG",
        "BISHOP_PAIR_EG",
        "DOUBLED_MG",
        "DOUBLED_EG",
        "ISOLATED_MG",
        "ISOLATED_EG",
        "BACKWARD_MG",
        "BACKWARD_EG",
        "PHALANX_MG",
        "PHALANX_EG",
        "PROTECTED_MG",
        "PROTECTED_EG",
        "ROOK_OPEN_MG",
        "ROOK_OPEN_EG",
        "ROOK_SEMI_MG",
        "ROOK_SEMI_EG",
        "ROOK_7TH_MG",
        "ROOK_7TH_EG",
        "OUTPOST_MG",
        "OUTPOST_EG",
        "KING_SHIELD_MG",
        "KING_OPEN_OWN_MG",
        "KING_OPEN_BOTH_MG",
        "THREAT_MINOR_MG",
        "THREAT_MINOR_EG",
        "THREAT_ROOK_MG",
        "THREAT_ROOK_EG",
        "THREAT_QUEEN_MG",
        "THREAT_QUEEN_EG",
        "MOB_KNIGHT_MG",
        "MOB_KNIGHT_EG",
        "MOB_BISHOP_MG",
        "MOB_BISHOP_EG",
        "MOB_ROOK_MG",
        "MOB_ROOK_EG",
        "MOB_QUEEN_MG",
        "MOB_QUEEN_EG",
        "ROOK_CONNECTED_MG",
        "ROOK_CONNECTED_EG",
        "ROOK_BEHIND_PASSER_MG",
        "ROOK_BEHIND_PASSER_EG",
        "BAD_BISHOP_FIXED_MG",
        "BAD_BISHOP_FIXED_EG",
        "BISHOP_TWO_FLANK_EG",
        "KNIGHT_LOCKED_CENTER_MG",
        "KNIGHT_LOCKED_CENTER_EG",
        "BISHOP_OUTPOST_MG",
        "BISHOP_OUTPOST_EG",
        "BISHOP_LONG_DIAG_MG",
        "QUEENSIDE_MAJ_MG",
        "QUEENSIDE_MAJ_EG",
        "QUEENSIDE_ADV_EG",
        "CENTER_CTRL_MG",
        "CENTER_DUO_MG",
        "CENTER_SPACE_MG",
        "KING_STORM_MG",
        "KING_ADJ_OPEN_MG",
        "KING_EXPOSURE_MG",
        "KING_ACTIVE_EG",
        "KING_PAWN_ATTACK_EG",
        "THREAT_MINOR_ON_ROOK_MG",
        "THREAT_MINOR_ON_ROOK_EG",
        "THREAT_MINOR_ON_QUEEN_MG",
        "THREAT_MINOR_ON_QUEEN_EG",
        "THREAT_ROOK_ON_QUEEN_MG",
        "THREAT_ROOK_ON_QUEEN_EG",
        "HANGING_PIECE_MG",
        "HANGING_PIECE_EG",
    ];
    for (i, name) in scalar_names.iter().enumerate() {
        writeln!(f, "pub const {name}: i32 = {};", r(w[IDX_SCALAR + i])).unwrap();
    }
    writeln!(f, "pub const TEMPO: i32 = {};", W::TEMPO).unwrap();
    writeln!(f).unwrap();

    writeln!(
        f,
        "pub const PASSED_PAWN_MG: [i32; 8] = [0, {}, {}, {}, {}, {}, {}, 0];",
        r(w[IDX_PASS_MG]),
        r(w[IDX_PASS_MG + 1]),
        r(w[IDX_PASS_MG + 2]),
        r(w[IDX_PASS_MG + 3]),
        r(w[IDX_PASS_MG + 4]),
        r(w[IDX_PASS_MG + 5])
    )
    .unwrap();
    writeln!(
        f,
        "pub const PASSED_PAWN_EG: [i32; 8] = [0, {}, {}, {}, {}, {}, {}, 0];",
        r(w[IDX_PASS_EG]),
        r(w[IDX_PASS_EG + 1]),
        r(w[IDX_PASS_EG + 2]),
        r(w[IDX_PASS_EG + 3]),
        r(w[IDX_PASS_EG + 4]),
        r(w[IDX_PASS_EG + 5])
    )
    .unwrap();
    writeln!(f).unwrap();

    for (name, base) in [("MG_PSQT", IDX_MG_PSQT), ("EG_PSQT", IDX_EG_PSQT)] {
        writeln!(f, "#[rustfmt::skip]").unwrap();
        writeln!(f, "pub const {name}: [[i32; 64]; 6] = [").unwrap();
        for p in 0..6 {
            writeln!(f, "    [").unwrap();
            for row in 0..8 {
                write!(f, "       ").unwrap();
                for col in 0..8 {
                    let sq = row * 8 + col;
                    let val = if p == 0 && (row == 0 || row == 7) {
                        0
                    } else {
                        r(w[base + p * 64 + sq])
                    };
                    write!(f, " {:4},", val).unwrap();
                }
                writeln!(f).unwrap();
            }
            writeln!(f, "    ],").unwrap();
        }
        writeln!(f, "];\n").unwrap();
    }
}

fn main() {
    shamata::attacks::init_attacks();
    let args: Vec<String> = std::env::args().collect();
    let min_elo: u16 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(2600);
    let max_positions: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(120_000);
    let epochs: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(300);

    let t0 = Instant::now();
    let mut samples = load_twic_samples(min_elo, max_positions);
    if samples.len() < 1000 {
        eprintln!("Not enough samples ({}) to tune safely.", samples.len());
        return;
    }

    let sf_blend: f64 = std::env::var("SHAMATA_SF_BLEND")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.50);
    let sf_max_new: usize = std::env::var("SHAMATA_SF_MAX_NEW")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4000);
    let sf_k_opt = distill_samples_with_stockfish(&mut samples, sf_blend, sf_max_new);

    // Split 90% train / 10% validation by game (no same-game ply leakage between train and val)
    let mut train = Vec::with_capacity(samples.len() * 9 / 10 + 16);
    let mut val = Vec::with_capacity(samples.len() / 10 + 16);
    for s in samples {
        if s.is_val {
            val.push(s);
        } else {
            train.push(s);
        }
    }

    let prior = build_calibrated_prior();
    let mut w = prior;
    let k = sf_k_opt.unwrap_or_else(|| find_optimal_k(&train, &w));
    let init_train = dataset_mse(&train, &w, k);
    let init_val = dataset_mse(&val, &w, k);
    println!(
        "Split: {} train / {} val | Optimal K = {:.5} | Calibrated Prior MSE -> Train: {:.6}, Val: {:.6} (loaded in {:.2}s)",
        train.len(),
        val.len(),
        k,
        init_train,
        init_val,
        t0.elapsed().as_secs_f64()
    );

    // Adam optimizer with frequency-aware L2 prior regularization + non-King PSQT symmetry regularization
    let mut feat_freq = [0.0f64; NUM_TEXEL_PARAMS];
    for s in &train {
        for &(idx, coeff) in &s.trace.features {
            if coeff != 0.0 {
                feat_freq[idx as usize] += 1.0;
            }
        }
    }
    // Share effective observation counts across left-right mirror squares for non-King PSQTs
    for base in [IDX_MG_PSQT, IDX_EG_PSQT] {
        for p in 0..5 {
            for row in 0..8 {
                if p == 0 && (row == 0 || row == 7) {
                    continue;
                }
                for col in 0..4 {
                    let l = base + p * 64 + row * 8 + col;
                    let r = base + p * 64 + row * 8 + (7 - col);
                    let shared = 0.5 * (feat_freq[l] + feat_freq[r]);
                    feat_freq[l] = shared;
                    feat_freq[r] = shared;
                }
            }
        }
    }

    let mut m = [0.0f64; NUM_TEXEL_PARAMS];
    let mut v = [0.0f64; NUM_TEXEL_PARAMS];
    let beta1 = 0.9f64;
    let beta2 = 0.999f64;
    let eps = 1e-8f64;
    let n_inv = 1.0 / train.len() as f64;

    // Anchor MG_VALUE[Pawn] = 100.0 cp as the true centipawn currency unit and lock K on the Stockfish/100cp scale
    w[IDX_MG_VAL] = 100.0;
    apply_calibration_constraints(&mut w);
    let k = sf_k_opt.unwrap_or_else(|| find_optimal_k(&train, &w));
    let prior_val_initial = dataset_mse(&val, &w, k);
    let mut best_val = prior_val_initial;
    let mut best_w = w;
    let mut best_epoch = 0usize;

    // Average ~15 sampled plies per game -> scale Bayesian prior in independent GM game units
    let plies_per_game = 15.0f64;
    let game_curv = plies_per_game * 0.10 * k * k * n_inv;
    let global_prior_lambda = 40.0 * game_curv;
    let psqt_prior_lambda = 220.0 * game_curv;

    for epoch in 1..=epochs {
        let lr = if epoch <= 80 {
            0.08
        } else if epoch <= 180 {
            0.035
        } else {
            0.015
        };
        let mut grad = [0.0f64; NUM_TEXEL_PARAMS];

        for s in &train {
            let ev = eval_trace(&s.trace, &w);
            let p = sigmoid(ev, k);
            let d = p - (s.outcome as f64);
            let common = 2.0 * d * p * (1.0 - p) * k * n_inv;
            for &(idx, coeff) in &s.trace.features {
                grad[idx as usize] += common * (coeff as f64);
            }
        }

        // Tie left-right gradients on non-King PSQTs (halves noisy PSQT degrees of freedom & enforces L/R symmetry)
        for base in [IDX_MG_PSQT, IDX_EG_PSQT] {
            for p in 0..5 {
                for row in 0..8 {
                    if p == 0 && (row == 0 || row == 7) {
                        continue;
                    }
                    for col in 0..4 {
                        let l = base + p * 64 + row * 8 + col;
                        let r = base + p * 64 + row * 8 + (7 - col);
                        let g_sym = 0.5 * (grad[l] + grad[r]);
                        grad[l] = g_sym;
                        grad[r] = g_sym;
                    }
                }
            }
        }

        for i in 0..NUM_TEXEL_PARAMS {
            if feat_freq[i] > 0.0 {
                let is_psqt = (IDX_MG_PSQT..IDX_PASS_MG).contains(&i);
                let lam = if is_psqt {
                    psqt_prior_lambda
                } else {
                    global_prior_lambda
                };
                grad[i] += lam * (w[i] - prior[i]);
            }
        }

        // Orthogonalize PSQT gradients against MG_VALUE / EG_VALUE so Adam moments never fight the gauge projection
        grad[IDX_MG_VAL] = 0.0; // MG Pawn is strictly anchored to 100 cp
        grad[IDX_MG_PSQT..IDX_MG_PSQT + 8].fill(0.0);
        grad[IDX_MG_PSQT + 56..IDX_MG_PSQT + 64].fill(0.0);
        grad[IDX_EG_PSQT..IDX_EG_PSQT + 8].fill(0.0);
        grad[IDX_EG_PSQT + 56..IDX_EG_PSQT + 64].fill(0.0);

        let pawn_mg_g_mean: f64 =
            grad[IDX_MG_PSQT + 24..IDX_MG_PSQT + 56].iter().sum::<f64>() / 32.0;
        for sq in 8..56 {
            grad[IDX_MG_PSQT + sq] -= pawn_mg_g_mean;
        }
        let pawn_eg_g_mean: f64 =
            grad[IDX_EG_PSQT + 24..IDX_EG_PSQT + 56].iter().sum::<f64>() / 32.0;
        for sq in 8..56 {
            grad[IDX_EG_PSQT + sq] -= pawn_eg_g_mean;
        }
        for p in 1..5 {
            let pm = IDX_MG_PSQT + p * 64;
            let gm: f64 = grad[pm..pm + 64].iter().sum::<f64>() / 64.0;
            for sq in 0..64 {
                grad[pm + sq] -= gm;
            }
            let pe = IDX_EG_PSQT + p * 64;
            let ge: f64 = grad[pe..pe + 64].iter().sum::<f64>() / 64.0;
            for sq in 0..64 {
                grad[pe + sq] -= ge;
            }
        }

        let b1_corr = 1.0 - beta1.powi(epoch as i32);
        let b2_corr = 1.0 - beta2.powi(epoch as i32);

        for i in 1..NUM_TEXEL_PARAMS {
            if feat_freq[i] == 0.0 {
                w[i] = prior[i];
                continue;
            }
            let g = grad[i];
            m[i] = beta1 * m[i] + (1.0 - beta1) * g;
            v[i] = beta2 * v[i] + (1.0 - beta2) * g * g;
            let m_hat = m[i] / b1_corr;
            let v_hat = v[i] / b2_corr;
            // Dampen Adam unit steps on rare squares (<60 observations) so 1-game squares never jump
            let freq_conf = feat_freq[i] / (feat_freq[i] + 60.0);
            let step_lr = if (IDX_MG_PSQT..IDX_PASS_MG).contains(&i) {
                lr * 0.45 * freq_conf
            } else {
                lr * freq_conf
            };
            w[i] -= step_lr * m_hat / (v_hat.sqrt() + eps);
        }
        w[IDX_MG_VAL] = 100.0;

        apply_calibration_constraints(&mut w);
        w[IDX_MG_VAL] = 100.0;

        let vl = dataset_mse(&val, &w, k);
        if vl < best_val {
            best_val = vl;
            best_w = w;
            best_epoch = epoch;
        }
        if epoch % 50 == 0 || epoch == epochs {
            let tr = dataset_mse(&train, &w, k);
            println!(
                "Epoch {:3}/{epochs} (K={:.5}) | Train MSE: {:.6} | Val MSE: {:.6} (Best: {:.6} @ ep {})",
                epoch, k, tr, vl, best_val, best_epoch
            );
        }
    }

    let prior_val_at_final_k = dataset_mse(&val, &prior, k);

    let mut max_mg_asym = 0i32;
    let mut max_eg_asym = 0i32;
    for p in 0..5 {
        for row in 0..8 {
            if p == 0 && (row == 0 || row == 7) {
                continue;
            }
            for col in 0..4 {
                let dm = (best_w[IDX_MG_PSQT + p * 64 + row * 8 + col].round() as i32
                    - best_w[IDX_MG_PSQT + p * 64 + row * 8 + (7 - col)].round() as i32)
                    .abs();
                let de = (best_w[IDX_EG_PSQT + p * 64 + row * 8 + col].round() as i32
                    - best_w[IDX_EG_PSQT + p * 64 + row * 8 + (7 - col)].round() as i32)
                    .abs();
                max_mg_asym = max_mg_asym.max(dm);
                max_eg_asym = max_eg_asym.max(de);
            }
        }
    }

    println!(
        "=== Texel Tuning Complete in {:.2}s (Final K = {:.5}, Best Epoch = {}) ===",
        t0.elapsed().as_secs_f64(),
        k,
        best_epoch
    );
    println!(
        "Val MSE: Prior = {:.6} -> Tuned = {:.6} ({:+.4}% vs Prior)",
        prior_val_at_final_k,
        best_val,
        (best_val - prior_val_at_final_k) / prior_val_at_final_k * 100.0
    );
    println!(
        "Tuned Material MG: [{:.0}, {:.0}, {:.0}, {:.0}, {:.0}] | EG: [{:.0}, {:.0}, {:.0}, {:.0}, {:.0}]",
        best_w[0], best_w[1], best_w[2], best_w[3], best_w[4],
        best_w[5], best_w[6], best_w[7], best_w[8], best_w[9]
    );
    println!(
        "Tuned PassedMG: [{:.0}, {:.0}, {:.0}, {:.0}, {:.0}, {:.0}] | PassedEG: [{:.0}, {:.0}, {:.0}, {:.0}, {:.0}, {:.0}]",
        best_w[IDX_PASS_MG], best_w[IDX_PASS_MG + 1], best_w[IDX_PASS_MG + 2],
        best_w[IDX_PASS_MG + 3], best_w[IDX_PASS_MG + 4], best_w[IDX_PASS_MG + 5],
        best_w[IDX_PASS_EG], best_w[IDX_PASS_EG + 1], best_w[IDX_PASS_EG + 2],
        best_w[IDX_PASS_EG + 3], best_w[IDX_PASS_EG + 4], best_w[IDX_PASS_EG + 5]
    );
    println!(
        "Tuned LPDO MG/EG: MinorOnRook=({:.0},{:.0}) MinorOnQueen=({:.0},{:.0}) RookOnQueen=({:.0},{:.0}) Hanging=({:.0},{:.0}) | Max non-King PSQT L/R asym: MG={}cp, EG={}cp",
        best_w[IDX_SCALAR + 60], best_w[IDX_SCALAR + 61],
        best_w[IDX_SCALAR + 62], best_w[IDX_SCALAR + 63],
        best_w[IDX_SCALAR + 64], best_w[IDX_SCALAR + 65],
        best_w[IDX_SCALAR + 66], best_w[IDX_SCALAR + 67],
        max_mg_asym, max_eg_asym
    );

    if best_val < prior_val_at_final_k {
        write_eval_weights_file(&best_w, "src/eval_weights.rs");
        println!("Wrote tuned weights to src/eval_weights.rs");
    } else {
        println!("No Val MSE improvement over prior ({best_val:.6} >= {prior_val_at_final_k:.6}); keeping existing src/eval_weights.rs");
    }
}
