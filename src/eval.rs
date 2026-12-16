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
const WHITE_5TH_TO_7TH: Bitboard = (0xFFu64 << 32) | (0xFFu64 << 40) | (0xFFu64 << 48);
const BLACK_5TH_TO_7TH: Bitboard = (0xFFu64 << 8) | (0xFFu64 << 16) | (0xFFu64 << 24);

// Non-linear diminishing-returns safe-square mobility tables (MG / EG)
const KNIGHT_MOB_MG: [i32; 9] = [-34, -18, -8, -2, 3, 7, 11, 14, 16];
const KNIGHT_MOB_EG: [i32; 9] = [-52, -32, -16, -5, 4, 12, 19, 24, 28];

const BISHOP_MOB_MG: [i32; 14] = [-44, -26, -12, -5, 1, 6, 10, 14, 18, 21, 24, 26, 28, 29];
const BISHOP_MOB_EG: [i32; 14] = [-48, -32, -18, -9, -2, 4, 10, 15, 20, 24, 28, 31, 33, 35];

const ROOK_MOB_MG: [i32; 15] = [-26, -16, -9, -5, -2, 1, 3, 5, 7, 9, 11, 12, 13, 14, 15];
const ROOK_MOB_EG: [i32; 15] = [-44, -28, -16, -9, -3, 2, 7, 11, 15, 19, 22, 25, 27, 29, 30];

const QUEEN_MOB_MG: [i32; 28] = [
    -45, -32, -22, -14, -8, -4, -1, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15, 16, 16, 17,
    17, 18, 18,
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

impl EvalParams {
    #[inline]
    fn has_default_pawn_weights(&self) -> bool {
        self.doubled_mg == W::DOUBLED_MG
            && self.doubled_eg == W::DOUBLED_EG
            && self.isolated_mg == W::ISOLATED_MG
            && self.isolated_eg == W::ISOLATED_EG
            && self.backward_mg == W::BACKWARD_MG
            && self.backward_eg == W::BACKWARD_EG
            && self.phalanx_mg == W::PHALANX_MG
            && self.phalanx_eg == W::PHALANX_EG
    }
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
fn file_set_mask(mut bb: Bitboard) -> u8 {
    bb |= bb >> 32;
    bb |= bb >> 16;
    bb |= bb >> 8;
    (bb & 0xFF) as u8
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
    if h == 0 {
        1
    } else {
        h
    }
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
        let color = if c_idx == 0 {
            Color::White
        } else {
            Color::Black
        };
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
                if (adj_own & behind_or_same_mask(color, r)) == 0 && (opp_att & bit(stop_sq)) != 0 {
                    struct_mg[c_idx] += params.backward_mg;
                    struct_eg[c_idx] += params.backward_eg;
                }
            }

            let front_own = own_pawns & FILE_MASKS[f] & forward_mask(color, r);
            if front_own == 0 && (passed_pawn_mask(color, sq) & opp_pawns) == 0 {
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

#[inline(always)]
fn has_advanced_passers(wp: Bitboard, bp: Bitboard) -> bool {
    let w_cand = wp & WHITE_5TH_TO_7TH;
    if w_cand != 0 {
        let bp_files = bp | ((bp & NOT_FILE_A) >> 1) | ((bp & NOT_FILE_H) << 1);
        let mut b_span = bp_files >> 8;
        b_span |= b_span >> 8;
        b_span |= b_span >> 16;
        b_span |= b_span >> 32;
        if (w_cand & !b_span) != 0 {
            return true;
        }
    }
    let b_cand = bp & BLACK_5TH_TO_7TH;
    if b_cand != 0 {
        let wp_files = wp | ((wp & NOT_FILE_A) >> 1) | ((wp & NOT_FILE_H) << 1);
        let mut w_span = wp_files << 8;
        w_span |= w_span << 8;
        w_span |= w_span << 16;
        w_span |= w_span << 32;
        if (b_cand & !w_span) != 0 {
            return true;
        }
    }
    false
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
    let wp = board.pieces[0][Piece::Pawn.index()];
    let bp = board.pieces[1][Piece::Pawn.index()];
    if weights.is_neutral()
        && board.phase > 8
        && board.halfmove < 40
        && wp != 0
        && bp != 0
        && !has_advanced_passers(wp, bp)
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

/// Zero-cost monomorphized evaluation sink unifying `evaluate_core`, `evaluate_with_params`,
/// and `extract_linear_trace` into one single evaluation implementation.
trait EvalSink {
    const IS_TRACE: bool = false;

    fn init_material_psqt(&mut self, board: &Board) -> ([i32; 2], [i32; 2], i32);

    fn pawn_structure(
        &mut self,
        pawns_bb: [Bitboard; 2],
        pawn_att: [Bitboard; 2],
    ) -> ([i32; 2], [i32; 2], [Bitboard; 2]);

    #[inline(always)]
    fn bishop_pair_mg(&self) -> i32 {
        W::BISHOP_PAIR_MG
    }
    #[inline(always)]
    fn bishop_pair_eg(&self) -> i32 {
        W::BISHOP_PAIR_EG
    }
    #[inline(always)]
    fn rook_open_mg(&self) -> i32 {
        W::ROOK_OPEN_MG
    }
    #[inline(always)]
    fn rook_open_eg(&self) -> i32 {
        W::ROOK_OPEN_EG
    }
    #[inline(always)]
    fn rook_semi_mg(&self) -> i32 {
        W::ROOK_SEMI_MG
    }
    #[inline(always)]
    fn rook_semi_eg(&self) -> i32 {
        W::ROOK_SEMI_EG
    }
    #[inline(always)]
    fn rook_7th_mg(&self) -> i32 {
        W::ROOK_7TH_MG
    }
    #[inline(always)]
    fn rook_7th_eg(&self) -> i32 {
        W::ROOK_7TH_EG
    }
    #[inline(always)]
    fn outpost_mg(&self) -> i32 {
        W::OUTPOST_MG
    }
    #[inline(always)]
    fn outpost_eg(&self) -> i32 {
        W::OUTPOST_EG
    }
    #[inline(always)]
    fn king_shield_mg(&self) -> i32 {
        W::KING_SHIELD_MG
    }
    #[inline(always)]
    fn king_attack_scale(&self) -> i32 {
        100
    }
    #[inline(always)]
    fn tempo(&self) -> i32 {
        W::TEMPO
    }

    #[inline(always)]
    fn trace_mg(&mut self, _idx: usize, _coeff: f32) {}
    #[inline(always)]
    fn trace_eg(&mut self, _idx: usize, _coeff: f32) {}
    #[inline(always)]
    fn trace_fixed_mg(&mut self, _cp: f32) {}
    #[inline(always)]
    fn trace_fixed_eg(&mut self, _cp: f32) {}
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn trace_finalize(
        &mut self,
        _mg_phase: i32,
        _eg_phase: i32,
        _mg_win_scale: f32,
        _eg_draw_scale: f32,
        _post_scale_fixed_eg: f32,
        _hm_scale: f32,
        _side: Color,
    ) {
    }
}

struct FastCoreSink<'a> {
    ptt: &'a mut PawnTable,
}

impl EvalSink for FastCoreSink<'_> {
    #[inline(always)]
    fn init_material_psqt(&mut self, board: &Board) -> ([i32; 2], [i32; 2], i32) {
        (board.psqt_mg, board.psqt_eg, board.phase)
    }

    #[inline(always)]
    fn pawn_structure(
        &mut self,
        pawns_bb: [Bitboard; 2],
        pawn_att: [Bitboard; 2],
    ) -> ([i32; 2], [i32; 2], [Bitboard; 2]) {
        let pawn_key = compute_pawn_key(pawns_bb[0], pawns_bb[1]);
        let idx = (pawn_key as usize) & PAWN_TT_MASK;
        let entry = self.ptt.entries[idx];
        if entry.key == pawn_key {
            (
                [entry.mg[0] as i32, entry.mg[1] as i32],
                [entry.eg[0] as i32, entry.eg[1] as i32],
                entry.passed,
            )
        } else {
            let params = EvalParams::default();
            let (smg, seg, pbb) = eval_pawn_structure(pawns_bb, pawn_att, &params);
            self.ptt.entries[idx] = PawnEntry {
                key: pawn_key,
                mg: [smg[0] as i16, smg[1] as i16],
                eg: [seg[0] as i16, seg[1] as i16],
                passed: pbb,
            };
            (smg, seg, pbb)
        }
    }
}

struct ParamSink<'a> {
    params: &'a EvalParams,
    ptt: Option<&'a mut PawnTable>,
}

impl EvalSink for ParamSink<'_> {
    #[inline]
    fn init_material_psqt(&mut self, board: &Board) -> ([i32; 2], [i32; 2], i32) {
        let mut mg = [0i32; 2];
        let mut eg = [0i32; 2];
        let mut phase = 0i32;
        for c_idx in 0..2 {
            for p_idx in 0..6 {
                let mut bb = board.pieces[c_idx][p_idx];
                let mval = if p_idx < 5 {
                    self.params.mg_value[p_idx]
                } else {
                    0
                };
                let eval = if p_idx < 5 {
                    self.params.eg_value[p_idx]
                } else {
                    0
                };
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
        }
        (mg, eg, phase)
    }

    #[inline]
    fn pawn_structure(
        &mut self,
        pawns_bb: [Bitboard; 2],
        pawn_att: [Bitboard; 2],
    ) -> ([i32; 2], [i32; 2], [Bitboard; 2]) {
        if self.params.has_default_pawn_weights() {
            if let Some(ref mut ptt) = self.ptt {
                let pawn_key = compute_pawn_key(pawns_bb[0], pawns_bb[1]);
                let idx = (pawn_key as usize) & PAWN_TT_MASK;
                let entry = ptt.entries[idx];
                if entry.key == pawn_key {
                    return (
                        [entry.mg[0] as i32, entry.mg[1] as i32],
                        [entry.eg[0] as i32, entry.eg[1] as i32],
                        entry.passed,
                    );
                }
                let (smg, seg, pbb) = eval_pawn_structure(pawns_bb, pawn_att, self.params);
                ptt.entries[idx] = PawnEntry {
                    key: pawn_key,
                    mg: [smg[0] as i16, smg[1] as i16],
                    eg: [seg[0] as i16, seg[1] as i16],
                    passed: pbb,
                };
                return (smg, seg, pbb);
            }
        }
        eval_pawn_structure(pawns_bb, pawn_att, self.params)
    }

    #[inline(always)]
    fn bishop_pair_mg(&self) -> i32 {
        self.params.bishop_pair_mg
    }
    #[inline(always)]
    fn bishop_pair_eg(&self) -> i32 {
        self.params.bishop_pair_eg
    }
    #[inline(always)]
    fn rook_open_mg(&self) -> i32 {
        self.params.rook_open_mg
    }
    #[inline(always)]
    fn rook_open_eg(&self) -> i32 {
        self.params.rook_open_eg
    }
    #[inline(always)]
    fn rook_semi_mg(&self) -> i32 {
        self.params.rook_semi_mg
    }
    #[inline(always)]
    fn rook_semi_eg(&self) -> i32 {
        self.params.rook_semi_eg
    }
    #[inline(always)]
    fn rook_7th_mg(&self) -> i32 {
        self.params.rook_7th_mg
    }
    #[inline(always)]
    fn rook_7th_eg(&self) -> i32 {
        self.params.rook_7th_eg
    }
    #[inline(always)]
    fn outpost_mg(&self) -> i32 {
        self.params.outpost_mg
    }
    #[inline(always)]
    fn outpost_eg(&self) -> i32 {
        self.params.outpost_eg
    }
    #[inline(always)]
    fn king_shield_mg(&self) -> i32 {
        self.params.king_shield_mg
    }
    #[inline(always)]
    fn king_attack_scale(&self) -> i32 {
        self.params.king_attack_scale
    }
    #[inline(always)]
    fn tempo(&self) -> i32 {
        self.params.tempo
    }
}

struct TraceSink {
    mg_feats: Vec<(u16, f32)>,
    eg_feats: Vec<(u16, f32)>,
    fixed_mg: f32,
    fixed_eg: f32,
    result: Option<LinearTrace>,
}

impl TraceSink {
    fn new() -> Self {
        Self {
            mg_feats: Vec::with_capacity(64),
            eg_feats: Vec::with_capacity(64),
            fixed_mg: 0.0,
            fixed_eg: 0.0,
            result: None,
        }
    }
}

impl EvalSink for TraceSink {
    const IS_TRACE: bool = true;

    fn init_material_psqt(&mut self, board: &Board) -> ([i32; 2], [i32; 2], i32) {
        for (c_idx, color_pieces) in board.pieces.iter().enumerate() {
            let sign = if c_idx == 0 { 1.0f32 } else { -1.0f32 };
            for (p_idx, &bb_init) in color_pieces.iter().enumerate() {
                let mut bb = bb_init;
                while bb != 0 {
                    let sq = pop_lsb(&mut bb);
                    let psqt_idx = if c_idx == 0 {
                        (sq ^ 56) as usize
                    } else {
                        sq as usize
                    };
                    if p_idx < 5 {
                        self.mg_feats.push(((IDX_MG_VAL + p_idx) as u16, sign));
                        self.eg_feats.push(((IDX_EG_VAL + p_idx) as u16, sign));
                    }
                    self.mg_feats
                        .push(((IDX_MG_PSQT + p_idx * 64 + psqt_idx) as u16, sign));
                    self.eg_feats
                        .push(((IDX_EG_PSQT + p_idx * 64 + psqt_idx) as u16, sign));
                }
            }
        }
        (board.psqt_mg, board.psqt_eg, board.phase)
    }

    fn pawn_structure(
        &mut self,
        pawns_bb: [Bitboard; 2],
        pawn_att: [Bitboard; 2],
    ) -> ([i32; 2], [i32; 2], [Bitboard; 2]) {
        for c_idx in 0..2 {
            let sign = if c_idx == 0 { 1.0f32 } else { -1.0f32 };
            let color = if c_idx == 0 {
                Color::White
            } else {
                Color::Black
            };
            let opp_idx = c_idx ^ 1;
            let own_pawns = pawns_bb[c_idx];
            let own_att = pawn_att[c_idx];
            let opp_att = pawn_att[opp_idx];

            let mut pawns = own_pawns;
            while pawns != 0 {
                let sq = pop_lsb(&mut pawns);
                let f = file_of(sq) as usize;
                let r = rank_of(sq);
                let sq_bit = bit(sq);

                if count_bits(own_pawns & FILE_MASKS[f]) > 1 {
                    self.mg_feats.push(((IDX_SCALAR + 2) as u16, sign));
                    self.eg_feats.push(((IDX_SCALAR + 3) as u16, sign));
                }
                let adj_own = own_pawns & ADJACENT_FILES[f];
                if adj_own == 0 {
                    self.mg_feats.push(((IDX_SCALAR + 4) as u16, sign));
                    self.eg_feats.push(((IDX_SCALAR + 5) as u16, sign));
                } else {
                    let phalanx_mask =
                        (((sq_bit & NOT_FILE_A) >> 1) | ((sq_bit & NOT_FILE_H) << 1)) & own_pawns;
                    if phalanx_mask != 0 {
                        self.mg_feats.push(((IDX_SCALAR + 8) as u16, sign));
                        self.eg_feats.push(((IDX_SCALAR + 9) as u16, sign));
                    }
                    if (own_att & sq_bit) != 0 {
                        self.mg_feats.push(((IDX_SCALAR + 10) as u16, sign));
                        self.eg_feats.push(((IDX_SCALAR + 11) as u16, sign));
                    }
                    let stop_sq = if c_idx == 0 {
                        sq + 8
                    } else {
                        sq.saturating_sub(8)
                    };
                    if (adj_own & behind_or_same_mask(color, r)) == 0
                        && (opp_att & bit(stop_sq)) != 0
                    {
                        self.mg_feats.push(((IDX_SCALAR + 6) as u16, sign));
                        self.eg_feats.push(((IDX_SCALAR + 7) as u16, sign));
                    }
                }
            }
        }
        eval_pawn_structure(pawns_bb, pawn_att, &EvalParams::default())
    }

    #[inline(always)]
    fn trace_mg(&mut self, idx: usize, coeff: f32) {
        if coeff != 0.0 {
            self.mg_feats.push((idx as u16, coeff));
        }
    }
    #[inline(always)]
    fn trace_eg(&mut self, idx: usize, coeff: f32) {
        if coeff != 0.0 {
            self.eg_feats.push((idx as u16, coeff));
        }
    }
    #[inline(always)]
    fn trace_fixed_mg(&mut self, cp: f32) {
        self.fixed_mg += cp;
    }
    #[inline(always)]
    fn trace_fixed_eg(&mut self, cp: f32) {
        self.fixed_eg += cp;
    }
    fn trace_finalize(
        &mut self,
        mg_phase_i: i32,
        eg_phase_i: i32,
        mg_win_scale: f32,
        eg_draw_scale: f32,
        post_scale_fixed_eg: f32,
        hm_scale: f32,
        side: Color,
    ) {
        let mg_phase = (mg_phase_i as f32) / 24.0;
        let eg_phase = (eg_phase_i as f32) / 24.0;
        let mg_w = mg_phase * mg_win_scale * hm_scale;
        let eg_w = eg_phase * eg_draw_scale * hm_scale;
        let post_eg_w = eg_phase * hm_scale;

        let mut combined: Vec<(u16, f32)> =
            Vec::with_capacity(self.mg_feats.len() + self.eg_feats.len());
        if mg_w != 0.0 {
            for &(idx, c) in &self.mg_feats {
                combined.push((idx, c * mg_w));
            }
        }
        if eg_w != 0.0 {
            for &(idx, c) in &self.eg_feats {
                combined.push((idx, c * eg_w));
            }
        }
        let tempo_white = if side == Color::White {
            W::TEMPO as f32
        } else {
            -(W::TEMPO as f32)
        };
        let fixed_white_cp = self.fixed_mg * mg_w
            + self.fixed_eg * eg_w
            + post_scale_fixed_eg * post_eg_w
            + tempo_white;

        self.result = Some(LinearTrace {
            mg_phase,
            eg_phase,
            fixed_white_cp,
            features: combined,
        });
    }
}

/// Core fast evaluation with Incremental Material+PSQT+Phase, Non-Linear Mobility,
/// Connected Rooks, Bad-Bishop Penalty, Rule-of-the-Square Passers,
/// Enemy Pawn Storm & King Exposure, and Refined Endgame Draw Scaling.
#[inline]
fn evaluate_core(board: &Board, weights: &StyleWeights, ptt: &mut PawnTable) -> i32 {
    let mut sink = FastCoreSink { ptt };
    run_eval(board, weights, &mut sink)
}

#[inline]
fn run_eval<S: EvalSink>(board: &Board, weights: &StyleWeights, sink: &mut S) -> i32 {
    let (mut mg, mut eg, phase) = sink.init_material_psqt(board);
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

    let (struct_mg, struct_eg, passed_bb) = sink.pawn_structure(pawns_bb, pawn_att);

    let total_pawns = (count_bits(pawns_bb[0]) + count_bits(pawns_bb[1])) as i32;
    let knight_pawn_adj = (total_pawns - 8) * 2;
    let rook_pawn_adj = (8 - total_pawns) * 3;
    let both_pawns = pawns_bb[0] | pawns_bb[1];
    let two_flank_pawns = (both_pawns & QUEENSIDE_FILES) != 0 && (both_pawns & KINGSIDE_FILES) != 0;
    let locked_center_pairs = count_bits((pawns_bb[0] & (pawns_bb[1] >> 8)) & CENTER_FILES) as i32;

    // Per-side and per-piece attack maps (used by Fase 1.2 S-curve King Safety & Fase 1.3 LPDO Threats)
    let mut attacked_by = [[0u64; 6]; 2];
    let mut attacked_by_all = [0u64; 2];
    let mut attacked_by2 = [0u64; 2];
    let mut king_attackers = [0i32; 2];
    let mut king_attack_units = [0i32; 2];

    for c_idx in 0..2 {
        let p_att = pawn_att[c_idx];
        let k_att = KING_ATTACKS[king_sq[c_idx] as usize];
        let pawns = pawns_bb[c_idx];
        let pawn_dbl = if c_idx == 0 {
            ((pawns & NOT_FILE_A) << 7) & ((pawns & NOT_FILE_H) << 9)
        } else {
            ((pawns & NOT_FILE_H) >> 7) & ((pawns & NOT_FILE_A) >> 9)
        };
        attacked_by[c_idx][Piece::Pawn.index()] = p_att;
        attacked_by[c_idx][Piece::King.index()] = k_att;
        attacked_by2[c_idx] = pawn_dbl | (p_att & k_att);
        attacked_by_all[c_idx] = p_att | k_att;

        // Advanced pawn spearhead directly attacking enemy king's immediate ring (e.g. f6/h6 thorn pawn)
        let opp_idx = c_idx ^ 1;
        let pawn_ring_hits = count_bits(p_att & KING_ATTACKS[king_sq[opp_idx] as usize]) as i32;
        if pawn_ring_hits > 0 {
            king_attack_units[c_idx] += pawn_ring_hits * 55;
        }
    }

    for c_idx in 0..2 {
        let sign = if c_idx == 0 { 1.0f32 } else { -1.0f32 };
        let color = if c_idx == 0 {
            Color::White
        } else {
            Color::Black
        };
        let opp_idx = c_idx ^ 1;
        let own_occ = board.occupied[c_idx];
        let opp_occ = board.occupied[opp_idx];
        let own_pawns = pawns_bb[c_idx];
        let opp_pawns = pawns_bb[opp_idx];
        let opp_pawn_att = pawn_att[opp_idx];
        let own_pawn_att = pawn_att[c_idx];
        let opp_king_zone = king_zone[opp_idx];

        // 1. Material + PSQTs + game phase are initialized via `sink.init_material_psqt`.
        let n_count = count_bits(board.pieces[c_idx][Piece::Knight.index()]) as i32;
        let b_bb = board.pieces[c_idx][Piece::Bishop.index()];
        let b_count = count_bits(b_bb) as i32;
        let r_bb = board.pieces[c_idx][Piece::Rook.index()];
        let r_count = count_bits(r_bb) as i32;
        let nr_mg = n_count * knight_pawn_adj + r_count * rook_pawn_adj;
        let nr_eg = n_count * (knight_pawn_adj / 2) + r_count * rook_pawn_adj;
        let opp_minor_count = (count_bits(board.pieces[opp_idx][Piece::Knight.index()])
            + count_bits(board.pieces[opp_idx][Piece::Bishop.index()]))
            as i32;
        let opp_r_count = count_bits(board.pieces[opp_idx][Piece::Rook.index()]) as i32;
        let own_minor_count = n_count + b_count;
        let exchanges = (r_count - opp_r_count)
            .max(0)
            .min((opp_minor_count - own_minor_count).max(0));
        let exch_mg = exchanges * 28;
        let exch_eg = exchanges * 38;
        mg[c_idx] += nr_mg + exch_mg;
        eg[c_idx] += nr_eg + exch_eg;
        if S::IS_TRACE {
            sink.trace_fixed_mg(sign * ((nr_mg + exch_mg) as f32));
            sink.trace_fixed_eg(sign * ((nr_eg + exch_eg) as f32));
        }

        // 2. Bishop vs Knight imbalance (open two-flank vs locked center) & Bad Bishop
        if two_flank_pawns {
            mg[c_idx] += b_count * 6;
            eg[c_idx] += b_count * W::BISHOP_TWO_FLANK_EG - n_count * (W::BISHOP_TWO_FLANK_EG / 3);
            if S::IS_TRACE {
                sink.trace_fixed_mg(sign * ((b_count * 6) as f32));
                sink.trace_eg(
                    IDX_SCALAR + 43,
                    sign * ((b_count as f32) - (n_count as f32) / 3.0),
                );
            }
        }
        if locked_center_pairs > 0 {
            let kn_m = W::KNIGHT_LOCKED_CENTER_MG;
            let kn_e = W::KNIGHT_LOCKED_CENTER_EG;
            mg[c_idx] += n_count * locked_center_pairs * kn_m
                - b_count * locked_center_pairs * ((kn_m * 3) / 4);
            eg[c_idx] += n_count * locked_center_pairs * kn_e
                - b_count * locked_center_pairs * ((kn_e * 3) / 4);
            if S::IS_TRACE {
                let coeff = sign
                    * (locked_center_pairs as f32)
                    * ((n_count as f32) - 0.75 * (b_count as f32));
                sink.trace_mg(IDX_SCALAR + 44, coeff);
                sink.trace_eg(IDX_SCALAR + 45, coeff);
            }
        }
        if b_count >= 2 {
            mg[c_idx] += sink.bishop_pair_mg();
            eg[c_idx] += sink.bishop_pair_eg();
            if S::IS_TRACE {
                sink.trace_mg(IDX_SCALAR, sign);
                sink.trace_eg(IDX_SCALAR + 1, sign);
            }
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
            if S::IS_TRACE {
                sink.trace_fixed_mg(sign * ((-same_pawns * 2) as f32));
                sink.trace_fixed_eg(sign * ((-same_pawns * 4) as f32));
                sink.trace_mg(IDX_SCALAR + 41, sign * (blocked_same as f32));
                sink.trace_eg(IDX_SCALAR + 42, sign * (blocked_same as f32));
            }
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
            if S::IS_TRACE {
                sink.trace_mg(IDX_SCALAR + 49, sign);
                sink.trace_eg(IDX_SCALAR + 50, sign);
                sink.trace_mg(IDX_SCALAR + 51, sign * 0.5 * (adv_q as f32));
                sink.trace_eg(IDX_SCALAR + 51, sign * (adv_q as f32));
            }
        }
        let own_k_pawns = own_pawns & KINGSIDE_FILES;
        let opp_k_pawns = opp_pawns & KINGSIDE_FILES;
        if count_bits(own_k_pawns) > count_bits(opp_k_pawns) {
            eg[c_idx] += W::QUEENSIDE_MAJ_EG / 2;
            if S::IS_TRACE {
                sink.trace_eg(IDX_SCALAR + 50, sign * 0.5);
            }
        }
        // Center pawn control & connected central pawn duo (d4+e4 / c4+d4 / d5+e5 / c5+d5)
        let center_ctrl = count_bits(own_pawn_att & CENTRAL_4) as i32;
        mg[c_idx] += center_ctrl * W::CENTER_CTRL_MG;
        eg[c_idx] += center_ctrl * (W::CENTER_CTRL_MG / 2);
        if S::IS_TRACE {
            sink.trace_mg(IDX_SCALAR + 52, sign * (center_ctrl as f32));
            sink.trace_eg(IDX_SCALAR + 52, sign * 0.5 * (center_ctrl as f32));
        }
        let ext_center = if c_idx == 0 {
            0x0000_0018_3C00_0000u64 // c4-f4 & d5-e5
        } else {
            0x0000_003C_1800_0000u64 // c5-f5 & d4-e4
        };
        let cp = own_pawns & ext_center;
        if (cp & ((cp & NOT_FILE_H) << 1)) != 0 {
            mg[c_idx] += W::CENTER_DUO_MG;
            eg[c_idx] += W::CENTER_DUO_MG / 2;
            if S::IS_TRACE {
                sink.trace_mg(IDX_SCALAR + 53, sign);
                sink.trace_eg(IDX_SCALAR + 53, sign * 0.5);
            }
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
        if S::IS_TRACE {
            sink.trace_mg(IDX_SCALAR + 23, sign * (minor_threats as f32));
            sink.trace_eg(IDX_SCALAR + 24, sign * (minor_threats as f32));
            sink.trace_mg(IDX_SCALAR + 25, sign * (rook_threats as f32));
            sink.trace_eg(IDX_SCALAR + 26, sign * (rook_threats as f32));
            sink.trace_mg(IDX_SCALAR + 27, sign * (queen_threats as f32));
            sink.trace_eg(IDX_SCALAR + 28, sign * (queen_threats as f32));
        }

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
            let mut tr_fixed_pm = 0.0f32;
            let mut tr_fixed_pe = 0.0f32;
            let mut tr_rook_behind = 0.0f32;

            if (own_pawn_att & bit(sq)) != 0 {
                pm += 12;
                pe += 18;
                tr_fixed_pm += 12.0;
                tr_fixed_pe += 18.0;
            }
            // Connected passed pawns (adjacent file, same or neighboring rank)
            if rel_rank >= 2 {
                let f = file_of(sq) as usize;
                let rank_band = RANK_MASKS[r]
                    | if r > 0 { RANK_MASKS[r - 1] } else { 0 }
                    | if r < 7 { RANK_MASKS[r + 1] } else { 0 };
                if (passed_bb[c_idx] & ADJACENT_FILES[f] & rank_band) != 0 {
                    let cm = (rel_rank as i32) * 4;
                    let ce = (rel_rank as i32) * (rel_rank as i32) * 2;
                    pm += cm;
                    pe += ce;
                    tr_fixed_pm += cm as f32;
                    tr_fixed_pe += ce as f32;
                }
            }
            let mut is_blockaded = false;
            let mut tr_unblockaded_pe = 0.0f32;
            if rel_rank >= 3 {
                let f = file_of(sq) as usize;
                let push_sq = if c_idx == 0 { sq + 8 } else { sq - 8 };
                let own_d = chebyshev_dist(king_sq[c_idx], push_sq);
                let opp_d = chebyshev_dist(king_sq[opp_idx], push_sq);
                let k_bonus = (opp_d * 5 - own_d * 2) * (rel_rank as i32 - 2);
                pe += k_bonus;
                tr_fixed_pe += k_bonus as f32;

                // Tarrasch Rule: Rook behind own passed pawn vs enemy rook behind passer
                let behind_file = FILE_MASKS[f] & behind_or_same_mask(color, r as u8) & !bit(sq);
                if (r_bb & behind_file) != 0 {
                    pm += W::ROOK_BEHIND_PASSER_MG;
                    pe += W::ROOK_BEHIND_PASSER_EG;
                    tr_rook_behind += 1.0;
                }
                if (opp_rooks & behind_file) != 0 {
                    pm -= W::ROOK_BEHIND_PASSER_MG;
                    pe -= W::ROOK_BEHIND_PASSER_EG;
                    tr_rook_behind -= 1.0;
                }

                if (opp_occ & bit(push_sq)) != 0 {
                    // Blockaded passed pawn is far less dangerous
                    is_blockaded = true;
                    pm = (pm * 7) / 10;
                    pe = (pe * 7) / 10;
                } else if (all_occ & bit(push_sq)) == 0 {
                    let mut free_pe = (rel_rank as i32) * 5;
                    // Unobstructed highway to promotion on 5th-7th rank
                    if rel_rank >= 4 {
                        let front_file = FILE_MASKS[f] & forward_mask(color, r as u8);
                        if (all_occ & front_file) == 0 {
                            free_pe += (rel_rank as i32 - 3) * 12;
                            if (opp_pawn_att & bit(push_sq)) == 0 {
                                free_pe += (rel_rank as i32 - 3) * 8;
                            }
                        }
                    }
                    pe += free_pe;
                    tr_unblockaded_pe += free_pe as f32;
                }
                // Rule of the Square: unstoppable passer when opponent has no pieces left!
                if opp_no_pieces {
                    let promo_sq = if c_idx == 0 {
                        56 + file_of(sq)
                    } else {
                        file_of(sq)
                    };
                    let dist_to_promo =
                        (7 - rel_rank as i32) - if board.side == color { 0 } else { 1 };
                    if chebyshev_dist(king_sq[opp_idx], promo_sq) > dist_to_promo {
                        pe += 340;
                        tr_unblockaded_pe += 340.0;
                    }
                }
            }
            passed_mg += pm;
            passed_eg += pe;

            if S::IS_TRACE && (1..=6).contains(&rel_rank) {
                let p_scale = if is_blockaded { 0.7f32 } else { 1.0f32 };
                sink.trace_mg(IDX_PASS_MG + rel_rank - 1, sign * p_scale);
                sink.trace_eg(IDX_PASS_EG + rel_rank - 1, sign * p_scale);
                if tr_rook_behind != 0.0 {
                    sink.trace_mg(IDX_SCALAR + 39, sign * tr_rook_behind * p_scale);
                    sink.trace_eg(IDX_SCALAR + 40, sign * tr_rook_behind * p_scale);
                }
                sink.trace_fixed_mg(sign * tr_fixed_pm * p_scale);
                sink.trace_fixed_eg(sign * (tr_fixed_pe * p_scale + tr_unblockaded_pe));
            }
        }
        if neutral {
            mg[c_idx] += passed_mg;
            eg[c_idx] += passed_eg;
        } else {
            mg[c_idx] += (passed_mg * weights.passed_pawns) / 100;
            eg[c_idx] += (passed_eg * weights.passed_pawns) / 100;
        }

        // 5. Safe Mobility, Outposts, Connected Rooks, and Attack Bitboards
        let safe_squares = !own_occ & !opp_pawn_att;
        let own_queens = board.pieces[c_idx][Piece::Queen.index()];
        let mut mob_mg = 0i32;
        let mut mob_eg = 0i32;

        let mut knights = board.pieces[c_idx][Piece::Knight.index()];
        while knights != 0 {
            let sq = pop_lsb(&mut knights);
            let att = KNIGHT_ATTACKS[sq as usize];
            attacked_by2[c_idx] |= attacked_by_all[c_idx] & att;
            attacked_by_all[c_idx] |= att;
            attacked_by[c_idx][Piece::Knight.index()] |= att;

            let mob = (count_bits(att & safe_squares) as usize).min(8);
            mob_mg += KNIGHT_MOB_MG[mob];
            mob_eg += KNIGHT_MOB_EG[mob];
            if S::IS_TRACE {
                sink.trace_fixed_mg(sign * (KNIGHT_MOB_MG[mob] as f32));
                sink.trace_fixed_eg(sign * (KNIGHT_MOB_EG[mob] as f32));
            }

            let rel_rank = if c_idx == 0 {
                rank_of(sq)
            } else {
                7 - rank_of(sq)
            };
            if (3..=5).contains(&rel_rank)
                && (own_pawn_att & bit(sq)) != 0
                && (outpost_enemy_mask(color, sq) & opp_pawns) == 0
            {
                mob_mg += sink.outpost_mg();
                mob_eg += sink.outpost_eg();
                if S::IS_TRACE {
                    sink.trace_mg(IDX_SCALAR + 18, sign);
                    sink.trace_eg(IDX_SCALAR + 19, sign);
                }
            }
            let kz = att & opp_king_zone;
            if kz != 0 {
                king_attackers[c_idx] += 1;
                let undef = count_bits(kz & !opp_pawn_att) as i32;
                let pdef = count_bits(kz & opp_pawn_att) as i32;
                king_attack_units[c_idx] += 55 + 18 * undef + 8 * pdef;
            }
        }

        let mut bishops = b_bb;
        while bishops != 0 {
            let sq = pop_lsb(&mut bishops);
            let att = bishop_attacks(sq, all_occ);
            let diag_batt = own_queens | (b_bb ^ bit(sq));
            let att_full = if (att & diag_batt) != 0 {
                bishop_attacks(sq, all_occ ^ diag_batt)
            } else {
                att
            };
            attacked_by2[c_idx] |= attacked_by_all[c_idx] & att_full;
            attacked_by_all[c_idx] |= att_full;
            attacked_by[c_idx][Piece::Bishop.index()] |= att_full;

            let mob = (count_bits(att & safe_squares) as usize).min(13);
            mob_mg += BISHOP_MOB_MG[mob];
            mob_eg += BISHOP_MOB_EG[mob];
            if S::IS_TRACE {
                sink.trace_fixed_mg(sign * (BISHOP_MOB_MG[mob] as f32));
                sink.trace_fixed_eg(sign * (BISHOP_MOB_EG[mob] as f32));
            }
            // Bishop outpost & long-diagonal central dominance
            let rel_rank = if c_idx == 0 {
                rank_of(sq)
            } else {
                7 - rank_of(sq)
            };
            if (3..=5).contains(&rel_rank)
                && (own_pawn_att & bit(sq)) != 0
                && (outpost_enemy_mask(color, sq) & opp_pawns) == 0
            {
                mob_mg += W::BISHOP_OUTPOST_MG;
                mob_eg += W::BISHOP_OUTPOST_EG;
                if S::IS_TRACE {
                    sink.trace_mg(IDX_SCALAR + 46, sign);
                    sink.trace_eg(IDX_SCALAR + 47, sign);
                }
            }
            if (att & LONG_DIAG_MAIN) == LONG_DIAG_MAIN || (att & LONG_DIAG_ANTI) == LONG_DIAG_ANTI
            {
                mob_mg += W::BISHOP_LONG_DIAG_MG;
                mob_eg += W::BISHOP_LONG_DIAG_MG / 2;
                if S::IS_TRACE {
                    sink.trace_mg(IDX_SCALAR + 48, sign);
                    sink.trace_eg(IDX_SCALAR + 48, sign * 0.5);
                }
            }

            let kz = att_full & opp_king_zone;
            if kz != 0 {
                king_attackers[c_idx] += 1;
                let undef = count_bits(kz & !opp_pawn_att) as i32;
                let pdef = count_bits(kz & opp_pawn_att) as i32;
                king_attack_units[c_idx] += 50 + 16 * undef + 7 * pdef;
            }
        }

        let mut rooks = r_bb;
        while rooks != 0 {
            let sq = pop_lsb(&mut rooks);
            let f = file_of(sq) as usize;
            let r = rank_of(sq);
            let att = rook_attacks(sq, all_occ);
            let orth_batt = own_queens | (r_bb ^ bit(sq));
            let att_full = if (att & orth_batt) != 0 {
                rook_attacks(sq, all_occ ^ orth_batt)
            } else {
                att
            };
            attacked_by2[c_idx] |= attacked_by_all[c_idx] & att_full;
            attacked_by_all[c_idx] |= att_full;
            attacked_by[c_idx][Piece::Rook.index()] |= att_full;

            let mob = (count_bits(att & safe_squares) as usize).min(14);
            mob_mg += ROOK_MOB_MG[mob];
            mob_eg += ROOK_MOB_EG[mob];
            if S::IS_TRACE {
                sink.trace_fixed_mg(sign * (ROOK_MOB_MG[mob] as f32));
                sink.trace_fixed_eg(sign * (ROOK_MOB_EG[mob] as f32));
            }

            // Connected rooks bonus
            if (att & r_bb) != 0 {
                mob_mg += W::ROOK_CONNECTED_MG;
                mob_eg += W::ROOK_CONNECTED_EG;
                if S::IS_TRACE {
                    sink.trace_mg(IDX_SCALAR + 37, sign);
                    sink.trace_eg(IDX_SCALAR + 38, sign);
                }
            }

            let file_mask = FILE_MASKS[f];
            if (own_pawns & file_mask) == 0 {
                if (opp_pawns & file_mask) == 0 {
                    mob_mg += sink.rook_open_mg();
                    mob_eg += sink.rook_open_eg();
                    if S::IS_TRACE {
                        sink.trace_mg(IDX_SCALAR + 12, sign);
                        sink.trace_eg(IDX_SCALAR + 13, sign);
                    }
                } else {
                    mob_mg += sink.rook_semi_mg();
                    mob_eg += sink.rook_semi_eg();
                    if S::IS_TRACE {
                        sink.trace_mg(IDX_SCALAR + 14, sign);
                        sink.trace_eg(IDX_SCALAR + 15, sign);
                    }
                }
            }
            if (c_idx == 0 && r == 6) || (c_idx == 1 && r == 1) {
                mob_mg += sink.rook_7th_mg();
                mob_eg += sink.rook_7th_eg();
                if S::IS_TRACE {
                    sink.trace_mg(IDX_SCALAR + 16, sign);
                    sink.trace_eg(IDX_SCALAR + 17, sign);
                }
            }

            let kz = att_full & opp_king_zone;
            if kz != 0 {
                king_attackers[c_idx] += 1;
                let undef = count_bits(kz & !opp_pawn_att) as i32;
                let pdef = count_bits(kz & opp_pawn_att) as i32;
                king_attack_units[c_idx] += 75 + 22 * undef + 10 * pdef;
            }
        }

        let mut queens = own_queens;
        while queens != 0 {
            let sq = pop_lsb(&mut queens);
            let att = queen_attacks(sq, all_occ);
            let att_full = if (att & (b_bb | r_bb)) != 0 {
                bishop_attacks(sq, all_occ ^ b_bb) | rook_attacks(sq, all_occ ^ r_bb)
            } else {
                att
            };
            attacked_by2[c_idx] |= attacked_by_all[c_idx] & att_full;
            attacked_by_all[c_idx] |= att_full;
            attacked_by[c_idx][Piece::Queen.index()] |= att_full;

            let mob = (count_bits(att & safe_squares) as usize).min(27);
            mob_mg += QUEEN_MOB_MG[mob];
            mob_eg += QUEEN_MOB_EG[mob];
            if S::IS_TRACE {
                sink.trace_fixed_mg(sign * (QUEEN_MOB_MG[mob] as f32));
                sink.trace_fixed_eg(sign * (QUEEN_MOB_EG[mob] as f32));
            }

            let kz = att_full & opp_king_zone;
            if kz != 0 {
                king_attackers[c_idx] += 1;
                let undef = count_bits(kz & !opp_pawn_att) as i32;
                let pdef = count_bits(kz & opp_pawn_att) as i32;
                king_attack_units[c_idx] += 115 + 28 * undef + 12 * pdef;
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
        if S::IS_TRACE {
            sink.trace_mg(
                IDX_SCALAR + 54,
                sign * 0.5 * ((safe_space + sheltered_space * 2) as f32),
            );
        }

        if neutral {
            mg[c_idx] += mob_mg;
            eg[c_idx] += mob_eg;
        } else {
            mg[c_idx] += (mob_mg * weights.mobility) / 100;
            eg[c_idx] += (mob_eg * weights.mobility) / 100;
        }
    }

    // Pass 2: Smooth S-Curve King Safety + LPDO Piece Threats & Hanging Pieces
    let mut ks_attack_cp = [0i32; 2];
    for c_idx in 0..2 {
        let sign = if c_idx == 0 { 1.0f32 } else { -1.0f32 };
        let opp_idx = c_idx ^ 1;
        let own_pawns = pawns_bb[c_idx];
        let opp_pawns = pawns_bb[opp_idx];
        let own_queens = board.pieces[c_idx][Piece::Queen.index()];
        let opp_queens = board.pieces[opp_idx][Piece::Queen.index()];
        let own_rooks = board.pieces[c_idx][Piece::Rook.index()];
        let opp_rooks = board.pieces[opp_idx][Piece::Rook.index()];
        let opp_minors = board.pieces[opp_idx][Piece::Knight.index()]
            | board.pieces[opp_idx][Piece::Bishop.index()];

        let mut ks_mg = 0i32;
        let mut ks_eg = 0i32;

        // 6a. Dynamic King Attack S-curve against opponent's king (`opp_ksq`)
        // Skip expensive king-ray & safe-check bitboards when zero units touch `opp_king_zone`.
        if king_attack_units[c_idx] > 0
            && (own_queens != 0 || own_rooks != 0 || king_attackers[c_idx] >= 2)
        {
            let opp_ksq = king_sq[opp_idx];
            let opp_kring = KING_ATTACKS[opp_ksq as usize];
            let mut danger = king_attack_units[c_idx];

            if king_attackers[c_idx] >= 2 {
                danger += (king_attackers[c_idx] - 1) * 45;
            }

            // Weak king-zone squares: attacked by us, not defended by enemy pawn/minor, and not double-defended unless we double-attack
            let opp_minor_def = attacked_by[opp_idx][Piece::Knight.index()]
                | attacked_by[opp_idx][Piece::Bishop.index()];
            let opp_strong_def = attacked_by[opp_idx][Piece::Pawn.index()] | opp_minor_def;
            let weak_kz = king_zone[opp_idx]
                & attacked_by_all[c_idx]
                & !opp_strong_def
                & (!attacked_by2[opp_idx] | attacked_by2[c_idx]);
            if weak_kz != 0 {
                let weak_cnt = count_bits(weak_kz) as i32;
                let weak_ring_dbl = count_bits(weak_kz & opp_kring & attacked_by2[c_idx]) as i32;
                danger += weak_cnt * 65 + weak_ring_dbl * 55;
            }

            // Safe checks (damped when <= 1 piece attacks the king zone so lone development checks don't spike)
            let chk_div = if king_attackers[c_idx] >= 2 { 1 } else { 2 };
            let opp_non_king_def = opp_strong_def
                | attacked_by[opp_idx][Piece::Rook.index()]
                | attacked_by[opp_idx][Piece::Queen.index()];
            let safe_chk_dest = !board.occupied[c_idx]
                & (!attacked_by_all[opp_idx] | (!opp_non_king_def & attacked_by2[c_idx]));

            let rook_chk_rays = rook_attacks(opp_ksq, all_occ);
            let bishop_chk_rays = bishop_attacks(opp_ksq, all_occ);

            let q_chk = (rook_chk_rays | bishop_chk_rays)
                & attacked_by[c_idx][Piece::Queen.index()]
                & safe_chk_dest;
            if q_chk != 0 {
                danger += (210 + 45 * ((count_bits(q_chk) as i32 - 1).min(2))) / chk_div;
            }
            let r_chk =
                rook_chk_rays & attacked_by[c_idx][Piece::Rook.index()] & safe_chk_dest & !q_chk;
            if r_chk != 0 {
                danger += (165 + 35 * ((count_bits(r_chk) as i32 - 1).min(2))) / chk_div;
            }
            let b_chk = bishop_chk_rays
                & attacked_by[c_idx][Piece::Bishop.index()]
                & safe_chk_dest
                & !q_chk;
            if b_chk != 0 {
                danger += (115 + 25 * ((count_bits(b_chk) as i32 - 1).min(2))) / chk_div;
            }
            let n_chk = opp_kring & attacked_by[c_idx][Piece::Knight.index()] & safe_chk_dest;
            if n_chk != 0 {
                danger += (135 + 30 * ((count_bits(n_chk) as i32 - 1).min(2))) / chk_div;
            }

            // Defender pawn shelter & minor-piece king-ring defender deduction
            let opp_kf = file_of(opp_ksq) as usize;
            let opp_kr = rank_of(opp_ksq);
            let opp_shield_ranks = if opp_idx == 0 {
                if opp_kr <= 1 {
                    (0xFFu64 << 8) | (0xFFu64 << 16)
                } else {
                    0
                }
            } else if opp_kr >= 6 {
                (0xFFu64 << 48) | (0xFFu64 << 40)
            } else {
                0
            };
            if opp_shield_ranks != 0 {
                let opp_shield_files = FILE_MASKS[opp_kf] | ADJACENT_FILES[opp_kf];
                let opp_shield_cnt =
                    count_bits(opp_pawns & opp_shield_files & opp_shield_ranks) as i32;
                danger -= opp_shield_cnt.min(3) * 45;
            }
            if (opp_minor_def & opp_kring) != 0 {
                danger -= 35;
            }

            // Damped attack when attacking without a Queen (absence of Q already omits Q units & Q safe checks)
            if own_queens == 0 {
                danger = (danger * 85) / 100 - 20;
            }

            if danger > 0 {
                let s_curve = (danger * danger) / (4096 + danger);
                let attack_cp = if sink.king_attack_scale() == 100 {
                    s_curve
                } else {
                    (s_curve * sink.king_attack_scale()) / 100
                }
                .min(480);
                let attack_eg = if own_queens == 0 {
                    attack_cp / 2
                } else {
                    attack_cp / 4
                };
                ks_attack_cp[c_idx] = attack_cp;
                ks_mg += attack_cp;
                ks_eg += attack_eg;
                if S::IS_TRACE {
                    sink.trace_fixed_mg(sign * (attack_cp as f32));
                    sink.trace_fixed_eg(sign * (attack_eg as f32));
                }
            }
        }

        // 6b. Static King Shelter, Enemy Pawn Storm & Open-Line Exposure (full with enemy Queen, half in heavy queenless middlegames)
        let shelter_div = if opp_queens != 0 {
            1
        } else if opp_rooks != 0 && ((opp_rooks & (opp_rooks - 1)) != 0 || opp_minors != 0) {
            2
        } else {
            0
        };

        if shelter_div != 0 {
            let sh_tr = sign / (shelter_div as f32);
            let mut shelter_mg = 0i32;
            let ksq = king_sq[c_idx];
            let kf = file_of(ksq) as usize;
            let kr = rank_of(ksq);

            let shield_files = FILE_MASKS[kf] | ADJACENT_FILES[kf];
            let (shield_ranks, storm_ranks) = if c_idx == 0 {
                if kr <= 1 {
                    (
                        (0xFFu64 << 8) | (0xFFu64 << 16),
                        (0xFFu64 << 24) | (0xFFu64 << 32),
                    )
                } else {
                    (0, 0)
                }
            } else if kr >= 6 {
                (
                    (0xFFu64 << 48) | (0xFFu64 << 40),
                    (0xFFu64 << 32) | (0xFFu64 << 24),
                )
            } else {
                (0, 0)
            };

            if shield_ranks != 0 {
                let shield_pawns = count_bits(own_pawns & shield_files & shield_ranks) as i32;
                shelter_mg += shield_pawns * sink.king_shield_mg();
                // Enemy pawn storm marching toward our castled king
                let storm_pawns = count_bits(opp_pawns & shield_files & storm_ranks) as i32;
                shelter_mg += storm_pawns * W::KING_STORM_MG;
                if S::IS_TRACE {
                    sink.trace_mg(IDX_SCALAR + 20, sh_tr * (shield_pawns as f32));
                    sink.trace_mg(IDX_SCALAR + 55, sh_tr * (storm_pawns as f32));
                }
                // Own reckless flank push weakening castled king shelter
                if shield_pawns <= 1 {
                    let pen = (2 - shield_pawns) * 16;
                    shelter_mg -= pen;
                    if S::IS_TRACE {
                        sink.trace_fixed_mg(-sh_tr * (pen as f32));
                    }
                }
            }

            if (own_pawns & FILE_MASKS[kf]) == 0 {
                shelter_mg += W::KING_OPEN_OWN_MG;
                if S::IS_TRACE {
                    sink.trace_mg(IDX_SCALAR + 21, sh_tr);
                }
                if (both_pawns & FILE_MASKS[kf]) == 0 {
                    shelter_mg += W::KING_OPEN_BOTH_MG;
                    if S::IS_TRACE {
                        sink.trace_mg(IDX_SCALAR + 22, sh_tr);
                    }
                }
            }
            // Adjacent semi-open / open file right next to castled king
            let mut adj_open_units = 0.0f32;
            if kf > 0 && (own_pawns & FILE_MASKS[kf - 1]) == 0 {
                shelter_mg += W::KING_ADJ_OPEN_MG;
                adj_open_units += 1.0;
                if (both_pawns & FILE_MASKS[kf - 1]) == 0 {
                    shelter_mg += W::KING_ADJ_OPEN_MG / 2;
                    adj_open_units += 0.5;
                }
            }
            if kf < 7 && (own_pawns & FILE_MASKS[kf + 1]) == 0 {
                shelter_mg += W::KING_ADJ_OPEN_MG;
                adj_open_units += 1.0;
                if (both_pawns & FILE_MASKS[kf + 1]) == 0 {
                    shelter_mg += W::KING_ADJ_OPEN_MG / 2;
                    adj_open_units += 0.5;
                }
            }
            if S::IS_TRACE && adj_open_units != 0.0 {
                sink.trace_mg(IDX_SCALAR + 56, sh_tr * adj_open_units);
            }

            // Virtual queen exposure: penalize open diagonals/files aiming directly at our king
            let exposed = (count_bits(queen_attacks(ksq, both_pawns)) as i32 - 8).max(0);
            shelter_mg += exposed * W::KING_EXPOSURE_MG;
            if S::IS_TRACE && exposed > 0 {
                sink.trace_mg(IDX_SCALAR + 57, sh_tr * (exposed as f32));
            }

            ks_mg += shelter_mg / shelter_div;
        }

        if neutral {
            mg[c_idx] += ks_mg;
            eg[c_idx] += ks_eg;
        } else {
            mg[c_idx] += (ks_mg * weights.king_safety) / 100;
            eg[c_idx] += (ks_eg * weights.king_safety) / 100;
        }

        // 6c. Piece-on-Piece Threats & Hanging / Loose Pieces ("LPDO")
        let own_minor_att =
            attacked_by[c_idx][Piece::Knight.index()] | attacked_by[c_idx][Piece::Bishop.index()];
        let own_rook_att = attacked_by[c_idx][Piece::Rook.index()];
        let opp_pawn_def = attacked_by[opp_idx][Piece::Pawn.index()];

        let minor_on_rook = count_bits(own_minor_att & opp_rooks) as i32;
        let minor_on_queen = count_bits(own_minor_att & opp_queens) as i32;
        let rook_on_queen = count_bits(own_rook_att & opp_queens) as i32;

        // Truly hanging or overloaded enemy pieces/pawns (no pawn support, and either undefended or attacked >=2 vs <=1 defense)
        let opp_weak_sq = attacked_by_all[c_idx]
            & !opp_pawn_def
            & (!attacked_by_all[opp_idx] | (attacked_by2[c_idx] & !attacked_by2[opp_idx]));
        let opp_non_pawns = opp_minors | opp_rooks | opp_queens;
        let hanging_pieces = count_bits(opp_non_pawns & opp_weak_sq) as i32;
        let hanging_pawns = count_bits(opp_pawns & opp_weak_sq) as i32;

        // Unanchored loose pieces (attacked, no pawn defense, single non-pawn defender)
        let loose_pieces = count_bits(
            opp_non_pawns
                & attacked_by_all[c_idx]
                & !opp_pawn_def
                & !attacked_by2[opp_idx]
                & !opp_weak_sq,
        ) as i32;

        // Turn-aware LPDO scaling: if opponent has the move and only 1 piece is threatened/hanging,
        // they can defend or retreat it (0.5x weight); forks (>=2 hanging) or our turn to capture keep 1.0x!
        let opp_to_move = opp_idx == board.side.index();
        let poke_div = if opp_to_move && hanging_pieces == 0 {
            2
        } else {
            1
        };
        let hang_halves = if opp_to_move && hanging_pieces == 1 {
            1
        } else {
            hanging_pieces * 2
        };

        let mut threat_mg = (minor_on_rook * W::THREAT_MINOR_ON_ROOK_MG
            + minor_on_queen * W::THREAT_MINOR_ON_QUEEN_MG
            + rook_on_queen * W::THREAT_ROOK_ON_QUEEN_MG)
            / poke_div
            + (hang_halves * W::HANGING_PIECE_MG) / 2;
        let mut threat_eg = (minor_on_rook * W::THREAT_MINOR_ON_ROOK_EG
            + minor_on_queen * W::THREAT_MINOR_ON_QUEEN_EG
            + rook_on_queen * W::THREAT_ROOK_ON_QUEEN_EG)
            / poke_div
            + (hang_halves * W::HANGING_PIECE_EG) / 2;

        let mut fixed_th_mg = (hanging_pawns * 10 + loose_pieces * 6) / poke_div;
        let mut fixed_th_eg = (hanging_pawns * 14 + loose_pieces * 5) / poke_div;
        if hanging_pieces >= 2 {
            // Simultaneous double attack / fork on >= 2 hanging enemy pieces
            fixed_th_mg += (hanging_pieces - 1) * 22;
            fixed_th_eg += (hanging_pieces - 1) * 20;
        }
        threat_mg += fixed_th_mg;
        threat_eg += fixed_th_eg;

        mg[c_idx] += threat_mg;
        eg[c_idx] += threat_eg;

        if S::IS_TRACE {
            let p_scale = sign / (poke_div as f32);
            let h_scale = sign * (hang_halves as f32) * 0.5;
            sink.trace_mg(IDX_SCALAR + 60, p_scale * (minor_on_rook as f32));
            sink.trace_eg(IDX_SCALAR + 61, p_scale * (minor_on_rook as f32));
            sink.trace_mg(IDX_SCALAR + 62, p_scale * (minor_on_queen as f32));
            sink.trace_eg(IDX_SCALAR + 63, p_scale * (minor_on_queen as f32));
            sink.trace_mg(IDX_SCALAR + 64, p_scale * (rook_on_queen as f32));
            sink.trace_eg(IDX_SCALAR + 65, p_scale * (rook_on_queen as f32));
            sink.trace_mg(IDX_SCALAR + 66, h_scale);
            sink.trace_eg(IDX_SCALAR + 67, h_scale);
            sink.trace_fixed_mg(sign * (fixed_th_mg as f32));
            sink.trace_fixed_eg(sign * (fixed_th_eg as f32));
        }

        // 6d. Trapped / Boxed-in Heavy Pieces (Queen & advanced Rook true escape-square safety)
        let opp_minor_def = attacked_by[opp_idx][Piece::Knight.index()]
            | attacked_by[opp_idx][Piece::Bishop.index()];
        let opp_rook_def = attacked_by[opp_idx][Piece::Rook.index()];
        let mut trap_mg = 0i32;
        let mut trap_eg = 0i32;
        let mut q_iter = own_queens;
        while q_iter != 0 {
            let q_sq = pop_lsb(&mut q_iter);
            let q_safe = queen_attacks(q_sq, all_occ)
                & !board.occupied[c_idx]
                & !(opp_pawn_def | opp_minor_def | opp_rook_def);
            let q_safe_cnt = count_bits(q_safe);
            if q_safe_cnt <= 2 {
                let q_rel_r = if c_idx == 0 {
                    rank_of(q_sq)
                } else {
                    7 - rank_of(q_sq)
                };
                let (mut pm, mut pe) = match q_safe_cnt {
                    0 => (-76, -58),
                    1 => (-42, -32),
                    _ => (-18, -14),
                };
                if q_safe_cnt == 0 && q_rel_r >= 4 {
                    pm -= 24;
                    pe -= 16;
                }
                trap_mg += pm;
                trap_eg += pe;
            }
        }
        let mut r_iter = own_rooks;
        while r_iter != 0 {
            let r_sq = pop_lsb(&mut r_iter);
            let r_rel_r = if c_idx == 0 {
                rank_of(r_sq)
            } else {
                7 - rank_of(r_sq)
            };
            if r_rel_r >= 2 {
                let r_safe = rook_attacks(r_sq, all_occ)
                    & !board.occupied[c_idx]
                    & !(opp_pawn_def | opp_minor_def);
                match count_bits(r_safe) {
                    0 => {
                        trap_mg -= 30;
                        trap_eg -= 22;
                    }
                    1 => {
                        trap_mg -= 12;
                        trap_eg -= 8;
                    }
                    _ => {}
                }
            }
        }
        if trap_mg != 0 || trap_eg != 0 {
            if neutral {
                mg[c_idx] += trap_mg;
                eg[c_idx] += trap_eg;
            } else {
                mg[c_idx] += (trap_mg * weights.mobility) / 100;
                eg[c_idx] += (trap_eg * weights.mobility) / 100;
            }
            if S::IS_TRACE {
                sink.trace_fixed_mg(sign * (trap_mg as f32));
                sink.trace_fixed_eg(sign * (trap_eg as f32));
            }
        }

        // 6e. Passed Pawn Stop-Square Control & Heavy-Piece Stopper Realism
        let own_minors =
            board.pieces[c_idx][Piece::Knight.index()] | board.pieces[c_idx][Piece::Bishop.index()];
        let no_own_heavy = own_queens == 0 && own_rooks == 0;
        let opp_has_heavy = opp_queens != 0 || opp_rooks != 0;
        let mut pp_adj_mg = 0i32;
        let mut pp_adj_eg = 0i32;
        let mut p_iter = passed_bb[c_idx];
        while p_iter != 0 {
            let sq = pop_lsb(&mut p_iter);
            let r = rank_of(sq) as usize;
            let rel_rank = if c_idx == 0 { r } else { 7 - r };
            if rel_rank >= 3 {
                let push_sq = if c_idx == 0 { sq + 8 } else { sq - 8 };
                if (all_occ & bit(push_sq)) == 0 && (attacked_by_all[opp_idx] & bit(push_sq)) != 0 {
                    let scale = rel_rank as i32 - 2;
                    if (attacked_by_all[c_idx] & bit(push_sq)) == 0 {
                        pp_adj_mg -= scale * 6;
                        pp_adj_eg -= scale * 15;
                    } else {
                        pp_adj_mg -= scale * 2;
                        pp_adj_eg -= scale * 7;
                    }
                }
                if no_own_heavy && opp_has_heavy && rel_rank <= 5 {
                    let promo_sq = if c_idx == 0 {
                        56 + file_of(sq)
                    } else {
                        file_of(sq)
                    };
                    let max_k_dist = if rel_rank == 5 {
                        2
                    } else {
                        (7 - rel_rank as i32) + 1
                    };
                    if chebyshev_dist(king_sq[opp_idx], promo_sq) <= max_k_dist {
                        pp_adj_mg -= 10;
                        pp_adj_eg -= if own_minors == 0 { 52 } else { 26 };
                    }
                }
            }
        }
        if pp_adj_mg != 0 || pp_adj_eg != 0 {
            if neutral {
                mg[c_idx] += pp_adj_mg;
                eg[c_idx] += pp_adj_eg;
            } else {
                mg[c_idx] += (pp_adj_mg * weights.passed_pawns) / 100;
                eg[c_idx] += (pp_adj_eg * weights.passed_pawns) / 100;
            }
            if S::IS_TRACE {
                sink.trace_fixed_mg(sign * (pp_adj_mg as f32));
                sink.trace_fixed_eg(sign * (pp_adj_eg as f32));
            }
        }

        // 7. Endgame King Activity when queens are off the board (STS King Activity fix!)
        if opp_queens == 0 && own_queens == 0 {
            let ksq = king_sq[c_idx];
            let k_rel_rank = if c_idx == 0 {
                rank_of(ksq) as i32
            } else {
                (7 - rank_of(ksq)) as i32
            };
            if k_rel_rank == 0 {
                eg[c_idx] -= W::KING_ACTIVE_EG * 2;
                if S::IS_TRACE {
                    sink.trace_eg(IDX_SCALAR + 58, -sign * 2.0);
                }
            } else if k_rel_rank >= 2 {
                let units = k_rel_rank.min(5) - 1;
                eg[c_idx] += units * W::KING_ACTIVE_EG;
                if S::IS_TRACE {
                    sink.trace_eg(IDX_SCALAR + 58, sign * (units as f32));
                }
            }
            // Active king directly attacking enemy pawns in the endgame
            let attacked_opp_pawns = count_bits(KING_ATTACKS[ksq as usize] & opp_pawns) as i32;
            eg[c_idx] += attacked_opp_pawns * W::KING_PAWN_ATTACK_EG;
            if S::IS_TRACE && attacked_opp_pawns > 0 {
                sink.trace_eg(IDX_SCALAR + 59, sign * (attacked_opp_pawns as f32));
            }
        }
    }

    let mg_phase = phase.min(24);
    let eg_phase = 24 - mg_phase;

    let mut white_mg = mg[0] - mg[1];
    let mut white_eg = eg[0] - eg[1];
    let mut mg_win_scale = 1.0f32;
    let mut eg_draw_scale = 1.0f32;
    let mut post_scale_fixed_eg = 0.0f32;

    if mg_phase == 0 {
        // Pure pawn endgame: king centralization & opposition activity matter hugely (Game 6 fix!)
        let k_act_w = (4 - center_distance(king_sq[0])) * 6;
        let k_act_b = (4 - center_distance(king_sq[1])) * 6;
        let k_diff = k_act_w - k_act_b;
        white_eg += k_diff;
        if S::IS_TRACE {
            sink.trace_fixed_eg(k_diff as f32);
        }
    }

    // 8. Initiative / Winnability Scaling:
    // Dampens sterile symmetrical / 1-wing / locked positions peacefully toward 0.00,
    // while keeping full fighting weight for pawn asymmetry, two-flank play, passed pawns, and king infiltration.
    if total_pawns > 0 {
        let npm_side = |c: usize| -> i32 {
            count_bits(board.pieces[c][Piece::Knight.index()]) as i32 * 320
                + count_bits(board.pieces[c][Piece::Bishop.index()]) as i32 * 330
                + count_bits(board.pieces[c][Piece::Rook.index()]) as i32 * 500
                + count_bits(board.pieces[c][Piece::Queen.index()]) as i32 * 950
        };
        let npm_diff = (npm_side(0) - npm_side(1)).abs();
        let pawn_diff = (count_bits(pawns_bb[0]) as i32 - count_bits(pawns_bb[1]) as i32).abs();
        let asym_files =
            (file_set_mask(pawns_bb[0]) ^ file_set_mask(pawns_bb[1])).count_ones() as i32;
        let total_passers = (count_bits(passed_bb[0]) + count_bits(passed_bb[1])) as i32;
        let rammed_pairs = count_bits(pawns_bb[0] & (pawns_bb[1] >> 8)) as i32;
        let king_infiltrated = rank_of(king_sq[0]) >= 4 || rank_of(king_sq[1]) <= 3;

        if npm_diff <= 20 && pawn_diff == 0 {
            let win_pts = 58
                + if two_flank_pawns { 16 } else { 0 }
                + asym_files * 10
                + total_passers * 18
                + if king_infiltrated { 18 } else { 0 }
                - rammed_pairs * 5;
            let eg_win_pct = win_pts.clamp(45, 108);
            white_eg = (white_eg * eg_win_pct) / 100;
            eg_draw_scale *= (eg_win_pct as f32) / 100.0;

            if asym_files == 0 && total_passers == 0 && ks_attack_cp[0] < 25 && ks_attack_cp[1] < 25
            {
                let mg_win_pct = (86 - rammed_pairs * 4).clamp(70, 88);
                white_mg = (white_mg * mg_win_pct) / 100;
                mg_win_scale *= (mg_win_pct as f32) / 100.0;
            }
        } else if npm_diff <= 20
            && pawn_diff == 1
            && !two_flank_pawns
            && total_passers == 0
            && !king_infiltrated
        {
            let eg_win_pct = (82 - rammed_pairs * 4).clamp(65, 88);
            white_eg = (white_eg * eg_win_pct) / 100;
            eg_draw_scale *= (eg_win_pct as f32) / 100.0;
        }
    }

    let pawn_diff_abs = (count_bits(pawns_bb[0]) as i32 - count_bits(pawns_bb[1]) as i32).abs();
    let total_passers_cnt = (count_bits(passed_bb[0]) + count_bits(passed_bb[1])) as i32;

    if mg_phase == 2 {
        let wb = board.pieces[0][Piece::Bishop.index()];
        let bb = board.pieces[1][Piece::Bishop.index()];
        if count_bits(wb) == 1
            && count_bits(bb) == 1
            && ((wb & DARK_SQUARES) != 0) != ((bb & DARK_SQUARES) != 0)
        {
            let ocb_pct = if pawn_diff_abs <= 1 && total_passers_cnt <= 1 {
                45
            } else {
                55
            };
            white_eg = (white_eg * ocb_pct) / 100;
            eg_draw_scale *= (ocb_pct as f32) / 100.0;
        }
    } else if mg_phase == 4 {
        // Pure Rook endgame with all pawns on a single wing is strongly drawish (especially 3v3 / 4v3 / 3v2)
        let wr = count_bits(board.pieces[0][Piece::Rook.index()]);
        let br = count_bits(board.pieces[1][Piece::Rook.index()]);
        let both_p = pawns_bb[0] | pawns_bb[1];
        if wr == 1
            && br == 1
            && both_p != 0
            && ((both_p & QUEENSIDE_FILES) == 0 || (both_p & KINGSIDE_FILES) == 0)
        {
            let rw_pct = if pawn_diff_abs <= 1 && total_passers_cnt == 0 {
                65
            } else {
                80
            };
            white_eg = (white_eg * rw_pct) / 100;
            eg_draw_scale *= (rw_pct as f32) / 100.0;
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
            let rocb_pct = if pawn_diff_abs <= 1 { 70 } else { 78 };
            white_eg = (white_eg * rocb_pct) / 100;
            eg_draw_scale *= (rocb_pct as f32) / 100.0;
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
                eg_draw_scale *= 0.125;
            } else if npm_s - npm_w <= 360 {
                let zp_pct = if total_pawns == 0 && npm_w >= 450 {
                    15
                } else {
                    25
                };
                white_eg = (white_eg * zp_pct) / 100;
                eg_draw_scale *= (zp_pct as f32) / 100.0;
            }
        }
    }

    if phase <= 6 && white_eg.abs() >= 250 {
        if white_eg > 0 && !board.has_non_pawn_material(Color::Black) {
            let mop = center_distance(king_sq[1]) * 14
                + (14 - manhattan_dist(king_sq[0], king_sq[1])) * 6;
            white_eg += mop;
            post_scale_fixed_eg += mop as f32;
        } else if white_eg < 0 && !board.has_non_pawn_material(Color::White) {
            let mop = center_distance(king_sq[0]) * 14
                + (14 - manhattan_dist(king_sq[0], king_sq[1])) * 6;
            white_eg -= mop;
            post_scale_fixed_eg -= mop as f32;
        }
    }

    let mut score_white = (white_mg * mg_phase + white_eg * eg_phase) / 24;

    // 50-move draw dampening: smoothly scale eval down as halfmove approaches 100
    let hm_scale = if board.halfmove >= 40 {
        let scale = (100 - board.halfmove.min(100) as i32).max(0);
        score_white = (score_white * scale) / 60;
        (scale as f32) / 60.0
    } else {
        1.0
    };

    if S::IS_TRACE {
        sink.trace_finalize(
            mg_phase,
            eg_phase,
            mg_win_scale,
            eg_draw_scale,
            post_scale_fixed_eg,
            hm_scale,
            board.side,
        );
    }

    let tempo = sink.tempo();
    if board.side == Color::White {
        score_white + tempo
    } else {
        -score_white + tempo
    }
}

/// Evaluates the position using default parameters via the unified fast thread-local PawnTable path.
#[inline]
pub fn evaluate(board: &Board, weights: &StyleWeights) -> i32 {
    evaluate_fast(board, weights)
}

/// Full parameterized evaluation (unified with `evaluate_core`; used by `shamata_arena tune` and tests).
pub fn evaluate_with_params(
    board: &Board,
    weights: &StyleWeights,
    params: &EvalParams,
    pawn_tt: Option<&mut PawnTable>,
) -> i32 {
    let mut sink = ParamSink {
        params,
        ptt: pawn_tt,
    };
    run_eval(board, weights, &mut sink)
}

/// Sparse linear trace of a board position (from White's perspective) for Adam Texel Tuning.
/// Parameter layout (total = NUM_TEXEL_PARAMS):
/// - `0..5`: MG_VALUE[0..5]
/// - `5..10`: EG_VALUE[0..5]
/// - `10..394`: MG_PSQT[0..6][0..64]
/// - `394..778`: EG_PSQT[0..6][0..64]
/// - `778..784`: PASSED_PAWN_MG[1..7]
/// - `784..790`: PASSED_PAWN_EG[1..7]
/// - `790..858`: 68 scalar strategic GM weights (see `IDX_SCALAR`)
pub const NUM_TEXEL_PARAMS: usize = 858;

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

/// Extracts exact linear feature coefficients from White's perspective for Texel Gradient Descent,
/// executing the exact same unified `run_eval` path as `evaluate_core`.
pub fn extract_linear_trace(board: &Board) -> LinearTrace {
    let mut sink = TraceSink::new();
    let _ = run_eval(board, &StyleWeights::default(), &mut sink);
    sink.result
        .expect("TraceSink::trace_finalize must populate LinearTrace")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn current_weights_vec() -> [f64; NUM_TEXEL_PARAMS] {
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

    fn eval_linear_trace(trace: &LinearTrace, w: &[f64; NUM_TEXEL_PARAMS]) -> f64 {
        let mut sum = trace.fixed_white_cp as f64;
        for &(idx, coeff) in &trace.features {
            sum += (coeff as f64) * w[idx as usize];
        }
        sum
    }

    #[test]
    fn unified_eval_paths_match_exactly() {
        let fens = [
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "r1bq1rk1/pp2ppbp/2np1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R w KQ - 3 9",
            "r1bq1rk1/ppp1nppp/3p4/3Pp3/2P1P3/2N2N2/PP2BPPP/R1BQ1RK1 b - - 1 8",
            "2rq1rk1/pb1nbppp/1p2pn2/3p4/2PP4/1PN1PN2/PB2BPPP/2RQ1RK1 w - - 4 11",
            "8/5pk1/6p1/3B4/3P3p/4b2P/5PP1/6K1 w - - 0 40",
            "8/5pk1/4r1p1/8/8/4R1P1/5PKP/8 b - - 2 44",
            "8/8/4k3/8/8/3RBK2/4r3/8 w - - 12 60",
            "8/8/3k4/3P4/3K4/8/8/8 w - - 0 55",
            "r2q1rk1/1b2bppp/p1n1pn2/1p6/3P4/2NBPN2/PPQ2PPP/2KR3R w - - 54 18",
            "r4rk1/p1q2ppp/1p2pn2/1b6/3N4/2P1B3/PP2QPPP/R4RK1 w - - 0 14",
            "r4rk1/p1q2ppp/1p2pn2/1b6/3N4/2P1B3/PP2QPPP/R4RK1 b - - 0 14",
            "8/5pk1/6p1/4r2p/4P2P/6P1/5PK1/3R4 w - - 0 44",
        ];
        let styles = ["Neutral", "Attack", "Defense", "Practical"];
        let default_params = EvalParams::default();
        let w_vec = current_weights_vec();

        for fen in fens {
            let board = Board::from_fen(fen).expect(fen);
            for style in styles {
                let sw = StyleWeights::for_style(style);
                let mut ptt = PawnTable::new();
                let core_ev = evaluate_fast_with_table(&board, &sw, &mut ptt);
                let pub_ev = evaluate(&board, &sw);
                let param_ev = evaluate_with_params(&board, &sw, &default_params, None);
                assert_eq!(core_ev, pub_ev, "evaluate mismatch on {fen} ({style})");
                assert_eq!(
                    core_ev, param_ev,
                    "evaluate_with_params mismatch on {fen} ({style})"
                );
            }

            // Verify LinearTrace matches White-perspective evaluate_core within integer-rounding tolerance
            let core_neutral = evaluate_fast(&board, &StyleWeights::default());
            let white_core = if board.side == Color::White {
                core_neutral
            } else {
                -core_neutral
            };
            let trace = extract_linear_trace(&board);
            let trace_cp = eval_linear_trace(&trace, &w_vec);
            let diff = (trace_cp - white_core as f64).abs();
            assert!(
                diff <= 3.5,
                "LinearTrace drift on {fen}: core_white={white_core}, trace={trace_cp:.2} (diff={diff:.2})"
            );
        }
    }

    #[test]
    fn lazy_eval_disabled_in_endgames_zero_pawn_and_advanced_passers() {
        let sw = StyleWeights::default();

        // 1. Pawnless K+R+B vs K+R (phase == 5 <= 8, 0 pawns): must NOT lazy-return unscaled +365cp!
        let krb_kr = Board::from_fen("8/8/4k3/8/8/3RBK2/4r3/8 w - - 0 1").unwrap();
        let (ev, is_lazy) = evaluate_lazy(&krb_kr, -20, 20, &sw, 100, 100);
        assert!(
            !is_lazy,
            "Lazy eval must be disabled for phase <= 8 / 0 pawns"
        );
        assert_eq!(ev, evaluate_fast(&krb_kr, &sw));

        // 2. Zero pawns on one side even with phase > 8 (K+Q+N vs K+R+B+N, phase == 9, White 0 pawns):
        let zero_pawn_hi_phase = Board::from_fen("4k3/5p2/3nrb2/8/8/3QN3/8/4K3 w - - 0 1").unwrap();
        assert!(zero_pawn_hi_phase.phase > 8);
        let (_, is_lazy_zp) = evaluate_lazy(&zero_pawn_hi_phase, -20, 20, &sw, 100, 100);
        assert!(
            !is_lazy_zp,
            "Lazy eval must be disabled when either side has 0 pawns"
        );

        // 3. Middlegame (phase > 8) with a White passed pawn on the 5th rank (d5):
        let adv_passer =
            Board::from_fen("r1bq1rk1/pp3ppp/2n2n2/3P4/8/2N2N2/PP2QPPP/R1B2RK1 w - - 0 12")
                .unwrap();
        assert!(adv_passer.phase > 8);
        let (_, is_lazy_passer) = evaluate_lazy(&adv_passer, -1000, -900, &sw, 50, 50);
        assert!(
            !is_lazy_passer,
            "Lazy eval must be disabled when a 5th-7th rank passed pawn exists"
        );

        // 4. Locked 5th-rank pawn that is NOT a passer (White d5 blocked/opposed by Black c6+e6) + extra Queen:
        let locked_non_passer =
            Board::from_fen("r1b2rk1/pp3ppp/2p1pn2/3P4/8/2N2N2/PP2QPPP/R1BQ1RK1 w - - 0 12")
                .unwrap();
        assert!(locked_non_passer.phase > 8);
        let (_, is_lazy_ok) = evaluate_lazy(&locked_non_passer, -50, 50, &sw, 300, 300);
        assert!(
            is_lazy_ok,
            "Lazy eval should still trigger in safe high-phase middlegames without 5th-7th rank passers"
        );

        // 5. OCB extra-pawn fortress & 1-wing 4v3 Rook endgame must bypass lazy eval and apply drawish scaling:
        let ocb_fortress =
            Board::from_fen("8/5p2/1p3kp1/p2Pb3/P1B5/1P4P1/5PK1/8 w - - 0 42").unwrap();
        let (ev_ocb, is_lazy_ocb) = evaluate_lazy(&ocb_fortress, -20, 20, &sw, 100, 100);
        assert!(!is_lazy_ocb, "OCB endgame must not trigger lazy eval");
        assert_eq!(ev_ocb, evaluate_fast(&ocb_fortress, &sw));
        assert!(
            ev_ocb.abs() <= 110,
            "OCB extra-pawn fortress must be scaled toward drawish range (got {ev_ocb} cp)"
        );

        let rook_1wing_4v3 =
            Board::from_fen("8/5pk1/6p1/4r2p/4P2P/6P1/5PK1/3R4 w - - 0 44").unwrap();
        let (ev_rw, is_lazy_rw) = evaluate_lazy(&rook_1wing_4v3, -20, 20, &sw, 100, 100);
        assert!(
            !is_lazy_rw,
            "1-wing Rook endgame must not trigger lazy eval"
        );
        assert_eq!(ev_rw, evaluate_fast(&rook_1wing_4v3, &sw));
        assert!(
            ev_rw.abs() <= 125,
            "1-wing 4v3 Rook endgame must be scaled drawishly (got {ev_rw} cp)"
        );
    }

    #[test]
    fn king_safety_s_curve_is_smooth_and_rewards_safe_checks_and_queenless_attacks() {
        let sw = StyleWeights::default();

        // 1. Smoothness: routine 2nd-piece development toward an intact castled shelter must NOT cause a >50cp king-safety cliff
        let french_before =
            Board::from_fen("r1bq1rk1/pp2nppp/2n1p3/2ppP3/3P4/2PB1N2/PP3PPP/RNBQ1RK1 w - - 4 8")
                .unwrap();
        let french_after =
            Board::from_fen("r1bq1rk1/pp2nppp/2n1p3/2ppP3/3P4/2PB1N2/PP2QPPP/RNB2RK1 w - - 6 9")
                .unwrap();
        let diff_quiet =
            (evaluate_fast(&french_after, &sw) - evaluate_fast(&french_before, &sw)).abs();
        assert!(
            diff_quiet < 45,
            "1-ply quiet Queen move toward intact shelter jumped by {diff_quiet} cp (expected < 45 cp)"
        );

        // 2. Safe contact check & weak king-zone squares (Qc2+Bd3 battery + Ng5 against stripped shelter vs defended shelter):
        let defended_king =
            Board::from_fen("r1bq1rk1/ppp2ppp/2np1n2/6N1/4P3/3B4/PPP1QPPP/R1B2RK1 w - - 0 10")
                .unwrap();
        let exposed_mating_net =
            Board::from_fen("r1bq1rk1/ppp2p2/2np4/6N1/4P2p/3B4/PPQ2PPP/R1B2RK1 w - - 0 10")
                .unwrap();
        let ev_def = evaluate_fast(&defended_king, &sw);
        let ev_att = evaluate_fast(&exposed_mating_net, &sw);
        assert!(
            ev_att >= ev_def + 80,
            "S-curve + Qc2/Bd3 battery safe contact check must strongly reward real mating net (def={ev_def}, att={ev_att})"
        );

        // 3. Queenless attack (legal equal-material 2R+B+N swarming exposed King with safe checks vs passive placement):
        let ql_passive =
            Board::from_fen("2rr2k1/pp3p2/4p3/8/8/1PB2N2/P4PPP/2RR2K1 w - - 0 22").unwrap();
        let ql_attack =
            Board::from_fen("2rr2k1/pp3p2/4p3/5N2/8/1PB3RR/P4PPP/6K1 w - - 0 22").unwrap();
        let ev_ql_pas = evaluate_fast(&ql_passive, &sw);
        let ev_ql_att = evaluate_fast(&ql_attack, &sw);
        assert!(
            ev_ql_att >= ev_ql_pas + 50,
            "Queenless 2R+B+N mating net must score higher than passive placement (pas={ev_ql_pas}, att={ev_ql_att})"
        );

        // 4. Multi-step attacker progression against intact castled shelter has no >55cp cliff per added attacker:
        let steps = [
            "r1bq1rk1/pp2nppp/2n1p3/2ppP3/3P4/2P2N2/PP2BPPP/RNBQ1RK1 w - - 0 8", // 0 attackers
            "r1bq1rk1/pp2nppp/2n1p3/2ppP3/3P4/2PB1N2/PP3PPP/RNBQ1RK1 w - - 2 8", // 1 attacker (Bd3)
            "r1bq1rk1/pp2nppp/2n1p3/2ppP3/3P4/2PB1N2/PP2QPPP/RNB2RK1 w - - 4 9", // 2 attackers (Bd3+Qe2)
            "r1bq1rk1/pp2nppp/2n1p3/2ppP1N1/3P4/2PB4/PP2QPPP/RNB2RK1 w - - 6 10", // 3 attackers (Bd3+Qe2+Ng5)
        ];
        let mut prev_ev = evaluate_fast(&Board::from_fen(steps[0]).unwrap(), &sw);
        for fen in &steps[1..] {
            let cur_ev = evaluate_fast(&Board::from_fen(fen).unwrap(), &sw);
            let jump = (cur_ev - prev_ev).abs();
            assert!(
                jump <= 55,
                "King-Safety S-curve jumped by {jump} cp (> 55 cp cliff) on {fen}"
            );
            prev_ev = cur_ev;
        }
    }

    #[test]
    fn lpdo_threats_and_winnability_scaling_work_accurately() {
        let sw = StyleWeights::default();

        // 1. Minor-on-Queen & Hanging Piece ("LPDO"):
        // Compare Black Queen on c7 + defended Bb5 (by a6 pawn) vs Black Queen on c6 (hit by White Nd4!) + undefended Bb5 (hit by White Re5/Qd1):
        let solid_black =
            Board::from_fen("r4rk1/1pq2ppp/p3pn2/1b6/3N4/2P1B3/PP2QPPP/R4RK1 w - - 0 14").unwrap();
        let loose_black =
            Board::from_fen("r4rk1/p1q2ppp/1p2pn2/1b6/3N4/2P1B3/PP2QPPP/R4RK1 w - - 0 14").unwrap();
        // In `loose_black` (a7+b6 instead of a6+b7), Bb5 has 0 defenders and is attacked by Nd4 + Qe2!
        let ev_solid = evaluate_fast(&solid_black, &sw);
        let ev_loose = evaluate_fast(&loose_black, &sw);
        assert!(
            ev_loose >= ev_solid + 30,
            "LPDO must penalize undefended hanging Bb5 (solid={ev_solid}, loose={ev_loose})"
        );

        // Minor directly threatening enemy Queen (`Nd4` attacking `Qc6` vs `Qc7`):
        let q_safe =
            Board::from_fen("r4rk1/ppq2ppp/4pn2/8/3N4/2P1B3/PP2QPPP/R4RK1 w - - 0 14").unwrap();
        let q_threatened =
            Board::from_fen("r4rk1/pp3ppp/2q1pn2/8/3N4/2P1B3/PP2QPPP/R4RK1 w - - 0 14").unwrap();
        let ev_q_safe = evaluate_fast(&q_safe, &sw);
        let ev_q_thr = evaluate_fast(&q_threatened, &sw);
        assert!(
            ev_q_thr >= ev_q_safe + 25,
            "Minor-on-Queen threat must boost White's static eval (safe={ev_q_safe}, threatened={ev_q_thr})"
        );

        // 2. Winnability: Sterile 1-wing symmetrical 3v3 Rook endgame vs asymmetric 2-flank 3v3 Rook endgame:
        // White has active Rook on d7 vs passive Black Rook on c8 in both positions:
        let sterile_1wing = Board::from_fen("2r3k1/3R1pp1/7p/8/8/7P/5PP1/6K1 w - - 0 40").unwrap();
        let fighting_2flank =
            Board::from_fen("2r3k1/1p1R1p2/6p1/8/8/P7/5PP1/6K1 w - - 0 40").unwrap();
        let ev_sterile = evaluate_fast(&sterile_1wing, &sw);
        let ev_fighting = evaluate_fast(&fighting_2flank, &sw);
        assert!(
            ev_fighting > ev_sterile + 15,
            "Asymmetric 2-flank endgame must retain higher winnability than sterile 1-wing symmetry (sterile={ev_sterile}, fighting={ev_fighting})"
        );
    }

    #[test]
    fn texel_calibrated_weights_satisfy_100cp_symmetry_and_monotonicity() {
        // 1. MG Pawn anchored around 100 cp
        assert!(
            (95..=105).contains(&W::MG_VALUE[0]),
            "MG_VALUE[Pawn] must be anchored near 100 cp, got {}",
            W::MG_VALUE[0]
        );
        assert!(
            W::MG_VALUE[1] < W::MG_VALUE[3] && W::MG_VALUE[3] < W::MG_VALUE[4],
            "Material hierarchy N < R < Q violated: {:?}",
            W::MG_VALUE
        );

        // 2. Monotonically non-decreasing passed-pawn bonuses
        for r in 1..6 {
            assert!(
                W::PASSED_PAWN_MG[r] >= 0 && W::PASSED_PAWN_MG[r + 1] >= W::PASSED_PAWN_MG[r],
                "PASSED_PAWN_MG not monotonic at rank {r}: {:?}",
                W::PASSED_PAWN_MG
            );
            assert!(
                W::PASSED_PAWN_EG[r] > 0 && W::PASSED_PAWN_EG[r + 1] >= W::PASSED_PAWN_EG[r],
                "PASSED_PAWN_EG not monotonic at rank {r}: {:?}",
                W::PASSED_PAWN_EG
            );
        }

        // 3. Left-right symmetry on all non-King PSQTs (Pawn, Knight, Bishop, Rook, Queen)
        for p in 0..5 {
            for row in 0..8 {
                for col in 0..4 {
                    let l = row * 8 + col;
                    let r = row * 8 + (7 - col);
                    assert!(
                        (W::MG_PSQT[p][l] - W::MG_PSQT[p][r]).abs() <= 4,
                        "MG_PSQT[{p}] L/R asymmetry at row={row}, col={col}: {} vs {}",
                        W::MG_PSQT[p][l],
                        W::MG_PSQT[p][r]
                    );
                    assert!(
                        (W::EG_PSQT[p][l] - W::EG_PSQT[p][r]).abs() <= 2,
                        "EG_PSQT[{p}] L/R asymmetry at row={row}, col={col}: {} vs {}",
                        W::EG_PSQT[p][l],
                        W::EG_PSQT[p][r]
                    );
                }
            }
        }

        // 4. Castled King safety in MG_PSQT[King]: g1 (sq 62) must clearly beat uncastled e1 (sq 60)
        assert!(
            W::MG_PSQT[5][62] >= W::MG_PSQT[5][60] + 20,
            "MG_PSQT[King] must reward castled g1 ({}) over uncastled e1 ({})",
            W::MG_PSQT[5][62],
            W::MG_PSQT[5][60]
        );
    }
}
