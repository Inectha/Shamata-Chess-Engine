//! Master-grade Tapered Evaluation backed by `eval_weights` (Texel-tuned on GM games),
//! persistent thread-local Pawn Hash Table, and linear feature trace export for Adam Texel tuning.

use std::cell::RefCell;

use crate::attacks::{bishop_attacks, queen_attacks, rook_attacks};
use crate::bitboard::{
    bit, count_bits, file_of, pop_lsb, rank_of, Bitboard, FILE_A, KING_ATTACKS, KNIGHT_ATTACKS,
    NOT_FILE_A, NOT_FILE_H,
};
use crate::board::Board;
use crate::eval_weights as W;
use crate::types::{Color, Piece};

const PAWN_TT_SIZE: usize = 4_096;
const PAWN_TT_MASK: usize = PAWN_TT_SIZE - 1;
const PHASE_INC: [i32; 6] = [0, 1, 1, 2, 4, 0];
const DARK_SQUARES: Bitboard = 0xAA55_AA55_AA55_AA55;
const WHITE_7TH_RANK: Bitboard = 0x00FF_0000_0000_0000;
const BLACK_2ND_RANK: Bitboard = 0x0000_0000_0000_FF00;

// Non-linear diminishing-returns safe-square mobility tables (MG / EG)
const KNIGHT_MOB_MG: [i32; 9] = [-34, -18, -8, -2, 3, 7, 11, 14, 16];
const KNIGHT_MOB_EG: [i32; 9] = [-52, -32, -16, -5, 4, 12, 19, 24, 28];

const BISHOP_MOB_MG: [i32; 14] = [-44, -26, -12, -5, 1, 6, 10, 14, 18, 21, 24, 26, 28, 29];
const BISHOP_MOB_EG: [i32; 14] = [-48, -32, -18, -9, -2, 4, 10, 15, 20, 24, 28, 31, 33, 35];

const ROOK_MOB_MG: [i32; 15] = [-26, -16, -9, -5, -2, 1, 3, 5, 7, 9, 11, 12, 13, 14, 15];
const ROOK_MOB_EG: [i32; 15] = [-44, -28, -16, -9, -3, 2, 7, 11, 15, 19, 22, 25, 27, 29, 30];

const QUEEN_MOB_MG: [i32; 28] = [
    -45, -32, -22, -14, -8, -4, -1, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15, 16, 16,
    17, 17, 18, 18,
];
const QUEEN_MOB_EG: [i32; 28] = [
    -50, -38, -28, -20, -14, -9, -5, -1, 3, 6, 9, 12, 15, 18, 21, 24, 27, 29, 31, 33, 35, 37, 38,
    39, 40, 41, 42, 43,
];

#[derive(Copy, Clone, Default)]
struct PawnEntry {
    key: u64,
    mg: [i16; 2],
    eg: [i16; 2],
    passed: [Bitboard; 2],
}

pub struct PawnTable {
    entries: Vec<PawnEntry>,
}

impl PawnTable {
    pub fn new() -> Self {
        Self {
            entries: vec![PawnEntry::default(); PAWN_TT_SIZE],
        }
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        for e in &mut self.entries {
            e.key = 0;
        }
    }
}

impl Default for PawnTable {
    fn default() -> Self {
        Self::new()
    }
}

thread_local! {
    static THREAD_PAWN_TT: RefCell<PawnTable> = RefCell::new(PawnTable::new());
}

/// Style scaling factors in percent (100 = neutral CCRL tournament evaluation).
#[derive(Copy, Clone, Debug)]
pub struct StyleWeights {
    pub mobility: i32,
    pub king_safety: i32,
    pub pawn_structure: i32,
    pub passed_pawns: i32,
}

impl Default for StyleWeights {
    fn default() -> Self {
        Self {
            mobility: 100,
            king_safety: 100,
            pawn_structure: 100,
            passed_pawns: 100,
        }
    }
}

impl StyleWeights {
    pub fn for_style(style: &str) -> Self {
        match style {
            "Attack" => Self {
                mobility: 130,
                king_safety: 145,
                pawn_structure: 85,
                passed_pawns: 110,
            },
            "Defense" => Self {
                mobility: 90,
                king_safety: 140,
                pawn_structure: 130,
                passed_pawns: 105,
            },
            "Practical" => Self {
                mobility: 115,
                king_safety: 120,
                pawn_structure: 110,
                passed_pawns: 115,
            },
            _ => Self::default(),
        }
    }

    /// Returns true if all style weights are at neutral 100% tournament values.
    #[inline(always)]
    pub const fn is_neutral(&self) -> bool {
        self.mobility == 100
            && self.king_safety == 100
            && self.pawn_structure == 100
            && self.passed_pawns == 100
    }
}

/// Tunable scalar parameter vector (used by `shamata_arena tune` coordinate tuner).
#[derive(Clone, Debug)]
pub struct EvalParams {
    pub mg_value: [i32; 5],
    pub eg_value: [i32; 5],
    pub bishop_pair_mg: i32,
    pub bishop_pair_eg: i32,
    pub doubled_mg: i32,
    pub doubled_eg: i32,
    pub isolated_mg: i32,
    pub isolated_eg: i32,
    pub backward_mg: i32,
    pub backward_eg: i32,
    pub phalanx_mg: i32,
    pub phalanx_eg: i32,
    pub rook_open_mg: i32,
    pub rook_open_eg: i32,
    pub rook_semi_mg: i32,
    pub rook_semi_eg: i32,
    pub rook_7th_mg: i32,
    pub rook_7th_eg: i32,
    pub outpost_mg: i32,
    pub outpost_eg: i32,
    pub king_shield_mg: i32,
    pub king_attack_scale: i32,
    pub tempo: i32,
}

impl Default for EvalParams {
    fn default() -> Self {
        Self {
            mg_value: [
                W::MG_VALUE[0],
                W::MG_VALUE[1],
                W::MG_VALUE[2],
                W::MG_VALUE[3],
                W::MG_VALUE[4],
            ],
            eg_value: [
                W::EG_VALUE[0],
                W::EG_VALUE[1],
                W::EG_VALUE[2],
                W::EG_VALUE[3],
                W::EG_VALUE[4],
            ],
            bishop_pair_mg: W::BISHOP_PAIR_MG,
            bishop_pair_eg: W::BISHOP_PAIR_EG,
            doubled_mg: W::DOUBLED_MG,
            doubled_eg: W::DOUBLED_EG,
            isolated_mg: W::ISOLATED_MG,
            isolated_eg: W::ISOLATED_EG,
            backward_mg: W::BACKWARD_MG,
            backward_eg: W::BACKWARD_EG,
            phalanx_mg: W::PHALANX_MG,
            phalanx_eg: W::PHALANX_EG,
            rook_open_mg: W::ROOK_OPEN_MG,
            rook_open_eg: W::ROOK_OPEN_EG,
            rook_semi_mg: W::ROOK_SEMI_MG,
            rook_semi_eg: W::ROOK_SEMI_EG,
            rook_7th_mg: W::ROOK_7TH_MG,
            rook_7th_eg: W::ROOK_7TH_EG,
            outpost_mg: W::OUTPOST_MG,
            outpost_eg: W::OUTPOST_EG,
            king_shield_mg: W::KING_SHIELD_MG,
            king_attack_scale: 100,
            tempo: W::TEMPO,
        }
    }
}

const FILE_MASKS: [Bitboard; 8] = [
    FILE_A,
    FILE_A << 1,
    FILE_A << 2,
    FILE_A << 3,
    FILE_A << 4,
    FILE_A << 5,
    FILE_A << 6,
    FILE_A << 7,
];

const RANK_MASKS: [Bitboard; 8] = [
    0xFFu64,
    0xFFu64 << 8,
    0xFFu64 << 16,
    0xFFu64 << 24,
    0xFFu64 << 32,
    0xFFu64 << 40,
    0xFFu64 << 48,
    0xFFu64 << 56,
];

const QUEENSIDE_FILES: Bitboard = FILE_MASKS[0] | FILE_MASKS[1] | FILE_MASKS[2];
const KINGSIDE_FILES: Bitboard = FILE_MASKS[5] | FILE_MASKS[6] | FILE_MASKS[7];
const CENTER_FILES: Bitboard = FILE_MASKS[2] | FILE_MASKS[3] | FILE_MASKS[4] | FILE_MASKS[5];
const CENTRAL_4: Bitboard = (1u64 << 27) | (1u64 << 28) | (1u64 << 35) | (1u64 << 36);
const LONG_DIAG_MAIN: Bitboard = (1u64 << 27) | (1u64 << 36); // d4, e5
const LONG_DIAG_ANTI: Bitboard = (1u64 << 28) | (1u64 << 35); // e4, d5

const ADJACENT_FILES: [Bitboard; 8] = [
    FILE_MASKS[1],
    FILE_MASKS[0] | FILE_MASKS[2],
    FILE_MASKS[1] | FILE_MASKS[3],
    FILE_MASKS[2] | FILE_MASKS[4],
    FILE_MASKS[3] | FILE_MASKS[5],
    FILE_MASKS[4] | FILE_MASKS[6],
    FILE_MASKS[5] | FILE_MASKS[7],
    FILE_MASKS[6],
];

#[inline(always)]
fn forward_mask(color: Color, rank: u8) -> Bitboard {
    if color == Color::White {
        if rank >= 7 {
            0
        } else {
            !0u64 << ((rank + 1) * 8)
        }
    } else if rank == 0 {
        0
    } else {
        (1u64 << (rank * 8)) - 1
    }
}

#[inline(always)]
fn behind_or_same_mask(color: Color, rank: u8) -> Bitboard {
    if color == Color::White {
        if rank >= 7 {
            !0u64
        } else {
            (1u64 << ((rank + 1) * 8)) - 1
        }
    } else {
        !0u64 << (rank * 8)
    }
}

#[inline(always)]
fn passed_pawn_mask(color: Color, sq: u8) -> Bitboard {
    let f = file_of(sq) as usize;
    let r = rank_of(sq);
    (FILE_MASKS[f] | ADJACENT_FILES[f]) & forward_mask(color, r)
}

#[inline(always)]
fn outpost_enemy_mask(color: Color, sq: u8) -> Bitboard {
    let f = file_of(sq) as usize;
    let r = rank_of(sq);
    ADJACENT_FILES[f] & forward_mask(color, r)
}

#[inline(always)]
fn pawn_attacks_bb(color: Color, pawns: Bitboard) -> Bitboard {
    if color == Color::White {
        ((pawns & NOT_FILE_A) << 7) | ((pawns & NOT_FILE_H) << 9)
    } else {
        ((pawns & NOT_FILE_H) >> 7) | ((pawns & NOT_FILE_A) >> 9)
    }
}

#[inline(always)]
fn chebyshev_dist(a: u8, b: u8) -> i32 {
    let df = (file_of(a) as i32 - file_of(b) as i32).abs();
    let dr = (rank_of(a) as i32 - rank_of(b) as i32).abs();
    df.max(dr)
}

#[inline(always)]
fn manhattan_dist(a: u8, b: u8) -> i32 {
    let df = (file_of(a) as i32 - file_of(b) as i32).abs();
    let dr = (rank_of(a) as i32 - rank_of(b) as i32).abs();
    df + dr
}

#[inline(always)]
fn center_distance(sq: u8) -> i32 {
    let f = file_of(sq) as i32;
    let r = rank_of(sq) as i32;
    let df = if f <= 3 { 3 - f } else { f - 4 };
    let dr = if r <= 3 { 3 - r } else { r - 4 };
    df + dr
}

#[inline(always)]
fn compute_pawn_key(wp: Bitboard, bp: Bitboard) -> u64 {
    let h = wp
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(bp.wrapping_mul(0xBF58_476D_1CE4_E5B9))
        ^ 0x517C_C1B7_2722_0A95;
    if h == 0 { 1 } else { h }
}

fn eval_pawn_structure(
    pawns_bb: [Bitboard; 2],
    pawn_att: [Bitboard; 2],
    params: &EvalParams,
) -> ([i32; 2], [i32; 2], [Bitboard; 2]) {
    let mut struct_mg = [0i32; 2];
    let mut struct_eg = [0i32; 2];
    let mut passed_bb = [0u64; 2];

    for c_idx in 0..2 {
        let color = if c_idx == 0 { Color::White } else { Color::Black };
        let opp_idx = c_idx ^ 1;
        let own_pawns = pawns_bb[c_idx];
        let opp_pawns = pawns_bb[opp_idx];
        let own_att = pawn_att[c_idx];
        let opp_att = pawn_att[opp_idx];

        let mut pawns = own_pawns;
        while pawns != 0 {
            let sq = pop_lsb(&mut pawns);
            let f = file_of(sq) as usize;
            let r = rank_of(sq);
            let sq_bit = bit(sq);

            if count_bits(own_pawns & FILE_MASKS[f]) > 1 {
                struct_mg[c_idx] += params.doubled_mg;
                struct_eg[c_idx] += params.doubled_eg;
            }
            let adj_own = own_pawns & ADJACENT_FILES[f];
            if adj_own == 0 {
                struct_mg[c_idx] += params.isolated_mg;
                struct_eg[c_idx] += params.isolated_eg;
            } else {
                let phalanx_mask =
                    (((sq_bit & NOT_FILE_A) >> 1) | ((sq_bit & NOT_FILE_H) << 1)) & own_pawns;
                if phalanx_mask != 0 {
                    struct_mg[c_idx] += params.phalanx_mg;
                    struct_eg[c_idx] += params.phalanx_eg;
                }
                if (own_att & sq_bit) != 0 {
                    struct_mg[c_idx] += W::PROTECTED_MG;
                    struct_eg[c_idx] += W::PROTECTED_EG;
                }
                let stop_sq = if c_idx == 0 {
                    sq + 8
                } else {
                    sq.saturating_sub(8)
                };
                if (adj_own & behind_or_same_mask(color, r)) == 0
                    && (opp_att & bit(stop_sq)) != 0
                {
                    struct_mg[c_idx] += params.backward_mg;
                    struct_eg[c_idx] += params.backward_eg;
                }
            }

            if (passed_pawn_mask(color, sq) & opp_pawns) == 0 {
                passed_bb[c_idx] |= sq_bit;
            }
        }
    }

    (struct_mg, struct_eg, passed_bb)
}

/// Fast zero-allocation evaluation using an explicit PawnTable and direct `W::*` constants.
#[inline]
pub fn evaluate_fast_with_table(board: &Board, weights: &StyleWeights, ptt: &mut PawnTable) -> i32 {
    evaluate_core(board, weights, ptt)
}

/// Fast zero-allocation evaluation using the persistent thread-local PawnTable and direct `W::*` constants.
pub fn evaluate_fast(board: &Board, weights: &StyleWeights) -> i32 {
    THREAD_PAWN_TT.with(|cell| {
        let mut ptt = cell.borrow_mut();
        evaluate_core(board, weights, &mut ptt)
    })
}

#[inline]
fn try_lazy_eval(
    board: &Board,
    alpha: i32,
    beta: i32,
    weights: &StyleWeights,
    margin_hi: i32,
    margin_lo: i32,
) -> Option<i32> {
    if weights.is_neutral()
        && board.phase >= 2
        && board.halfmove < 40
        && (board.pieces[0][Piece::Pawn.index()] & WHITE_7TH_RANK) == 0
        && (board.pieces[1][Piece::Pawn.index()] & BLACK_2ND_RANK) == 0
    {
        let mg_phase = board.phase.min(24);
        let eg_phase = 24 - mg_phase;
        let white_mg = board.psqt_mg[0] - board.psqt_mg[1];
        let white_eg = board.psqt_eg[0] - board.psqt_eg[1];
        let score_white = (white_mg * mg_phase + white_eg * eg_phase) / 24;
        let quick = if board.side == Color::White {
            score_white + W::TEMPO
        } else {
            -score_white + W::TEMPO
        };
        if quick - margin_hi >= beta || quick + margin_lo <= alpha {
            return Some(quick);
        }
    }
    None
}

/// Fast Lazy Evaluation using O(1) incremental Material + PSQT + Phase and an explicit PawnTable.
#[inline]
pub fn evaluate_lazy_with_table(
    board: &Board,
    alpha: i32,
    beta: i32,
    weights: &StyleWeights,
    margin_hi: i32,
    margin_lo: i32,
    ptt: &mut PawnTable,
) -> (i32, bool) {
    if let Some(quick) = try_lazy_eval(board, alpha, beta, weights, margin_hi, margin_lo) {
        return (quick, true);
    }
    (evaluate_core(board, weights, ptt), false)
}

/// Fast Lazy Evaluation using O(1) incremental Material + PSQT + Phase.
/// Returns `(score, is_lazy)`: if the incremental score is far outside `(alpha, beta)`,
/// skips expensive sliding mobility and king-safety bitboard loops.
#[inline]
pub fn evaluate_lazy(
    board: &Board,
    alpha: i32,
    beta: i32,
    weights: &StyleWeights,
    margin_hi: i32,
    margin_lo: i32,
) -> (i32, bool) {
    if let Some(quick) = try_lazy_eval(board, alpha, beta, weights, margin_hi, margin_lo) {
        return (quick, true);
    }
    (evaluate_fast(board, weights), false)
}

/// Core fast evaluation with Incremental Material+PSQT+Phase, Non-Linear Mobility,
/// Connected Rooks, Bad-Bishop Penalty, Rule-of-the-Square Passers,
/// Enemy Pawn Storm & King Exposure, and Refined Endgame Draw Scaling.
fn evaluate_core(board: &Board, weights: &StyleWeights, ptt: &mut PawnTable) -> i32 {
    let mut mg = board.psqt_mg;
    let mut eg = board.psqt_eg;
    let phase = board.phase;
    let neutral = weights.is_neutral();

    let all_occ = board.all_occupied;
    let pawns_bb = [
        board.pieces[0][Piece::Pawn.index()],
        board.pieces[1][Piece::Pawn.index()],
    ];
    let pawn_att = [
        pawn_attacks_bb(Color::White, pawns_bb[0]),
        pawn_attacks_bb(Color::Black, pawns_bb[1]),
    ];
    let king_sq = [
        board.king_square(Color::White),
        board.king_square(Color::Black),
    ];
    let king_zone = [
        KING_ATTACKS[king_sq[0] as usize]
            | bit(king_sq[0])
            | ((KING_ATTACKS[king_sq[0] as usize] & !0xFF00_0000_0000_0000) << 8),
        KING_ATTACKS[king_sq[1] as usize]
            | bit(king_sq[1])
            | ((KING_ATTACKS[king_sq[1] as usize] & !0x0000_0000_0000_00FF) >> 8),
    ];

    let pawn_key = compute_pawn_key(pawns_bb[0], pawns_bb[1]);
    let idx = (pawn_key as usize) & PAWN_TT_MASK;
    let entry = ptt.entries[idx];
    let (struct_mg, struct_eg, passed_bb) = if entry.key == pawn_key {
        (
            [entry.mg[0] as i32, entry.mg[1] as i32],
            [entry.eg[0] as i32, entry.eg[1] as i32],
            entry.passed,
        )
    } else {
        let params = EvalParams::default();
        let (smg, seg, pbb) = eval_pawn_structure(pawns_bb, pawn_att, &params);
        ptt.entries[idx] = PawnEntry {
            key: pawn_key,
            mg: [smg[0] as i16, smg[1] as i16],
            eg: [seg[0] as i16, seg[1] as i16],
            passed: pbb,
        };
        (smg, seg, pbb)
    };

    let total_pawns = (count_bits(pawns_bb[0]) + count_bits(pawns_bb[1])) as i32;
    let knight_pawn_adj = (total_pawns - 8) * 2;
    let rook_pawn_adj = (8 - total_pawns) * 3;
    let both_pawns = pawns_bb[0] | pawns_bb[1];
    let two_flank_pawns =
        (both_pawns & QUEENSIDE_FILES) != 0 && (both_pawns & KINGSIDE_FILES) != 0;
    let locked_center_pairs = count_bits((pawns_bb[0] & (pawns_bb[1] >> 8)) & CENTER_FILES) as i32;

    for c_idx in 0..2 {
        let color = if c_idx == 0 { Color::White } else { Color::Black };
        let opp_idx = c_idx ^ 1;
        let own_occ = board.occupied[c_idx];
        let opp_occ = board.occupied[opp_idx];
        let own_pawns = pawns_bb[c_idx];
        let opp_pawns = pawns_bb[opp_idx];
        let opp_pawn_att = pawn_att[opp_idx];
        let own_pawn_att = pawn_att[c_idx];
        let opp_king_zone = king_zone[opp_idx];

        // 1. Material + PSQTs + game phase are maintained incrementally on `board`!
        let n_count = count_bits(board.pieces[c_idx][Piece::Knight.index()]) as i32;
        let b_bb = board.pieces[c_idx][Piece::Bishop.index()];
        let b_count = count_bits(b_bb) as i32;
        let r_bb = board.pieces[c_idx][Piece::Rook.index()];
        let r_count = count_bits(r_bb) as i32;
        mg[c_idx] += n_count * knight_pawn_adj + r_count * rook_pawn_adj;
        eg[c_idx] += n_count * (knight_pawn_adj / 2) + r_count * rook_pawn_adj;

        // 2. Bishop vs Knight imbalance (open two-flank vs locked center) & Bad Bishop
        if two_flank_pawns {
            mg[c_idx] += b_count * 6;
            eg[c_idx] += b_count * W::BISHOP_TWO_FLANK_EG - n_count * (W::BISHOP_TWO_FLANK_EG / 3);
        }
        if locked_center_pairs > 0 {
            let kn_m = W::KNIGHT_LOCKED_CENTER_MG;
            let kn_e = W::KNIGHT_LOCKED_CENTER_EG;
            mg[c_idx] += n_count * locked_center_pairs * kn_m - b_count * locked_center_pairs * ((kn_m * 3) / 4);
            eg[c_idx] += n_count * locked_center_pairs * kn_e - b_count * locked_center_pairs * ((kn_e * 3) / 4);
        }
        if b_count >= 2 {
            mg[c_idx] += W::BISHOP_PAIR_MG;
            eg[c_idx] += W::BISHOP_PAIR_EG;
        } else if b_count == 1 {
            let same_color_mask = if (b_bb & DARK_SQUARES) != 0 {
                DARK_SQUARES
            } else {
                !DARK_SQUARES
            };
            let same_pawns_bb = own_pawns & same_color_mask;
            let same_pawns = count_bits(same_pawns_bb) as i32;
            let blocked_same = if c_idx == 0 {
                count_bits(same_pawns_bb & (all_occ >> 8)) as i32
            } else {
                count_bits(same_pawns_bb & (all_occ << 8)) as i32
            };
            mg[c_idx] += -same_pawns * 2 + blocked_same * W::BAD_BISHOP_FIXED_MG;
            eg[c_idx] += -same_pawns * 4 + blocked_same * W::BAD_BISHOP_FIXED_EG;
        }

        // 2b. Queenside (a/b/c) & Kingside pawn majority + Center pawn play
        let own_q_pawns = own_pawns & QUEENSIDE_FILES;
        let opp_q_pawns = opp_pawns & QUEENSIDE_FILES;
        if count_bits(own_q_pawns) > count_bits(opp_q_pawns) {
            let adv_ranks = if c_idx == 0 {
                0x0000_FF00_0000_0000 | 0x0000_00FF_0000_0000 | 0x0000_0000_FF00_0000
            } else {
                0x0000_0000_FF00_0000 | 0x0000_0000_00FF_0000 | 0x0000_0000_0000_FF00
            };
            let adv_q = count_bits(own_q_pawns & adv_ranks) as i32;
            mg[c_idx] += W::QUEENSIDE_MAJ_MG + adv_q * (W::QUEENSIDE_ADV_EG / 2);
            eg[c_idx] += W::QUEENSIDE_MAJ_EG + adv_q * W::QUEENSIDE_ADV_EG;
        }
        let own_k_pawns = own_pawns & KINGSIDE_FILES;
        let opp_k_pawns = opp_pawns & KINGSIDE_FILES;
        if count_bits(own_k_pawns) > count_bits(opp_k_pawns) {
            eg[c_idx] += W::QUEENSIDE_MAJ_EG / 2;
        }
        // Center pawn control & connected central pawn duo (d4+e4 / c4+d4 / d5+e5 / c5+d5)
        let center_ctrl = count_bits(own_pawn_att & CENTRAL_4) as i32;
        mg[c_idx] += center_ctrl * W::CENTER_CTRL_MG;
        eg[c_idx] += center_ctrl * (W::CENTER_CTRL_MG / 2);
        let ext_center = if c_idx == 0 {
            0x0000_0018_3C00_0000u64 // c4-f4 & d5-e5
        } else {
            0x0000_003C_1800_0000u64 // c5-f5 & d4-e4
        };
        let cp = own_pawns & ext_center;
        if (cp & ((cp & NOT_FILE_H) << 1)) != 0 {
            mg[c_idx] += W::CENTER_DUO_MG;
            eg[c_idx] += W::CENTER_DUO_MG / 2;
        }

        // 3. Pawn threats
        let opp_minors = board.pieces[opp_idx][Piece::Knight.index()]
            | board.pieces[opp_idx][Piece::Bishop.index()];
        let opp_rooks = board.pieces[opp_idx][Piece::Rook.index()];
        let opp_queens = board.pieces[opp_idx][Piece::Queen.index()];
        let minor_threats = count_bits(own_pawn_att & opp_minors) as i32;
        let rook_threats = count_bits(own_pawn_att & opp_rooks) as i32;
        let queen_threats = count_bits(own_pawn_att & opp_queens) as i32;
        mg[c_idx] += minor_threats * W::THREAT_MINOR_MG
            + rook_threats * W::THREAT_ROOK_MG
            + queen_threats * W::THREAT_QUEEN_MG;
        eg[c_idx] += minor_threats * W::THREAT_MINOR_EG
            + rook_threats * W::THREAT_ROOK_EG
            + queen_threats * W::THREAT_QUEEN_EG;

        // 4. Cached pawn structure + passed pawns (Rule of the Square + Blockade check!)
        if neutral {
            mg[c_idx] += struct_mg[c_idx];
            eg[c_idx] += struct_eg[c_idx];
        } else {
            mg[c_idx] += (struct_mg[c_idx] * weights.pawn_structure) / 100;
            eg[c_idx] += (struct_eg[c_idx] * weights.pawn_structure) / 100;
        }

        let opp_no_pieces = !board.has_non_pawn_material(color.opposite());
        let mut passed_mg = 0i32;
        let mut passed_eg = 0i32;
        let mut passers = passed_bb[c_idx];
        while passers != 0 {
            let sq = pop_lsb(&mut passers);
            let r = rank_of(sq) as usize;
            let rel_rank = if c_idx == 0 { r } else { 7 - r };
            let mut pm = W::PASSED_PAWN_MG[rel_rank];
            let mut pe = W::PASSED_PAWN_EG[rel_rank];
            if (own_pawn_att & bit(sq)) != 0 {
                pm += 12;
                pe += 18;
            }
            // Connected passed pawns (adjacent file, same or neighboring rank)
            if rel_rank >= 2 {
                let f = file_of(sq) as usize;
                let rank_band = RANK_MASKS[r]
                    | if r > 0 { RANK_MASKS[r - 1] } else { 0 }
                    | if r < 7 { RANK_MASKS[r + 1] } else { 0 };
                if (passed_bb[c_idx] & ADJACENT_FILES[f] & rank_band) != 0 {
                    pm += (rel_rank as i32) * 4;
                    pe += (rel_rank as i32) * (rel_rank as i32) * 2;
                }
            }
            if rel_rank >= 3 {
                let f = file_of(sq) as usize;
                let push_sq = if c_idx == 0 { sq + 8 } else { sq - 8 };
                let own_d = chebyshev_dist(king_sq[c_idx], push_sq);
                let opp_d = chebyshev_dist(king_sq[opp_idx], push_sq);
                pe += (opp_d * 5 - own_d * 2) * (rel_rank as i32 - 2);

                // Tarrasch Rule: Rook behind own passed pawn vs enemy rook behind passer
                let behind_file = FILE_MASKS[f] & behind_or_same_mask(color, r as u8) & !bit(sq);
                if (r_bb & behind_file) != 0 {
                    pm += W::ROOK_BEHIND_PASSER_MG;
                    pe += W::ROOK_BEHIND_PASSER_EG;
                }
                if (opp_rooks & behind_file) != 0 {
                    pm -= W::ROOK_BEHIND_PASSER_MG;
                    pe -= W::ROOK_BEHIND_PASSER_EG;
                }

                if (opp_occ & bit(push_sq)) != 0 {
                    // Blockaded passed pawn is far less dangerous
                    pm = (pm * 7) / 10;
                    pe = (pe * 7) / 10;
                } else if (all_occ & bit(push_sq)) == 0 {
                    pe += (rel_rank as i32) * 5;
                    // Unobstructed highway to promotion on 5th-7th rank
                    if rel_rank >= 4 {
                        let front_file = FILE_MASKS[f] & forward_mask(color, r as u8);
                        if (all_occ & front_file) == 0 {
                            pe += (rel_rank as i32 - 3) * 12;
                            if (opp_pawn_att & bit(push_sq)) == 0 {
                                pe += (rel_rank as i32 - 3) * 8;
                            }
                        }
                    }
                }
                // Rule of the Square: unstoppable passer when opponent has no pieces left!
                if opp_no_pieces {
                    let promo_sq = if c_idx == 0 {
                        56 + file_of(sq)
                    } else {
                        file_of(sq)
                    };
                    let dist_to_promo = (7 - rel_rank as i32)
                        - if board.side == color { 0 } else { 1 };
                    if chebyshev_dist(king_sq[opp_idx], promo_sq) > dist_to_promo {
                        pe += 340;
                    }
                }
            }
            passed_mg += pm;
            passed_eg += pe;
        }
        if neutral {
            mg[c_idx] += passed_mg;
            eg[c_idx] += passed_eg;
        } else {
            mg[c_idx] += (passed_mg * weights.passed_pawns) / 100;
            eg[c_idx] += (passed_eg * weights.passed_pawns) / 100;
        }

        // 5. Safe Mobility, Outposts, Connected Rooks, and King Attack Units
        let safe_squares = !own_occ & !opp_pawn_att;
        let mut mob_mg = 0i32;
        let mut mob_eg = 0i32;
        let mut king_attackers = 0i32;
        let mut king_attack_weight = 0i32;

        let mut knights = board.pieces[c_idx][Piece::Knight.index()];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            let att = KNIGHT_ATTACKS[sq as usize];
            let mob = (count_bits(att & safe_squares) as usize).min(8);
            mob_mg += KNIGHT_MOB_MG[mob];
            mob_eg += KNIGHT_MOB_EG[mob];

            let rel_rank = if c_idx == 0 { rank_of(sq) } else { 7 - rank_of(sq) };
            if (3..=5).contains(&rel_rank)
                && (own_pawn_att & bit(sq)) != 0
                && (outpost_enemy_mask(color, sq) & opp_pawns) == 0
            {
                mob_mg += W::OUTPOST_MG;
                mob_eg += W::OUTPOST_EG;
            }
            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 2 * count_bits(att & opp_king_zone) as i32;
            }
        }

        let mut bishops = b_bb;
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let att = bishop_attacks(sq, all_occ);
            let mob = (count_bits(att & safe_squares) as usize).min(13);
            mob_mg += BISHOP_MOB_MG[mob];
            mob_eg += BISHOP_MOB_EG[mob];
            // Bishop outpost & long-diagonal central dominance
            let rel_rank = if c_idx == 0 { rank_of(sq) } else { 7 - rank_of(sq) };
            if (3..=5).contains(&rel_rank)
                && (own_pawn_att & bit(sq)) != 0
                && (outpost_enemy_mask(color, sq) & opp_pawns) == 0
            {
                mob_mg += W::BISHOP_OUTPOST_MG;
                mob_eg += W::BISHOP_OUTPOST_EG;
            }
            if (att & LONG_DIAG_MAIN) == LONG_DIAG_MAIN || (att & LONG_DIAG_ANTI) == LONG_DIAG_ANTI
            {
                mob_mg += W::BISHOP_LONG_DIAG_MG;
                mob_eg += W::BISHOP_LONG_DIAG_MG / 2;
            }

            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 2 * count_bits(att & opp_king_zone) as i32;
            }
        }

        let mut rooks = r_bb;
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            let f = file_of(sq) as usize;
            let r = rank_of(sq);
            let att = rook_attacks(sq, all_occ);
            let mob = (count_bits(att & safe_squares) as usize).min(14);
            mob_mg += ROOK_MOB_MG[mob];
            mob_eg += ROOK_MOB_EG[mob];

            // Connected rooks bonus
            if (att & r_bb) != 0 {
                mob_mg += W::ROOK_CONNECTED_MG;
                mob_eg += W::ROOK_CONNECTED_EG;
            }

            let file_mask = FILE_MASKS[f];
            if (own_pawns & file_mask) == 0 {
                if (opp_pawns & file_mask) == 0 {
                    mob_mg += W::ROOK_OPEN_MG;
                    mob_eg += W::ROOK_OPEN_EG;
                } else {
                    mob_mg += W::ROOK_SEMI_MG;
                    mob_eg += W::ROOK_SEMI_EG;
                }
            }
            if (c_idx == 0 && r == 6) || (c_idx == 1 && r == 1) {
                mob_mg += W::ROOK_7TH_MG;
                mob_eg += W::ROOK_7TH_EG;
            }

            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 3 * count_bits(att & opp_king_zone) as i32;
            }
        }

        let mut queens = board.pieces[c_idx][Piece::Queen.index()];
        while queens != 0 {
            let sq = pop_lsb(&mut queens);
            let att = queen_attacks(sq, all_occ);
            let mob = (count_bits(att & safe_squares) as usize).min(27);
            mob_mg += QUEEN_MOB_MG[mob];
            mob_eg += QUEEN_MOB_EG[mob];

            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 5 * count_bits(att & opp_king_zone) as i32;
            }
        }

        // Middlegame center space control (safe squares on files C-F behind own pawns)
        let center_space_mask: Bitboard = if c_idx == 0 {
            0x0000_0000_3C3C_3C00
        } else {
            0x003C_3C3C_0000_0000
        };
        let behind_pawns = if c_idx == 0 {
            (own_pawns >> 8) | (own_pawns >> 16) | (own_pawns >> 24)
        } else {
            (own_pawns << 8) | (own_pawns << 16) | (own_pawns << 24)
        };
        let safe_space = count_bits(center_space_mask & !own_pawns & !opp_pawn_att) as i32;
        let sheltered_space =
            count_bits(center_space_mask & behind_pawns & !own_pawns & !opp_pawn_att) as i32;
        mg[c_idx] += (safe_space + sheltered_space * 2) * W::CENTER_SPACE_MG / 2;

        if neutral {
            mg[c_idx] += mob_mg;
            eg[c_idx] += mob_eg;
        } else {
            mg[c_idx] += (mob_mg * weights.mobility) / 100;
            eg[c_idx] += (mob_eg * weights.mobility) / 100;
        }

        // 6. Enhanced King Safety: Quadratic Attacks + Pawn Shield + Enemy Pawn Storm + Open-Line Exposure
        let mut ks_mg = 0i32;
        if king_attackers >= 2 && board.pieces[c_idx][Piece::Queen.index()] != 0 {
            let danger = ((king_attack_weight * king_attack_weight) / 2).min(480);
            ks_mg += danger;
        }

        if opp_queens != 0 {
            let ksq = king_sq[c_idx];
            let kf = file_of(ksq) as usize;
            let kr = rank_of(ksq);

            let shield_files = FILE_MASKS[kf] | ADJACENT_FILES[kf];
            let (shield_ranks, storm_ranks) = if c_idx == 0 {
                if kr <= 1 {
                    ((0xFFu64 << 8) | (0xFFu64 << 16), (0xFFu64 << 24) | (0xFFu64 << 32))
                } else {
                    (0, 0)
                }
            } else if kr >= 6 {
                ((0xFFu64 << 48) | (0xFFu64 << 40), (0xFFu64 << 32) | (0xFFu64 << 24))
            } else {
                (0, 0)
            };

            if shield_ranks != 0 {
                let shield_pawns = count_bits(own_pawns & shield_files & shield_ranks) as i32;
                ks_mg += shield_pawns * W::KING_SHIELD_MG;
                // Enemy pawn storm marching toward our castled king
                let storm_pawns = count_bits(opp_pawns & shield_files & storm_ranks) as i32;
                ks_mg += storm_pawns * W::KING_STORM_MG;
                // Own reckless flank push weakening castled king shelter
                if shield_pawns <= 1 {
                    ks_mg -= (2 - shield_pawns) * 16;
                }
            }

            if (own_pawns & FILE_MASKS[kf]) == 0 {
                ks_mg += W::KING_OPEN_OWN_MG;
                if (both_pawns & FILE_MASKS[kf]) == 0 {
                    ks_mg += W::KING_OPEN_BOTH_MG;
                }
            }
            // Adjacent semi-open / open file right next to castled king
            if kf > 0 && (own_pawns & FILE_MASKS[kf - 1]) == 0 {
                ks_mg += W::KING_ADJ_OPEN_MG;
                if (both_pawns & FILE_MASKS[kf - 1]) == 0 {
                    ks_mg += W::KING_ADJ_OPEN_MG / 2;
                }
            }
            if kf < 7 && (own_pawns & FILE_MASKS[kf + 1]) == 0 {
                ks_mg += W::KING_ADJ_OPEN_MG;
                if (both_pawns & FILE_MASKS[kf + 1]) == 0 {
                    ks_mg += W::KING_ADJ_OPEN_MG / 2;
                }
            }

            // Virtual queen exposure: penalize open diagonals/files aiming directly at our king
            let exposed = count_bits(queen_attacks(ksq, both_pawns)) as i32;
            ks_mg += (exposed - 8).max(0) * W::KING_EXPOSURE_MG;
        }

        if neutral {
            mg[c_idx] += ks_mg;
        } else {
            mg[c_idx] += (ks_mg * weights.king_safety) / 100;
        }

        // 7. Endgame King Activity when queens are off the board (STS King Activity fix!)
        if opp_queens == 0 && board.pieces[c_idx][Piece::Queen.index()] == 0 {
            let ksq = king_sq[c_idx];
            let k_rel_rank = if c_idx == 0 {
                rank_of(ksq) as i32
            } else {
                (7 - rank_of(ksq)) as i32
            };
            if k_rel_rank == 0 {
                eg[c_idx] -= W::KING_ACTIVE_EG * 2;
            } else if k_rel_rank >= 2 {
                eg[c_idx] += (k_rel_rank.min(5) - 1) * W::KING_ACTIVE_EG;
            }
            // Active king directly attacking enemy pawns in the endgame
            let attacked_opp_pawns = count_bits(KING_ATTACKS[ksq as usize] & opp_pawns) as i32;
            eg[c_idx] += attacked_opp_pawns * W::KING_PAWN_ATTACK_EG;
        }
    }

    let mg_phase = phase.min(24);
    let eg_phase = 24 - mg_phase;

    let white_mg = mg[0] - mg[1];
    let mut white_eg = eg[0] - eg[1];

    if mg_phase == 0 {
        // Pure pawn endgame: king centralization & opposition activity matter hugely (Game 6 fix!)
        let k_act_w = (4 - center_distance(king_sq[0])) * 6;
        let k_act_b = (4 - center_distance(king_sq[1])) * 6;
        white_eg += k_act_w - k_act_b;
    } else if mg_phase == 2 {
        let wb = board.pieces[0][Piece::Bishop.index()];
        let bb = board.pieces[1][Piece::Bishop.index()];
        if count_bits(wb) == 1
            && count_bits(bb) == 1
            && ((wb & DARK_SQUARES) != 0) != ((bb & DARK_SQUARES) != 0)
        {
            white_eg = (white_eg * 55) / 100;
        }
    } else if mg_phase == 4 {
        // Pure Rook endgame with all pawns on a single wing is strongly drawish
        let wr = count_bits(board.pieces[0][Piece::Rook.index()]);
        let br = count_bits(board.pieces[1][Piece::Rook.index()]);
        let both_p = pawns_bb[0] | pawns_bb[1];
        if wr == 1
            && br == 1
            && both_p != 0
            && ((both_p & QUEENSIDE_FILES) == 0 || (both_p & KINGSIDE_FILES) == 0)
        {
            white_eg = (white_eg * 85) / 100;
        }
    } else if mg_phase == 6 {
        // Opposite-colored bishops + rooks endgame dampening
        let wb = board.pieces[0][Piece::Bishop.index()];
        let bb = board.pieces[1][Piece::Bishop.index()];
        let wr = count_bits(board.pieces[0][Piece::Rook.index()]);
        let br = count_bits(board.pieces[1][Piece::Rook.index()]);
        if wr == 1
            && br == 1
            && count_bits(wb) == 1
            && count_bits(bb) == 1
            && ((wb & DARK_SQUARES) != 0) != ((bb & DARK_SQUARES) != 0)
        {
            white_eg = (white_eg * 78) / 100;
        }
    }

    // Zero-pawn stronger-side drawish scaling (prevents liquidating the last pawn into dead drawn K+R+B vs K+R, K+N vs K+P, K+N+N vs K)
    if phase <= 10 && white_eg != 0 {
        let stronger = if white_eg > 0 { 0 } else { 1 };
        if pawns_bb[stronger] == 0 {
            let weaker = stronger ^ 1;
            let sn = count_bits(board.pieces[stronger][Piece::Knight.index()]) as i32;
            let sb = count_bits(board.pieces[stronger][Piece::Bishop.index()]) as i32;
            let sr = count_bits(board.pieces[stronger][Piece::Rook.index()]) as i32;
            let sq = count_bits(board.pieces[stronger][Piece::Queen.index()]) as i32;
            let wn = count_bits(board.pieces[weaker][Piece::Knight.index()]) as i32;
            let wb = count_bits(board.pieces[weaker][Piece::Bishop.index()]) as i32;
            let wr = count_bits(board.pieces[weaker][Piece::Rook.index()]) as i32;
            let wq = count_bits(board.pieces[weaker][Piece::Queen.index()]) as i32;
            let npm_s = sn * 320 + sb * 330 + sr * 500 + sq * 950;
            let npm_w = wn * 320 + wb * 330 + wr * 500 + wq * 950;
            if sq == 0 && sr == 0 && sb == 0 && sn == 2 && npm_w == 0 {
                white_eg /= 8;
            } else if npm_s - npm_w <= 360 {
                white_eg = (white_eg * 25) / 100;
            }
        }
    }

    if phase <= 6 && white_eg.abs() >= 250 {
        if white_eg > 0 && !board.has_non_pawn_material(Color::Black) {
            white_eg += center_distance(king_sq[1]) * 14
                + (14 - manhattan_dist(king_sq[0], king_sq[1])) * 6;
        } else if white_eg < 0 && !board.has_non_pawn_material(Color::White) {
            white_eg -= center_distance(king_sq[0]) * 14
                + (14 - manhattan_dist(king_sq[0], king_sq[1])) * 6;
        }
    }

    let mut score_white = (white_mg * mg_phase + white_eg * eg_phase) / 24;

    // 50-move draw dampening: smoothly scale eval down as halfmove approaches 100
    if board.halfmove >= 40 {
        let scale = (100 - board.halfmove.min(100) as i32).max(0);
        score_white = (score_white * scale) / 60;
    }

    if board.side == Color::White {
        score_white + W::TEMPO
    } else {
        -score_white + W::TEMPO
    }
}

/// Evaluates the position using default parameters and no persistent PawnTable.
pub fn evaluate(board: &Board, weights: &StyleWeights) -> i32 {
    evaluate_with_params(board, weights, &EvalParams::default(), None)
}

/// Full parameterized evaluation (used by search and Texel Tuner).
pub fn evaluate_with_params(
    board: &Board,
    weights: &StyleWeights,
    params: &EvalParams,
    mut pawn_tt: Option<&mut PawnTable>,
) -> i32 {
    let mut mg = [0i32; 2];
    let mut eg = [0i32; 2];
    let mut phase = 0i32;

    let all_occ = board.all_occupied;
    let pawns_bb = [
        board.pieces[0][Piece::Pawn.index()],
        board.pieces[1][Piece::Pawn.index()],
    ];
    let pawn_att = [
        pawn_attacks_bb(Color::White, pawns_bb[0]),
        pawn_attacks_bb(Color::Black, pawns_bb[1]),
    ];
    let king_sq = [
        board.king_square(Color::White),
        board.king_square(Color::Black),
    ];
    let king_zone = [
        KING_ATTACKS[king_sq[0] as usize]
            | bit(king_sq[0])
            | ((KING_ATTACKS[king_sq[0] as usize] & !0xFF00_0000_0000_0000) << 8),
        KING_ATTACKS[king_sq[1] as usize]
            | bit(king_sq[1])
            | ((KING_ATTACKS[king_sq[1] as usize] & !0x0000_0000_0000_00FF) >> 8),
    ];

    let pawn_key = compute_pawn_key(pawns_bb[0], pawns_bb[1]);
    let (struct_mg, struct_eg, passed_bb) = if let Some(ref mut ptt) = pawn_tt {
        let idx = (pawn_key as usize) & PAWN_TT_MASK;
        let entry = ptt.entries[idx];
        if entry.key == pawn_key {
            (
                [entry.mg[0] as i32, entry.mg[1] as i32],
                [entry.eg[0] as i32, entry.eg[1] as i32],
                entry.passed,
            )
        } else {
            let (smg, seg, pbb) = eval_pawn_structure(pawns_bb, pawn_att, params);
            ptt.entries[idx] = PawnEntry {
                key: pawn_key,
                mg: [smg[0] as i16, smg[1] as i16],
                eg: [seg[0] as i16, seg[1] as i16],
                passed: pbb,
            };
            (smg, seg, pbb)
        }
    } else {
        eval_pawn_structure(pawns_bb, pawn_att, params)
    };

    let total_pawns = (count_bits(pawns_bb[0]) + count_bits(pawns_bb[1])) as i32;
    let knight_pawn_adj = (total_pawns - 8) * 2;
    let rook_pawn_adj = (8 - total_pawns) * 3;

    for c_idx in 0..2 {
        let color = if c_idx == 0 { Color::White } else { Color::Black };
        let opp_idx = c_idx ^ 1;
        let own_occ = board.occupied[c_idx];
        let own_pawns = pawns_bb[c_idx];
        let opp_pawns = pawns_bb[opp_idx];
        let opp_pawn_att = pawn_att[opp_idx];
        let own_pawn_att = pawn_att[c_idx];
        let opp_king_zone = king_zone[opp_idx];

        // 1. Material + PSQTs + game phase
        for p_idx in 0..6 {
            let mut bb = board.pieces[c_idx][p_idx];
            let mval = if p_idx < 5 { params.mg_value[p_idx] } else { 0 };
            let eval = if p_idx < 5 { params.eg_value[p_idx] } else { 0 };
            while bb != 0 {
                let sq = pop_lsb(&mut bb);
                let psqt_idx = if c_idx == 0 {
                    (sq ^ 56) as usize
                } else {
                    sq as usize
                };
                mg[c_idx] += mval + W::MG_PSQT[p_idx][psqt_idx];
                eg[c_idx] += eval + W::EG_PSQT[p_idx][psqt_idx];
                phase += PHASE_INC[p_idx];
            }
        }

        let n_count = count_bits(board.pieces[c_idx][Piece::Knight.index()]) as i32;
        let r_count = count_bits(board.pieces[c_idx][Piece::Rook.index()]) as i32;
        mg[c_idx] += n_count * knight_pawn_adj + r_count * rook_pawn_adj;
        eg[c_idx] += n_count * (knight_pawn_adj / 2) + r_count * rook_pawn_adj;

        // 2. Bishop pair
        if count_bits(board.pieces[c_idx][Piece::Bishop.index()]) >= 2 {
            mg[c_idx] += params.bishop_pair_mg;
            eg[c_idx] += params.bishop_pair_eg;
        }

        // 3. Pawn threats
        let opp_minors = board.pieces[opp_idx][Piece::Knight.index()]
            | board.pieces[opp_idx][Piece::Bishop.index()];
        let opp_rooks = board.pieces[opp_idx][Piece::Rook.index()];
        let opp_queens = board.pieces[opp_idx][Piece::Queen.index()];
        let minor_threats = count_bits(own_pawn_att & opp_minors) as i32;
        let rook_threats = count_bits(own_pawn_att & opp_rooks) as i32;
        let queen_threats = count_bits(own_pawn_att & opp_queens) as i32;
        mg[c_idx] += minor_threats * W::THREAT_MINOR_MG
            + rook_threats * W::THREAT_ROOK_MG
            + queen_threats * W::THREAT_QUEEN_MG;
        eg[c_idx] += minor_threats * W::THREAT_MINOR_EG
            + rook_threats * W::THREAT_ROOK_EG
            + queen_threats * W::THREAT_QUEEN_EG;

        // 4. Pawn structure + passed pawns
        mg[c_idx] += (struct_mg[c_idx] * weights.pawn_structure) / 100;
        eg[c_idx] += (struct_eg[c_idx] * weights.pawn_structure) / 100;

        let mut passed_mg = 0i32;
        let mut passed_eg = 0i32;
        let mut passers = passed_bb[c_idx];
        while passers != 0 {
            let sq = pop_lsb(&mut passers);
            let r = rank_of(sq) as usize;
            let rel_rank = if c_idx == 0 { r } else { 7 - r };
            let mut pm = W::PASSED_PAWN_MG[rel_rank];
            let mut pe = W::PASSED_PAWN_EG[rel_rank];
            if (own_pawn_att & bit(sq)) != 0 {
                pm += 12;
                pe += 18;
            }
            // Connected passed pawns (adjacent file, same or neighboring rank)
            if rel_rank >= 2 {
                let f = file_of(sq) as usize;
                let rank_band = RANK_MASKS[r]
                    | if r > 0 { RANK_MASKS[r - 1] } else { 0 }
                    | if r < 7 { RANK_MASKS[r + 1] } else { 0 };
                if (passed_bb[c_idx] & ADJACENT_FILES[f] & rank_band) != 0 {
                    pm += (rel_rank as i32) * 4;
                    pe += (rel_rank as i32) * (rel_rank as i32) * 2;
                }
            }
            if rel_rank >= 3 {
                let push_sq = if c_idx == 0 { sq + 8 } else { sq - 8 };
                let own_d = chebyshev_dist(king_sq[c_idx], push_sq);
                let opp_d = chebyshev_dist(king_sq[opp_idx], push_sq);
                pe += (opp_d * 5 - own_d * 2) * (rel_rank as i32 - 2);
                if (all_occ & bit(push_sq)) == 0 {
                    pe += (rel_rank as i32) * 4;
                }
            }
            passed_mg += pm;
            passed_eg += pe;
        }
        mg[c_idx] += (passed_mg * weights.passed_pawns) / 100;
        eg[c_idx] += (passed_eg * weights.passed_pawns) / 100;

        // 5. Safe Mobility, Knight Outposts, Rook Activity, and King Attack Units
        let safe_squares = !own_occ & !opp_pawn_att;
        let mut mob_mg = 0i32;
        let mut mob_eg = 0i32;
        let mut king_attackers = 0i32;
        let mut king_attack_weight = 0i32;

        let mut knights = board.pieces[c_idx][Piece::Knight.index()];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            let att = KNIGHT_ATTACKS[sq as usize];
            let mob = count_bits(att & safe_squares) as i32;
            mob_mg += (mob - 4) * W::MOB_KNIGHT_MG;
            mob_eg += (mob - 4) * W::MOB_KNIGHT_EG;

            let rel_rank = if c_idx == 0 {
                rank_of(sq)
            } else {
                7 - rank_of(sq)
            };
            if (3..=5).contains(&rel_rank)
                && (own_pawn_att & bit(sq)) != 0
                && (outpost_enemy_mask(color, sq) & opp_pawns) == 0
            {
                mob_mg += params.outpost_mg;
                mob_eg += params.outpost_eg;
            }

            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 2 * count_bits(att & opp_king_zone) as i32;
            }
        }

        let mut bishops = board.pieces[c_idx][Piece::Bishop.index()];
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let att = bishop_attacks(sq, all_occ);
            let mob = count_bits(att & safe_squares) as i32;
            mob_mg += (mob - 6) * W::MOB_BISHOP_MG;
            mob_eg += (mob - 6) * W::MOB_BISHOP_EG;

            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 2 * count_bits(att & opp_king_zone) as i32;
            }
        }

        let mut rooks = board.pieces[c_idx][Piece::Rook.index()];
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            let f = file_of(sq) as usize;
            let r = rank_of(sq);
            let att = rook_attacks(sq, all_occ);
            let mob = count_bits(att & safe_squares) as i32;
            mob_mg += (mob - 7) * W::MOB_ROOK_MG;
            mob_eg += (mob - 7) * W::MOB_ROOK_EG;

            let file_mask = FILE_MASKS[f];
            if (own_pawns & file_mask) == 0 {
                if (opp_pawns & file_mask) == 0 {
                    mob_mg += params.rook_open_mg;
                    mob_eg += params.rook_open_eg;
                } else {
                    mob_mg += params.rook_semi_mg;
                    mob_eg += params.rook_semi_eg;
                }
            }
            if (c_idx == 0 && r == 6) || (c_idx == 1 && r == 1) {
                mob_mg += params.rook_7th_mg;
                mob_eg += params.rook_7th_eg;
            }

            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 3 * count_bits(att & opp_king_zone) as i32;
            }
        }

        let mut queens = board.pieces[c_idx][Piece::Queen.index()];
        while queens != 0 {
            let sq = pop_lsb(&mut queens);
            let att = queen_attacks(sq, all_occ);
            let mob = count_bits(att & safe_squares) as i32;
            mob_mg += (mob - 14) * W::MOB_QUEEN_MG;
            mob_eg += (mob - 14) * W::MOB_QUEEN_EG;
            // Trapped / poisoned-pawn queen penalty (Game 4 ...Qxb2 fix!)
            if mob <= 3 {
                mob_mg -= (4 - mob) * 14;
            }

            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 5 * count_bits(att & opp_king_zone) as i32;
            }
        }

        // Middlegame center space control (safe squares on files C-F behind own pawns)
        let center_space_mask: Bitboard = if c_idx == 0 {
            0x0000_0000_3C3C_3C00
        } else {
            0x003C_3C3C_0000_0000
        };
        let behind_pawns = if c_idx == 0 {
            (own_pawns >> 8) | (own_pawns >> 16) | (own_pawns >> 24)
        } else {
            (own_pawns << 8) | (own_pawns << 16) | (own_pawns << 24)
        };
        let safe_space = count_bits(center_space_mask & !own_pawns & !opp_pawn_att) as i32;
        let sheltered_space =
            count_bits(center_space_mask & behind_pawns & !own_pawns & !opp_pawn_att) as i32;
        mg[c_idx] += (safe_space + sheltered_space * 2) * W::CENTER_SPACE_MG / 2;

        mg[c_idx] += (mob_mg * weights.mobility) / 100;
        eg[c_idx] += (mob_eg * weights.mobility) / 100;

        // 6. King Safety
        let mut ks_mg = 0i32;
        if king_attackers >= 2 && board.pieces[c_idx][Piece::Queen.index()] != 0 {
            let danger = (((king_attack_weight * king_attack_weight) / 2)
                * params.king_attack_scale
                / 100)
                .min(440);
            ks_mg += danger;
        }

        if opp_queens != 0 {
            let ksq = king_sq[c_idx];
            let kf = file_of(ksq) as usize;
            let kr = rank_of(ksq);

            let shield_files = FILE_MASKS[kf] | ADJACENT_FILES[kf];
            let shield_ranks = if c_idx == 0 {
                if kr <= 1 {
                    (0xFFu64 << 8) | (0xFFu64 << 16)
                } else {
                    0
                }
            } else if kr >= 6 {
                (0xFFu64 << 48) | (0xFFu64 << 40)
            } else {
                0
            };

            if shield_ranks != 0 {
                let shield_pawns = count_bits(own_pawns & shield_files & shield_ranks) as i32;
                ks_mg += shield_pawns * params.king_shield_mg;
            }

            if (own_pawns & FILE_MASKS[kf]) == 0 {
                ks_mg += W::KING_OPEN_OWN_MG;
                if ((pawns_bb[0] | pawns_bb[1]) & FILE_MASKS[kf]) == 0 {
                    ks_mg += W::KING_OPEN_BOTH_MG;
                }
            }
        }

        mg[c_idx] += (ks_mg * weights.king_safety) / 100;
    }

    let mg_phase = phase.min(24);
    let eg_phase = 24 - mg_phase;

    let white_mg = mg[0] - mg[1];
    let mut white_eg = eg[0] - eg[1];

    if mg_phase == 0 {
        // Pure pawn endgame: king centralization & opposition activity matter hugely (Game 6 fix!)
        let k_act_w = (4 - center_distance(king_sq[0])) * 6;
        let k_act_b = (4 - center_distance(king_sq[1])) * 6;
        white_eg += k_act_w - k_act_b;
    } else if mg_phase == 2 {
        let wb = board.pieces[0][Piece::Bishop.index()];
        let bb = board.pieces[1][Piece::Bishop.index()];
        if count_bits(wb) == 1
            && count_bits(bb) == 1
            && ((wb & DARK_SQUARES) != 0) != ((bb & DARK_SQUARES) != 0)
        {
            white_eg = (white_eg * 55) / 100;
        }
    } else if mg_phase == 4 {
        // Pure Rook endgame with all pawns on a single wing is strongly drawish
        let wr = count_bits(board.pieces[0][Piece::Rook.index()]);
        let br = count_bits(board.pieces[1][Piece::Rook.index()]);
        let both_p = pawns_bb[0] | pawns_bb[1];
        if wr == 1
            && br == 1
            && both_p != 0
            && ((both_p & QUEENSIDE_FILES) == 0 || (both_p & KINGSIDE_FILES) == 0)
        {
            white_eg = (white_eg * 85) / 100;
        }
    } else if mg_phase == 6 {
        // Opposite-colored bishops + rooks endgame dampening
        let wb = board.pieces[0][Piece::Bishop.index()];
        let bb = board.pieces[1][Piece::Bishop.index()];
        let wr = count_bits(board.pieces[0][Piece::Rook.index()]);
        let br = count_bits(board.pieces[1][Piece::Rook.index()]);
        if wr == 1
            && br == 1
            && count_bits(wb) == 1
            && count_bits(bb) == 1
            && ((wb & DARK_SQUARES) != 0) != ((bb & DARK_SQUARES) != 0)
        {
            white_eg = (white_eg * 78) / 100;
        }
    }

    // Zero-pawn stronger-side drawish scaling (prevents liquidating the last pawn into dead drawn K+R+B vs K+R, K+N vs K+P, K+N+N vs K)
    if phase <= 10 && white_eg != 0 {
        let stronger = if white_eg > 0 { 0 } else { 1 };
        if pawns_bb[stronger] == 0 {
            let weaker = stronger ^ 1;
            let sn = count_bits(board.pieces[stronger][Piece::Knight.index()]) as i32;
            let sb = count_bits(board.pieces[stronger][Piece::Bishop.index()]) as i32;
            let sr = count_bits(board.pieces[stronger][Piece::Rook.index()]) as i32;
            let sq = count_bits(board.pieces[stronger][Piece::Queen.index()]) as i32;
            let wn = count_bits(board.pieces[weaker][Piece::Knight.index()]) as i32;
            let wb = count_bits(board.pieces[weaker][Piece::Bishop.index()]) as i32;
            let wr = count_bits(board.pieces[weaker][Piece::Rook.index()]) as i32;
            let wq = count_bits(board.pieces[weaker][Piece::Queen.index()]) as i32;
            let npm_s = sn * 320 + sb * 330 + sr * 500 + sq * 950;
            let npm_w = wn * 320 + wb * 330 + wr * 500 + wq * 950;
            if sq == 0 && sr == 0 && sb == 0 && sn == 2 && npm_w == 0 {
                white_eg /= 8;
            } else if npm_s - npm_w <= 360 {
                white_eg = (white_eg * 25) / 100;
            }
        }
    }

    if phase <= 6 && white_eg.abs() >= 250 {
        if white_eg > 0 && !board.has_non_pawn_material(Color::Black) {
            white_eg += center_distance(king_sq[1]) * 14
                + (14 - manhattan_dist(king_sq[0], king_sq[1])) * 6;
        } else if white_eg < 0 && !board.has_non_pawn_material(Color::White) {
            white_eg -= center_distance(king_sq[0]) * 14
                + (14 - manhattan_dist(king_sq[0], king_sq[1])) * 6;
        }
    }

    let score_white = (white_mg * mg_phase + white_eg * eg_phase) / 24;

    if board.side == Color::White {
        score_white + params.tempo
    } else {
        -score_white + params.tempo
    }
}

/// Sparse linear trace of a board position (from White's perspective) for Adam Texel Tuning.
/// Parameter layout (total = NUM_TEXEL_PARAMS):
/// - `0..5`: MG_VALUE[0..5]
/// - `5..10`: EG_VALUE[0..5]
/// - `10..394`: MG_PSQT[0..6][0..64]
/// - `394..778`: EG_PSQT[0..6][0..64]
/// - `778..784`: PASSED_PAWN_MG[1..7]
/// - `784..790`: PASSED_PAWN_EG[1..7]
/// - `790..850`: 60 scalar strategic GM weights (see `IDX_SCALAR`)
pub const NUM_TEXEL_PARAMS: usize = 850;

pub const IDX_MG_VAL: usize = 0;
pub const IDX_EG_VAL: usize = 5;
pub const IDX_MG_PSQT: usize = 10;
pub const IDX_EG_PSQT: usize = 394;
pub const IDX_PASS_MG: usize = 778;
pub const IDX_PASS_EG: usize = 784;
pub const IDX_SCALAR: usize = 790;

pub struct LinearTrace {
    pub mg_phase: f32,
    pub eg_phase: f32,
    pub fixed_white_cp: f32,
    pub features: Vec<(u16, f32)>,
}

/// Extracts exact linear feature coefficients from White's perspective for Texel Gradient Descent.
pub fn extract_linear_trace(board: &Board) -> LinearTrace {
    let mut mg_feats: Vec<(u16, i32)> = Vec::with_capacity(48);
    let mut eg_feats: Vec<(u16, i32)> = Vec::with_capacity(48);
    let mut phase = 0i32;

    let all_occ = board.all_occupied;
    let pawns_bb = [
        board.pieces[0][Piece::Pawn.index()],
        board.pieces[1][Piece::Pawn.index()],
    ];
    let pawn_att = [
        pawn_attacks_bb(Color::White, pawns_bb[0]),
        pawn_attacks_bb(Color::Black, pawns_bb[1]),
    ];
    let king_sq = [
        board.king_square(Color::White),
        board.king_square(Color::Black),
    ];
    let king_zone = [
        KING_ATTACKS[king_sq[0] as usize]
            | bit(king_sq[0])
            | ((KING_ATTACKS[king_sq[0] as usize] & !0xFF00_0000_0000_0000) << 8),
        KING_ATTACKS[king_sq[1] as usize]
            | bit(king_sq[1])
            | ((KING_ATTACKS[king_sq[1] as usize] & !0x0000_0000_0000_00FF) >> 8),
    ];

    let total_pawns = (count_bits(pawns_bb[0]) + count_bits(pawns_bb[1])) as i32;
    let knight_pawn_adj = (total_pawns - 8) * 2;
    let rook_pawn_adj = (8 - total_pawns) * 3;
    let both_pawns = pawns_bb[0] | pawns_bb[1];
    let two_flank_pawns =
        (both_pawns & QUEENSIDE_FILES) != 0 && (both_pawns & KINGSIDE_FILES) != 0;
    let locked_center_pairs = count_bits((pawns_bb[0] & (pawns_bb[1] >> 8)) & CENTER_FILES) as i32;

    let mut fixed_mg = 0i32;
    let mut fixed_eg = 0i32;

    for c_idx in 0..2 {
        let sign = if c_idx == 0 { 1 } else { -1 };
        let color = if c_idx == 0 { Color::White } else { Color::Black };
        let opp_idx = c_idx ^ 1;
        let own_occ = board.occupied[c_idx];
        let own_pawns = pawns_bb[c_idx];
        let opp_pawns = pawns_bb[opp_idx];
        let opp_pawn_att = pawn_att[opp_idx];
        let own_pawn_att = pawn_att[c_idx];
        let opp_king_zone = king_zone[opp_idx];

        for p_idx in 0..6 {
            let mut bb = board.pieces[c_idx][p_idx];
            while bb != 0 {
                let sq = pop_lsb(&mut bb);
                let psqt_idx = if c_idx == 0 {
                    (sq ^ 56) as usize
                } else {
                    sq as usize
                };
                if p_idx < 5 {
                    mg_feats.push(((IDX_MG_VAL + p_idx) as u16, sign));
                    eg_feats.push(((IDX_EG_VAL + p_idx) as u16, sign));
                }
                mg_feats.push(((IDX_MG_PSQT + p_idx * 64 + psqt_idx) as u16, sign));
                eg_feats.push(((IDX_EG_PSQT + p_idx * 64 + psqt_idx) as u16, sign));
                phase += PHASE_INC[p_idx];
            }
        }

        let n_count = count_bits(board.pieces[c_idx][Piece::Knight.index()]) as i32;
        let b_bb = board.pieces[c_idx][Piece::Bishop.index()];
        let b_count = count_bits(b_bb) as i32;
        let r_bb = board.pieces[c_idx][Piece::Rook.index()];
        let r_count = count_bits(r_bb) as i32;
        let opp_rooks_bb = board.pieces[opp_idx][Piece::Rook.index()];
        fixed_mg += sign * (n_count * knight_pawn_adj + r_count * rook_pawn_adj);
        fixed_eg += sign * (n_count * (knight_pawn_adj / 2) + r_count * rook_pawn_adj);

        if two_flank_pawns {
            fixed_mg += sign * b_count * 6;
            eg_feats.push(((IDX_SCALAR + 43) as u16, sign * b_count)); // BISHOP_TWO_FLANK_EG
        }
        if locked_center_pairs > 0 {
            let kn_diff = n_count - b_count;
            if kn_diff != 0 {
                mg_feats.push(((IDX_SCALAR + 44) as u16, sign * kn_diff * locked_center_pairs));
                eg_feats.push(((IDX_SCALAR + 45) as u16, sign * kn_diff * locked_center_pairs));
            }
        }

        if b_count >= 2 {
            mg_feats.push(((IDX_SCALAR) as u16, sign)); // bishop_pair_mg
            eg_feats.push(((IDX_SCALAR + 1) as u16, sign)); // bishop_pair_eg
        } else if b_count == 1 {
            let same_color_mask = if (b_bb & DARK_SQUARES) != 0 {
                DARK_SQUARES
            } else {
                !DARK_SQUARES
            };
            let same_pawns_bb = own_pawns & same_color_mask;
            let same_pawns = count_bits(same_pawns_bb) as i32;
            let blocked_same = if c_idx == 0 {
                count_bits(same_pawns_bb & (all_occ >> 8)) as i32
            } else {
                count_bits(same_pawns_bb & (all_occ << 8)) as i32
            };
            fixed_mg -= sign * same_pawns * 2;
            fixed_eg -= sign * same_pawns * 4;
            if blocked_same > 0 {
                mg_feats.push(((IDX_SCALAR + 41) as u16, sign * blocked_same)); // BAD_BISHOP_FIXED_MG
                eg_feats.push(((IDX_SCALAR + 42) as u16, sign * blocked_same)); // BAD_BISHOP_FIXED_EG
            }
        }

        // Queenside majority & center pawn features
        let own_q_pawns = own_pawns & QUEENSIDE_FILES;
        let opp_q_pawns = opp_pawns & QUEENSIDE_FILES;
        if count_bits(own_q_pawns) > count_bits(opp_q_pawns) {
            let adv_ranks = if c_idx == 0 {
                0x0000_FF00_0000_0000 | 0x0000_00FF_0000_0000 | 0x0000_0000_FF00_0000
            } else {
                0x0000_0000_FF00_0000 | 0x0000_0000_00FF_0000 | 0x0000_0000_0000_FF00
            };
            let adv_q = count_bits(own_q_pawns & adv_ranks) as i32;
            mg_feats.push(((IDX_SCALAR + 49) as u16, sign)); // QUEENSIDE_MAJ_MG
            eg_feats.push(((IDX_SCALAR + 50) as u16, sign)); // QUEENSIDE_MAJ_EG
            if adv_q > 0 {
                eg_feats.push(((IDX_SCALAR + 51) as u16, sign * adv_q)); // QUEENSIDE_ADV_EG
            }
        }
        let center_ctrl = count_bits(own_pawn_att & CENTRAL_4) as i32;
        if center_ctrl > 0 {
            mg_feats.push(((IDX_SCALAR + 52) as u16, sign * center_ctrl)); // CENTER_CTRL_MG
        }
        let ext_center = if c_idx == 0 {
            0x0000_0018_3C00_0000u64
        } else {
            0x0000_003C_1800_0000u64
        };
        let cp = own_pawns & ext_center;
        if (cp & ((cp & NOT_FILE_H) << 1)) != 0 {
            mg_feats.push(((IDX_SCALAR + 53) as u16, sign)); // CENTER_DUO_MG
        }

        // Pawn structure + passed pawns
        let mut pawns = own_pawns;
        while pawns != 0 {
            let sq = pop_lsb(&mut pawns);
            let f = file_of(sq) as usize;
            let r = rank_of(sq);
            let rel_rank = if c_idx == 0 { r as usize } else { 7 - r as usize };
            let sq_bit = bit(sq);

            if count_bits(own_pawns & FILE_MASKS[f]) > 1 {
                mg_feats.push(((IDX_SCALAR + 2) as u16, sign)); // doubled_mg
                eg_feats.push(((IDX_SCALAR + 3) as u16, sign)); // doubled_eg
            }
            let adj_own = own_pawns & ADJACENT_FILES[f];
            if adj_own == 0 {
                mg_feats.push(((IDX_SCALAR + 4) as u16, sign)); // isolated_mg
                eg_feats.push(((IDX_SCALAR + 5) as u16, sign)); // isolated_eg
            } else {
                let phalanx_mask =
                    (((sq_bit & NOT_FILE_A) >> 1) | ((sq_bit & NOT_FILE_H) << 1)) & own_pawns;
                if phalanx_mask != 0 {
                    mg_feats.push(((IDX_SCALAR + 8) as u16, sign)); // phalanx_mg
                    eg_feats.push(((IDX_SCALAR + 9) as u16, sign)); // phalanx_eg
                }
                if (own_pawn_att & sq_bit) != 0 {
                    mg_feats.push(((IDX_SCALAR + 10) as u16, sign)); // protected_mg
                    eg_feats.push(((IDX_SCALAR + 11) as u16, sign)); // protected_eg
                }
                let stop_sq = if c_idx == 0 { sq + 8 } else { sq.saturating_sub(8) };
                if (adj_own & behind_or_same_mask(color, r)) == 0
                    && (opp_pawn_att & bit(stop_sq)) != 0
                {
                    mg_feats.push(((IDX_SCALAR + 6) as u16, sign)); // backward_mg
                    eg_feats.push(((IDX_SCALAR + 7) as u16, sign)); // backward_eg
                }
            }

            if (passed_pawn_mask(color, sq) & opp_pawns) == 0 && (1..=6).contains(&rel_rank) {
                mg_feats.push(((IDX_PASS_MG + rel_rank - 1) as u16, sign));
                eg_feats.push(((IDX_PASS_EG + rel_rank - 1) as u16, sign));
                if (own_pawn_att & sq_bit) != 0 {
                    fixed_mg += sign * 12;
                    fixed_eg += sign * 18;
                }
                if rel_rank >= 3 {
                    let push_sq = if c_idx == 0 { sq + 8 } else { sq - 8 };
                    let own_d = chebyshev_dist(king_sq[c_idx], push_sq);
                    let opp_d = chebyshev_dist(king_sq[opp_idx], push_sq);
                    fixed_eg += sign * (opp_d * 5 - own_d * 2) * (rel_rank as i32 - 2);
                    let behind_file = FILE_MASKS[f] & behind_or_same_mask(color, r) & !sq_bit;
                    if (r_bb & behind_file) != 0 {
                        mg_feats.push(((IDX_SCALAR + 39) as u16, sign)); // ROOK_BEHIND_PASSER_MG
                        eg_feats.push(((IDX_SCALAR + 40) as u16, sign)); // ROOK_BEHIND_PASSER_EG
                    }
                    if (opp_rooks_bb & behind_file) != 0 {
                        mg_feats.push(((IDX_SCALAR + 39) as u16, -sign));
                        eg_feats.push(((IDX_SCALAR + 40) as u16, -sign));
                    }
                    if (all_occ & bit(push_sq)) == 0 {
                        fixed_eg += sign * (rel_rank as i32) * 5;
                    }
                }
            }
        }

        // Pawn threats
        let opp_minors = board.pieces[opp_idx][Piece::Knight.index()]
            | board.pieces[opp_idx][Piece::Bishop.index()];
        let opp_rooks = board.pieces[opp_idx][Piece::Rook.index()];
        let opp_queens = board.pieces[opp_idx][Piece::Queen.index()];
        let mt = count_bits(own_pawn_att & opp_minors) as i32;
        let rt = count_bits(own_pawn_att & opp_rooks) as i32;
        let qt = count_bits(own_pawn_att & opp_queens) as i32;
        if mt > 0 {
            mg_feats.push(((IDX_SCALAR + 23) as u16, sign * mt));
            eg_feats.push(((IDX_SCALAR + 24) as u16, sign * mt));
        }
        if rt > 0 {
            mg_feats.push(((IDX_SCALAR + 25) as u16, sign * rt));
            eg_feats.push(((IDX_SCALAR + 26) as u16, sign * rt));
        }
        if qt > 0 {
            mg_feats.push(((IDX_SCALAR + 27) as u16, sign * qt));
            eg_feats.push(((IDX_SCALAR + 28) as u16, sign * qt));
        }

        // Mobility, Outposts, Rook files, King Attack
        let safe_squares = !own_occ & !opp_pawn_att;
        let mut king_attackers = 0i32;
        let mut king_attack_weight = 0i32;

        let mut knights = board.pieces[c_idx][Piece::Knight.index()];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            let att = KNIGHT_ATTACKS[sq as usize];
            let mob = count_bits(att & safe_squares) as i32 - 4;
            if mob != 0 {
                mg_feats.push(((IDX_SCALAR + 29) as u16, sign * mob));
                eg_feats.push(((IDX_SCALAR + 30) as u16, sign * mob));
            }
            let rel_rank = if c_idx == 0 { rank_of(sq) } else { 7 - rank_of(sq) };
            if (3..=5).contains(&rel_rank)
                && (own_pawn_att & bit(sq)) != 0
                && (outpost_enemy_mask(color, sq) & opp_pawns) == 0
            {
                mg_feats.push(((IDX_SCALAR + 18) as u16, sign));
                eg_feats.push(((IDX_SCALAR + 19) as u16, sign));
            }
            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 2 * count_bits(att & opp_king_zone) as i32;
            }
        }

        let mut bishops = b_bb;
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let att = bishop_attacks(sq, all_occ);
            let mob = count_bits(att & safe_squares) as i32 - 6;
            if mob != 0 {
                mg_feats.push(((IDX_SCALAR + 31) as u16, sign * mob));
                eg_feats.push(((IDX_SCALAR + 32) as u16, sign * mob));
            }
            let rel_rank = if c_idx == 0 { rank_of(sq) } else { 7 - rank_of(sq) };
            if (3..=5).contains(&rel_rank)
                && (own_pawn_att & bit(sq)) != 0
                && (outpost_enemy_mask(color, sq) & opp_pawns) == 0
            {
                mg_feats.push(((IDX_SCALAR + 46) as u16, sign)); // BISHOP_OUTPOST_MG
                eg_feats.push(((IDX_SCALAR + 47) as u16, sign)); // BISHOP_OUTPOST_EG
            }
            if (att & LONG_DIAG_MAIN) == LONG_DIAG_MAIN || (att & LONG_DIAG_ANTI) == LONG_DIAG_ANTI
            {
                mg_feats.push(((IDX_SCALAR + 48) as u16, sign)); // BISHOP_LONG_DIAG_MG
            }
            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 2 * count_bits(att & opp_king_zone) as i32;
            }
        }

        let mut rooks = r_bb;
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            let f = file_of(sq) as usize;
            let r = rank_of(sq);
            let att = rook_attacks(sq, all_occ);
            let mob = count_bits(att & safe_squares) as i32 - 7;
            if mob != 0 {
                mg_feats.push(((IDX_SCALAR + 33) as u16, sign * mob)); // MOB_ROOK_MG
                eg_feats.push(((IDX_SCALAR + 34) as u16, sign * mob)); // MOB_ROOK_EG
            }
            if (att & r_bb) != 0 {
                mg_feats.push(((IDX_SCALAR + 37) as u16, sign)); // ROOK_CONNECTED_MG
                eg_feats.push(((IDX_SCALAR + 38) as u16, sign)); // ROOK_CONNECTED_EG
            }
            let file_mask = FILE_MASKS[f];
            if (own_pawns & file_mask) == 0 {
                if (opp_pawns & file_mask) == 0 {
                    mg_feats.push(((IDX_SCALAR + 12) as u16, sign));
                    eg_feats.push(((IDX_SCALAR + 13) as u16, sign));
                } else {
                    mg_feats.push(((IDX_SCALAR + 14) as u16, sign));
                    eg_feats.push(((IDX_SCALAR + 15) as u16, sign));
                }
            }
            if (c_idx == 0 && r == 6) || (c_idx == 1 && r == 1) {
                mg_feats.push(((IDX_SCALAR + 16) as u16, sign));
                eg_feats.push(((IDX_SCALAR + 17) as u16, sign));
            }
            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 3 * count_bits(att & opp_king_zone) as i32;
            }
        }

        let mut queens = board.pieces[c_idx][Piece::Queen.index()];
        while queens != 0 {
            let sq = pop_lsb(&mut queens);
            let att = queen_attacks(sq, all_occ);
            let mob = count_bits(att & safe_squares) as i32 - 14;
            if mob != 0 {
                mg_feats.push(((IDX_SCALAR + 35) as u16, sign * mob)); // MOB_QUEEN_MG
                eg_feats.push(((IDX_SCALAR + 36) as u16, sign * mob)); // MOB_QUEEN_EG
            }
            if (att & opp_king_zone) != 0 {
                king_attackers += 1;
                king_attack_weight += 5 * count_bits(att & opp_king_zone) as i32;
            }
        }

        // Sheltered center space
        let center_space_mask: Bitboard = if c_idx == 0 {
            0x0000_0000_3C3C_3C00
        } else {
            0x003C_3C3C_0000_0000
        };
        let behind_pawns = if c_idx == 0 {
            (own_pawns >> 8) | (own_pawns >> 16) | (own_pawns >> 24)
        } else {
            (own_pawns << 8) | (own_pawns << 16) | (own_pawns << 24)
        };
        let safe_space = count_bits(center_space_mask & !own_pawns & !opp_pawn_att) as i32;
        let sheltered_space =
            count_bits(center_space_mask & behind_pawns & !own_pawns & !opp_pawn_att) as i32;
        let space_units = (safe_space + sheltered_space * 2) / 2;
        if space_units > 0 {
            mg_feats.push(((IDX_SCALAR + 54) as u16, sign * space_units)); // CENTER_SPACE_MG
        }

        if king_attackers >= 2 && board.pieces[c_idx][Piece::Queen.index()] != 0 {
            fixed_mg += sign * ((king_attack_weight * king_attack_weight) / 2).min(480);
        }

        if opp_queens != 0 {
            let ksq = king_sq[c_idx];
            let kf = file_of(ksq) as usize;
            let kr = rank_of(ksq);
            let shield_files = FILE_MASKS[kf] | ADJACENT_FILES[kf];
            let (shield_ranks, storm_ranks) = if c_idx == 0 {
                if kr <= 1 {
                    ((0xFFu64 << 8) | (0xFFu64 << 16), (0xFFu64 << 24) | (0xFFu64 << 32))
                } else {
                    (0, 0)
                }
            } else if kr >= 6 {
                ((0xFFu64 << 48) | (0xFFu64 << 40), (0xFFu64 << 32) | (0xFFu64 << 24))
            } else {
                (0, 0)
            };
            if shield_ranks != 0 {
                let sp = count_bits(own_pawns & shield_files & shield_ranks) as i32;
                if sp > 0 {
                    mg_feats.push(((IDX_SCALAR + 20) as u16, sign * sp));
                }
                let st = count_bits(opp_pawns & shield_files & storm_ranks) as i32;
                if st > 0 {
                    mg_feats.push(((IDX_SCALAR + 55) as u16, sign * st)); // KING_STORM_MG
                }
            }
            if (own_pawns & FILE_MASKS[kf]) == 0 {
                mg_feats.push(((IDX_SCALAR + 21) as u16, sign));
                if (both_pawns & FILE_MASKS[kf]) == 0 {
                    mg_feats.push(((IDX_SCALAR + 22) as u16, sign));
                }
            }
            let mut adj_open = 0i32;
            if kf > 0 && (own_pawns & FILE_MASKS[kf - 1]) == 0 {
                adj_open += 1;
            }
            if kf < 7 && (own_pawns & FILE_MASKS[kf + 1]) == 0 {
                adj_open += 1;
            }
            if adj_open > 0 {
                mg_feats.push(((IDX_SCALAR + 56) as u16, sign * adj_open)); // KING_ADJ_OPEN_MG
            }
            let exposed = (count_bits(queen_attacks(ksq, both_pawns)) as i32 - 8).max(0);
            if exposed > 0 {
                mg_feats.push(((IDX_SCALAR + 57) as u16, sign * exposed)); // KING_EXPOSURE_MG
            }
        } else if board.pieces[c_idx][Piece::Queen.index()] == 0 {
            let ksq = king_sq[c_idx];
            let k_rel_rank = if c_idx == 0 {
                rank_of(ksq) as i32
            } else {
                (7 - rank_of(ksq)) as i32
            };
            if k_rel_rank == 0 {
                eg_feats.push(((IDX_SCALAR + 58) as u16, -sign * 2)); // KING_ACTIVE_EG
            } else if k_rel_rank >= 2 {
                eg_feats.push(((IDX_SCALAR + 58) as u16, sign * (k_rel_rank.min(5) - 1)));
            }
            let att_p = count_bits(KING_ATTACKS[ksq as usize] & opp_pawns) as i32;
            if att_p > 0 {
                eg_feats.push(((IDX_SCALAR + 59) as u16, sign * att_p)); // KING_PAWN_ATTACK_EG
            }
        }
    }

    let mg_phase = (phase.min(24) as f32) / 24.0;
    let eg_phase = ((24 - phase.min(24)) as f32) / 24.0;

    // Combine into a single sparse (idx, coeff) vector scaled by mg_phase / eg_phase
    let mut combined: Vec<(u16, f32)> = Vec::with_capacity(mg_feats.len() + eg_feats.len());
    for (idx, c) in mg_feats {
        combined.push((idx, (c as f32) * mg_phase));
    }
    for (idx, c) in eg_feats {
        combined.push((idx, (c as f32) * eg_phase));
    }
    let fixed_white_cp = (fixed_mg as f32) * mg_phase + (fixed_eg as f32) * eg_phase
        + if board.side == Color::White { W::TEMPO as f32 } else { -(W::TEMPO as f32) };

    LinearTrace {
        mg_phase,
        eg_phase,
        fixed_white_cp,
        features: combined,
    }
}
