//! High-speed Adam Texel Evaluation Tuner trained on real TWIC Grandmaster PGN databases.
//!
//! Usage:
//!   texel_tuner [min_elo] [max_positions] [epochs]

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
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
        if tok.starts_with('$')
            || tok == "1-0"
            || tok == "0-1"
            || tok == "1/2-1/2"
            || tok == "*"
        {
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
    trace: LinearTrace,
    outcome: f32,
}

fn load_twic_samples(min_elo: u16, max_positions: usize) -> Vec<Sample> {
    let mut pgn_files: Vec<String> = fs::read_dir("data")
        .expect("data/ directory missing")
        .filter_map(|e| e.ok())
        .map(|e| e.path().to_string_lossy().to_string())
        .filter(|p| p.ends_with(".pgn"))
        .collect();
    pgn_files.sort();

    let tt = TranspositionTable::new(4);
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
    let mut games_parsed = 0usize;
    let mut games_used = 0usize;

    for path in &pgn_files {
        let Ok(file) = File::open(path) else { continue };
        let reader = BufReader::new(file);

        let mut white_elo: u16 = 0;
        let mut black_elo: u16 = 0;
        let mut outcome: Option<f32> = None;
        let mut custom_fen: Option<String> = None;
        let mut movetext = String::new();
        let mut in_moves = false;

        let process_game = |w_elo: u16,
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
            if w_elo < min_elo || b_elo < min_elo || mt.trim().is_empty() {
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
            *games_used += 1;

            for (ply, tok) in tokens.iter().enumerate() {
                let Some(mv) = parse_san_move(&mut board, tok) else {
                    break;
                };
                // Sample every 2nd ply from ply 20..=120 (move 10+) on quiet, non-check positions
                if ply >= 20
                    && ply <= 120
                    && ply % 2 == 0
                    && !board.in_check(board.side)
                    && !mv.is_capture()
                    && !mv.is_promotion()
                    && samples.len() < max_positions
                {
                    let stat = evaluate_fast(&board, &weights);
                    let qv = q_searcher.qsearch_eval(&mut board);
                    if qv.abs() < 1500 && (qv - stat).abs() < 30 {
                        samples.push(Sample {
                            trace: extract_linear_trace(&board),
                            outcome: res,
                        });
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
        if samples.len() >= max_positions {
            break;
        }
    }

    println!(
        "Scanned {} games across {} PGN file(s) -> used {} games (Elo >= {}) -> extracted {} quiet GM positions",
        games_parsed,
        pgn_files.len(),
        games_used,
        min_elo,
        samples.len()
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

fn find_optimal_k(samples: &[Sample], w: &[f64; NUM_TEXEL_PARAMS]) -> f64 {
    let mut best_k = 0.0055f64;
    let mut best_err = f64::MAX;
    for step in 20..=120 {
        let k = (step as f64) * 0.0001;
        let err = dataset_mse(samples, w, k);
        if err < best_err {
            best_err = err;
            best_k = k;
        }
    }
    best_k
}

fn write_eval_weights_file(w: &[f64; NUM_TEXEL_PARAMS], path: &str) {
    let mut f = File::create(path).expect("failed to create eval_weights.rs");
    let r = |x: f64| x.round() as i32;

    writeln!(f, "//! Texel-tuned evaluation weights for Shamata (trained on TWIC 2026 GM games).").unwrap();
    writeln!(f).unwrap();
    writeln!(
        f,
        "pub const MG_VALUE: [i32; 6] = [{}, {}, {}, {}, {}, 0];",
        r(w[0]), r(w[1]), r(w[2]), r(w[3]), r(w[4])
    ).unwrap();
    writeln!(
        f,
        "pub const EG_VALUE: [i32; 6] = [{}, {}, {}, {}, {}, 0];",
        r(w[5]), r(w[6]), r(w[7]), r(w[8]), r(w[9])
    ).unwrap();
    writeln!(f).unwrap();

    let scalar_names = [
        "BISHOP_PAIR_MG", "BISHOP_PAIR_EG", "DOUBLED_MG", "DOUBLED_EG",
        "ISOLATED_MG", "ISOLATED_EG", "BACKWARD_MG", "BACKWARD_EG",
        "PHALANX_MG", "PHALANX_EG", "PROTECTED_MG", "PROTECTED_EG",
        "ROOK_OPEN_MG", "ROOK_OPEN_EG", "ROOK_SEMI_MG", "ROOK_SEMI_EG",
        "ROOK_7TH_MG", "ROOK_7TH_EG", "OUTPOST_MG", "OUTPOST_EG",
        "KING_SHIELD_MG", "KING_OPEN_OWN_MG", "KING_OPEN_BOTH_MG",
        "THREAT_MINOR_MG", "THREAT_MINOR_EG", "THREAT_ROOK_MG", "THREAT_ROOK_EG",
        "THREAT_QUEEN_MG", "THREAT_QUEEN_EG", "MOB_KNIGHT_MG", "MOB_KNIGHT_EG",
        "MOB_BISHOP_MG", "MOB_BISHOP_EG", "MOB_ROOK_MG", "MOB_ROOK_EG",
        "MOB_QUEEN_MG", "MOB_QUEEN_EG", "ROOK_CONNECTED_MG", "ROOK_CONNECTED_EG",
        "ROOK_BEHIND_PASSER_MG", "ROOK_BEHIND_PASSER_EG", "BAD_BISHOP_FIXED_MG",
        "BAD_BISHOP_FIXED_EG", "BISHOP_TWO_FLANK_EG", "KNIGHT_LOCKED_CENTER_MG",
        "KNIGHT_LOCKED_CENTER_EG", "BISHOP_OUTPOST_MG", "BISHOP_OUTPOST_EG",
        "BISHOP_LONG_DIAG_MG", "QUEENSIDE_MAJ_MG", "QUEENSIDE_MAJ_EG",
        "QUEENSIDE_ADV_EG", "CENTER_CTRL_MG", "CENTER_DUO_MG", "CENTER_SPACE_MG",
        "KING_STORM_MG", "KING_ADJ_OPEN_MG", "KING_EXPOSURE_MG",
        "KING_ACTIVE_EG", "KING_PAWN_ATTACK_EG",
    ];
    for (i, name) in scalar_names.iter().enumerate() {
        writeln!(f, "pub const {name}: i32 = {};", r(w[IDX_SCALAR + i])).unwrap();
    }
    writeln!(f, "pub const TEMPO: i32 = {};", W::TEMPO).unwrap();
    writeln!(f).unwrap();

    writeln!(
        f,
        "pub const PASSED_PAWN_MG: [i32; 8] = [0, {}, {}, {}, {}, {}, {}, 0];",
        r(w[IDX_PASS_MG]), r(w[IDX_PASS_MG + 1]), r(w[IDX_PASS_MG + 2]),
        r(w[IDX_PASS_MG + 3]), r(w[IDX_PASS_MG + 4]), r(w[IDX_PASS_MG + 5])
    ).unwrap();
    writeln!(
        f,
        "pub const PASSED_PAWN_EG: [i32; 8] = [0, {}, {}, {}, {}, {}, {}, 0];",
        r(w[IDX_PASS_EG]), r(w[IDX_PASS_EG + 1]), r(w[IDX_PASS_EG + 2]),
        r(w[IDX_PASS_EG + 3]), r(w[IDX_PASS_EG + 4]), r(w[IDX_PASS_EG + 5])
    ).unwrap();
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
    let min_elo: u16 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(2350);
    let max_positions: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let epochs: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(300);

    let t0 = Instant::now();
    let samples = load_twic_samples(min_elo, max_positions);
    if samples.len() < 1000 {
        eprintln!("Not enough samples ({}) to tune safely.", samples.len());
        return;
    }

    // Split 90% train / 10% validation (interleaved so every tournament is represented in both)
    let mut train = Vec::with_capacity(samples.len() * 9 / 10);
    let mut val = Vec::with_capacity(samples.len() / 10 + 1);
    for (i, s) in samples.into_iter().enumerate() {
        if i % 10 == 0 {
            val.push(s);
        } else {
            train.push(s);
        }
    }

    let mut prior = initial_weights_vec();
    // Anchor material prior to standard centipawn scale
    prior[IDX_MG_VAL..IDX_MG_VAL + 5].copy_from_slice(&[100.0, 320.0, 330.0, 500.0, 950.0]);
    prior[IDX_EG_VAL..IDX_EG_VAL + 5].copy_from_slice(&[105.0, 320.0, 330.0, 520.0, 950.0]);
    prior[IDX_SCALAR + 20] = prior[IDX_SCALAR + 20].max(10.0); // KING_SHIELD_MG
    let mut w = prior;
    let k = find_optimal_k(&val, &w);
    let init_train = dataset_mse(&train, &w, k);
    let init_val = dataset_mse(&val, &w, k);
    println!(
        "Optimal K = {:.5} | Initial MSE -> Train: {:.6}, Val: {:.6} (loaded in {:.2}s)",
        k,
        init_train,
        init_val,
        t0.elapsed().as_secs_f64()
    );

    // Adam optimizer with frequency-aware L2 prior regularization to prevent overfitting on rare squares
    let mut feat_freq = [0.0f64; NUM_TEXEL_PARAMS];
    for s in &train {
        for &(idx, coeff) in &s.trace.features {
            if coeff != 0.0 {
                feat_freq[idx as usize] += 1.0;
            }
        }
    }

    let mut m = [0.0f64; NUM_TEXEL_PARAMS];
    let mut v = [0.0f64; NUM_TEXEL_PARAMS];
    let beta1 = 0.9f64;
    let beta2 = 0.999f64;
    let eps = 1e-8f64;
    let base_lambda = 5.0e-6f64;
    let n_inv = 1.0 / train.len() as f64;

    let mut best_val = f64::INFINITY;
    let mut best_w = w;

    for epoch in 1..=epochs {
        let lr = if epoch <= 150 { 1.2 } else { 0.4 };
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

        let b1_corr = 1.0 - beta1.powi(epoch as i32);
        let b2_corr = 1.0 - beta2.powi(epoch as i32);

        for i in 0..NUM_TEXEL_PARAMS {
            if feat_freq[i] == 0.0 {
                w[i] = prior[i];
                continue;
            }
            // Stronger prior pull on rarely-seen features/PSQT squares
            let lambda_i = base_lambda * (1.0 + 500.0 / (feat_freq[i] + 5.0));
            let g = grad[i] + lambda_i * (w[i] - prior[i]);
            m[i] = beta1 * m[i] + (1.0 - beta1) * g;
            v[i] = beta2 * v[i] + (1.0 - beta2) * g * g;
            let m_hat = m[i] / b1_corr;
            let v_hat = v[i] / b2_corr;
            w[i] -= lr * m_hat / (v_hat.sqrt() + eps);
        }

        // Keep pawn base values anchored so centipawn scale stays aligned with search margins
        w[IDX_MG_VAL] = w[IDX_MG_VAL].clamp(95.0, 105.0);
        w[IDX_EG_VAL] = w[IDX_EG_VAL].clamp(95.0, 115.0);

        // Keep passed pawn bonuses non-negative
        for r in 0..6 {
            w[IDX_PASS_MG + r] = w[IDX_PASS_MG + r].max(0.0);
            w[IDX_PASS_EG + r] = w[IDX_PASS_EG + r].max(5.0);
        }

        // Preserve strategic sign semantics for scalar bonuses and penalties
        for &idx in &[
            0, 1, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 23, 24, 25, 26, 27, 28, 29, 30,
            31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53,
            54, 58, 59,
        ] {
            w[IDX_SCALAR + idx] = w[IDX_SCALAR + idx].max(0.0);
        }
        w[IDX_SCALAR + 20] = w[IDX_SCALAR + 20].max(4.0); // KING_SHIELD_MG
        for &idx in &[2, 3, 4, 5, 6, 7, 21, 22, 41, 42, 55, 56, 57] {
            w[IDX_SCALAR + idx] = w[IDX_SCALAR + idx].min(0.0);
        }

        if epoch % 50 == 0 || epoch == epochs {
            let tr = dataset_mse(&train, &w, k);
            let vl = dataset_mse(&val, &w, k);
            println!("Epoch {:3}/{epochs} | Train MSE: {:.6} | Val MSE: {:.6}", epoch, tr, vl);
            if vl < best_val {
                best_val = vl;
                best_w = w;
            }
        }
    }

    println!(
        "=== Texel Tuning Complete in {:.2}s | Val MSE: {:.6} -> {:.6} (improvement: {:.4}%) ===",
        t0.elapsed().as_secs_f64(),
        init_val,
        best_val,
        (init_val - best_val) / init_val * 100.0
    );
    println!(
        "Tuned Material MG: [{:.0}, {:.0}, {:.0}, {:.0}, {:.0}] | EG: [{:.0}, {:.0}, {:.0}, {:.0}, {:.0}]",
        best_w[0], best_w[1], best_w[2], best_w[3], best_w[4],
        best_w[5], best_w[6], best_w[7], best_w[8], best_w[9]
    );

    write_eval_weights_file(&best_w, "src/eval_weights.rs");
    println!("Wrote tuned weights to src/eval_weights.rs");
}
