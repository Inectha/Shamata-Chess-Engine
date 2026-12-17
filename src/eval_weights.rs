//! Texel-tuned evaluation weights for Shamata (trained on TWIC 2026 GM games).

pub const MG_VALUE: [i32; 6] = [100, 328, 342, 491, 960, 0];
pub const EG_VALUE: [i32; 6] = [102, 327, 328, 539, 966, 0];

pub const BISHOP_PAIR_MG: i32 = 27;
pub const BISHOP_PAIR_EG: i32 = 81;
pub const DOUBLED_MG: i32 = -15;
pub const DOUBLED_EG: i32 = -13;
pub const ISOLATED_MG: i32 = -4;
pub const ISOLATED_EG: i32 = -9;
pub const BACKWARD_MG: i32 = -10;
pub const BACKWARD_EG: i32 = -7;
pub const PHALANX_MG: i32 = 0;
pub const PHALANX_EG: i32 = 1;
pub const PROTECTED_MG: i32 = 4;
pub const PROTECTED_EG: i32 = 2;
pub const ROOK_OPEN_MG: i32 = 16;
pub const ROOK_OPEN_EG: i32 = 15;
pub const ROOK_SEMI_MG: i32 = 20;
pub const ROOK_SEMI_EG: i32 = 31;
pub const ROOK_7TH_MG: i32 = 5;
pub const ROOK_7TH_EG: i32 = 13;
pub const OUTPOST_MG: i32 = 16;
pub const OUTPOST_EG: i32 = 10;
pub const KING_SHIELD_MG: i32 = 8;
pub const KING_OPEN_OWN_MG: i32 = -2;
pub const KING_OPEN_BOTH_MG: i32 = -16;
pub const THREAT_MINOR_MG: i32 = 30;
pub const THREAT_MINOR_EG: i32 = 23;
pub const THREAT_ROOK_MG: i32 = 39;
pub const THREAT_ROOK_EG: i32 = 33;
pub const THREAT_QUEEN_MG: i32 = 48;
pub const THREAT_QUEEN_EG: i32 = 42;
pub const MOB_KNIGHT_MG: i32 = 4;
pub const MOB_KNIGHT_EG: i32 = 11;
pub const MOB_BISHOP_MG: i32 = 5;
pub const MOB_BISHOP_EG: i32 = 8;
pub const MOB_ROOK_MG: i32 = 2;
pub const MOB_ROOK_EG: i32 = 4;
pub const MOB_QUEEN_MG: i32 = 1;
pub const MOB_QUEEN_EG: i32 = 4;
pub const ROOK_CONNECTED_MG: i32 = 4;
pub const ROOK_CONNECTED_EG: i32 = 0;
pub const ROOK_BEHIND_PASSER_MG: i32 = 3;
pub const ROOK_BEHIND_PASSER_EG: i32 = 18;
pub const BAD_BISHOP_FIXED_MG: i32 = -1;
pub const BAD_BISHOP_FIXED_EG: i32 = -10;
pub const BISHOP_TWO_FLANK_EG: i32 = 16;
pub const KNIGHT_LOCKED_CENTER_MG: i32 = 0;
pub const KNIGHT_LOCKED_CENTER_EG: i32 = 9;
pub const BISHOP_OUTPOST_MG: i32 = 6;
pub const BISHOP_OUTPOST_EG: i32 = 3;
pub const BISHOP_LONG_DIAG_MG: i32 = 15;
pub const QUEENSIDE_MAJ_MG: i32 = 0;
pub const QUEENSIDE_MAJ_EG: i32 = 4;
pub const QUEENSIDE_ADV_EG: i32 = 0;
pub const CENTER_CTRL_MG: i32 = 3;
pub const CENTER_DUO_MG: i32 = 10;
pub const CENTER_SPACE_MG: i32 = 2;
pub const KING_STORM_MG: i32 = -2;
pub const KING_ADJ_OPEN_MG: i32 = -1;
pub const KING_EXPOSURE_MG: i32 = -2;
pub const KING_ACTIVE_EG: i32 = 6;
pub const KING_PAWN_ATTACK_EG: i32 = 27;
pub const THREAT_MINOR_ON_ROOK_MG: i32 = 26;
pub const THREAT_MINOR_ON_ROOK_EG: i32 = 20;
pub const THREAT_MINOR_ON_QUEEN_MG: i32 = 32;
pub const THREAT_MINOR_ON_QUEEN_EG: i32 = 24;
pub const THREAT_ROOK_ON_QUEEN_MG: i32 = 29;
pub const THREAT_ROOK_ON_QUEEN_EG: i32 = 18;
pub const HANGING_PIECE_MG: i32 = 28;
pub const HANGING_PIECE_EG: i32 = 32;
pub const TEMPO: i32 = 12;

pub const PASSED_PAWN_MG: [i32; 8] = [0, 2, 5, 8, 23, 51, 86, 0];
pub const PASSED_PAWN_EG: [i32; 8] = [0, 8, 16, 25, 51, 89, 139, 0];

#[rustfmt::skip]
pub const MG_PSQT: [[i32; 64]; 6] = [
    [
           0,    0,    0,    0,    0,    0,    0,    0,
          36,   43,   52,   60,   60,   52,   43,   36,
          13,   20,   26,   33,   33,   26,   20,   13,
           0,   -1,    6,   13,   13,    6,   -1,    0,
          -5,   -3,    8,    7,    7,    8,   -3,   -5,
          -6,   -9,    1,    4,    4,    1,   -9,   -6,
          -9,   -2,    2,   -7,   -7,    2,   -2,   -9,
           0,    0,    0,    0,    0,    0,    0,    0,
    ],
    [
         -41,  -24,  -15,  -10,  -10,  -15,  -24,  -41,
         -23,   -7,    6,    9,    9,    6,   -7,  -23,
          -9,    9,   21,   25,   25,   21,    9,   -9,
          -1,   13,   24,   28,   28,   24,   13,   -1,
          -3,   11,   21,   27,   27,   21,   11,   -3,
         -11,    5,   12,   20,   20,   12,    5,  -11,
         -20,   -9,    3,   10,   10,    3,   -9,  -20,
         -35,  -19,  -10,   -8,   -8,  -10,  -19,  -35,
    ],
    [
         -23,  -13,  -11,   -9,   -9,  -11,  -13,  -23,
         -16,   -3,    3,    5,    5,    3,   -3,  -16,
         -10,    4,   11,   13,   13,   11,    4,  -10,
          -5,    9,   12,   15,   15,   12,    9,   -5,
          -2,    5,    8,   16,   16,    8,    5,   -2,
          -6,   11,    6,    6,    6,    6,   11,   -6,
          -8,   13,    5,    7,    7,    5,   13,   -8,
         -18,  -10,   -7,  -10,  -10,   -7,  -10,  -18,
    ],
    [
           8,   11,   14,   18,   18,   14,   11,    8,
          11,   15,   19,   22,   22,   19,   15,   11,
          -7,    2,    4,    6,    6,    4,    2,   -7,
         -15,   -9,   -2,    2,    2,   -2,   -9,  -15,
         -16,  -10,   -4,    1,    1,   -4,  -10,  -16,
         -14,   -9,   -7,   -2,   -2,   -7,   -9,  -14,
         -14,   -7,   -5,   -1,   -1,   -5,   -7,  -14,
         -10,   -4,    1,    3,    3,    1,   -4,  -10,
    ],
    [
         -12,   -8,   -3,    0,    0,   -3,   -8,  -12,
          -9,   -4,    0,    2,    2,    0,   -4,   -9,
          -8,    0,    4,    6,    6,    4,    0,   -8,
          -6,    3,    7,    8,    8,    7,    3,   -6,
          -6,    3,    5,    7,    7,    5,    3,   -6,
          -6,    3,    5,    7,    7,    5,    3,   -6,
          -6,    1,    5,    5,    5,    5,    1,   -6,
          -8,   -3,   -2,    9,    9,   -2,   -3,   -8,
    ],
    [
         -21,  -17,  -21,  -29,  -29,  -21,  -17,  -21,
         -17,  -13,  -17,  -25,  -25,  -17,  -13,  -17,
         -11,   -9,  -15,  -23,  -23,  -15,   -9,  -11,
          -5,   -3,   -8,  -19,  -18,   -9,   -3,   -5,
           1,    4,   -2,  -13,  -13,   -2,    3,    1,
          10,   13,    7,   -4,   -5,    6,   13,   11,
          33,   36,   23,    4,    4,   13,   40,   36,
          42,   51,   48,    9,   17,   12,   53,   43,
    ],
];

#[rustfmt::skip]
pub const EG_PSQT: [[i32; 64]; 6] = [
    [
           0,    0,    0,    0,    0,    0,    0,    0,
          68,   70,   72,   74,   74,   72,   70,   68,
          36,   38,   38,   37,   37,   38,   38,   36,
          13,   11,   11,   12,   12,   11,   11,   13,
           0,    2,    0,    1,    1,    0,    2,    0,
         -12,   -9,   -2,   -1,   -1,   -2,   -9,  -12,
          -9,   -6,   -5,   -6,   -6,   -5,   -6,   -9,
           0,    0,    0,    0,    0,    0,    0,    0,
    ],
    [
         -34,  -22,  -14,  -10,  -10,  -14,  -22,  -34,
         -20,   -8,    4,   10,   10,    4,   -8,  -20,
         -10,    6,   18,   21,   21,   18,    6,  -10,
          -5,   11,   23,   27,   27,   23,   11,   -5,
          -5,   10,   22,   28,   28,   22,   10,   -5,
          -9,    7,   13,   20,   20,   13,    7,   -9,
         -19,   -8,    2,   10,   10,    2,   -8,  -19,
         -32,  -19,  -11,   -7,   -7,  -11,  -19,  -32,
    ],
    [
         -18,  -12,   -8,   -6,   -6,   -8,  -12,  -18,
         -12,   -2,    4,    6,    6,    4,   -2,  -12,
          -8,    4,   11,   14,   14,   11,    4,   -8,
          -5,    5,   13,   17,   17,   13,    5,   -5,
          -6,    5,   13,   17,   17,   13,    5,   -6,
          -7,    3,    8,   13,   13,    8,    3,   -7,
         -12,   -3,    1,    6,    6,    1,   -3,  -12,
         -18,  -12,   -6,   -6,   -6,   -6,  -12,  -18,
    ],
    [
           8,   10,   12,   13,   13,   12,   10,    8,
           8,   10,   12,   14,   14,   12,   10,    8,
           4,    7,    7,   10,   10,    7,    7,    4,
          -1,    1,    3,    5,    5,    3,    1,   -1,
          -5,   -2,   -1,    0,    0,   -1,   -2,   -5,
          -9,   -8,   -8,   -4,   -4,   -8,   -8,   -9,
         -15,  -13,  -11,  -10,  -10,  -11,  -13,  -15,
         -10,  -10,   -7,  -10,  -10,   -7,  -10,  -10,
    ],
    [
         -23,  -15,   -9,   -5,   -5,   -9,  -15,  -23,
         -15,   -1,    7,   11,   11,    7,   -1,  -15,
          -9,    5,   15,   19,   19,   15,    5,   -9,
          -5,    9,   19,   25,   25,   19,    9,   -5,
          -5,    9,   19,   25,   25,   19,    9,   -5,
         -12,    3,   11,   14,   14,   11,    3,  -12,
         -19,   -8,   -1,    3,    3,   -1,   -8,  -19,
         -27,  -19,  -13,   -8,   -8,  -13,  -19,  -27,
    ],
    [
         -37,  -25,  -17,  -13,  -13,  -17,  -25,  -37,
         -21,   -5,    7,   13,   13,    7,   -5,  -21,
         -13,    7,   21,   27,   27,   21,    7,  -13,
          -9,   13,   27,   34,   35,   27,   13,   -9,
          -9,   14,   27,   34,   34,   27,   11,   -9,
         -14,    6,   22,   25,   24,   20,    5,  -15,
         -23,   -8,    3,   11,   11,    3,   -8,  -22,
         -37,  -28,  -19,  -12,  -10,  -13,  -29,  -39,
    ],
];
