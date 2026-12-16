//! Texel-tuned evaluation weights for Shamata (trained on TWIC 2026 GM games).

pub const MG_VALUE: [i32; 6] = [100, 329, 341, 492, 960, 0];
pub const EG_VALUE: [i32; 6] = [102, 328, 336, 539, 966, 0];

pub const BISHOP_PAIR_MG: i32 = 28;
pub const BISHOP_PAIR_EG: i32 = 81;
pub const DOUBLED_MG: i32 = -11;
pub const DOUBLED_EG: i32 = -16;
pub const ISOLATED_MG: i32 = -3;
pub const ISOLATED_EG: i32 = -8;
pub const BACKWARD_MG: i32 = -9;
pub const BACKWARD_EG: i32 = -9;
pub const PHALANX_MG: i32 = 0;
pub const PHALANX_EG: i32 = 0;
pub const PROTECTED_MG: i32 = 4;
pub const PROTECTED_EG: i32 = 2;
pub const ROOK_OPEN_MG: i32 = 15;
pub const ROOK_OPEN_EG: i32 = 15;
pub const ROOK_SEMI_MG: i32 = 20;
pub const ROOK_SEMI_EG: i32 = 31;
pub const ROOK_7TH_MG: i32 = 5;
pub const ROOK_7TH_EG: i32 = 13;
pub const OUTPOST_MG: i32 = 16;
pub const OUTPOST_EG: i32 = 9;
pub const KING_SHIELD_MG: i32 = 8;
pub const KING_OPEN_OWN_MG: i32 = -3;
pub const KING_OPEN_BOTH_MG: i32 = -18;
pub const THREAT_MINOR_MG: i32 = 31;
pub const THREAT_MINOR_EG: i32 = 25;
pub const THREAT_ROOK_MG: i32 = 40;
pub const THREAT_ROOK_EG: i32 = 34;
pub const THREAT_QUEEN_MG: i32 = 51;
pub const THREAT_QUEEN_EG: i32 = 43;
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
pub const ROOK_BEHIND_PASSER_EG: i32 = 17;
pub const BAD_BISHOP_FIXED_MG: i32 = -1;
pub const BAD_BISHOP_FIXED_EG: i32 = -16;
pub const BISHOP_TWO_FLANK_EG: i32 = 18;
pub const KNIGHT_LOCKED_CENTER_MG: i32 = 0;
pub const KNIGHT_LOCKED_CENTER_EG: i32 = 8;
pub const BISHOP_OUTPOST_MG: i32 = 8;
pub const BISHOP_OUTPOST_EG: i32 = 3;
pub const BISHOP_LONG_DIAG_MG: i32 = 13;
pub const QUEENSIDE_MAJ_MG: i32 = 0;
pub const QUEENSIDE_MAJ_EG: i32 = 4;
pub const QUEENSIDE_ADV_EG: i32 = 0;
pub const CENTER_CTRL_MG: i32 = 3;
pub const CENTER_DUO_MG: i32 = 5;
pub const CENTER_SPACE_MG: i32 = 2;
pub const KING_STORM_MG: i32 = -2;
pub const KING_ADJ_OPEN_MG: i32 = -1;
pub const KING_EXPOSURE_MG: i32 = -3;
pub const KING_ACTIVE_EG: i32 = 7;
pub const KING_PAWN_ATTACK_EG: i32 = 26;
pub const THREAT_MINOR_ON_ROOK_MG: i32 = 23;
pub const THREAT_MINOR_ON_ROOK_EG: i32 = 21;
pub const THREAT_MINOR_ON_QUEEN_MG: i32 = 29;
pub const THREAT_MINOR_ON_QUEEN_EG: i32 = 25;
pub const THREAT_ROOK_ON_QUEEN_MG: i32 = 30;
pub const THREAT_ROOK_ON_QUEEN_EG: i32 = 19;
pub const HANGING_PIECE_MG: i32 = 27;
pub const HANGING_PIECE_EG: i32 = 32;
pub const TEMPO: i32 = 12;

pub const PASSED_PAWN_MG: [i32; 8] = [0, 2, 5, 8, 23, 51, 87, 0];
pub const PASSED_PAWN_EG: [i32; 8] = [0, 8, 16, 25, 51, 89, 139, 0];

#[rustfmt::skip]
pub const MG_PSQT: [[i32; 64]; 6] = [
    [
           0,    0,    0,    0,    0,    0,    0,    0,
          35,   43,   51,   59,   59,   51,   43,   35,
          12,   19,   27,   33,   33,   27,   19,   12,
           1,    4,    6,   14,   14,    6,    4,    1,
          -4,   -4,    7,    7,    7,    7,   -4,   -4,
          -7,  -10,    2,    3,    3,    2,  -10,   -7,
          -9,   -3,    0,   -7,   -7,    0,   -3,   -9,
           0,    0,    0,    0,    0,    0,    0,    0,
    ],
    [
         -40,  -24,  -14,  -10,  -10,  -14,  -24,  -40,
         -22,   -6,    5,    9,    9,    5,   -6,  -22,
          -9,    9,   21,   25,   25,   21,    9,   -9,
          -1,   13,   24,   27,   27,   24,   13,   -1,
          -3,   11,   21,   26,   26,   21,   11,   -3,
         -10,    6,   11,   20,   20,   11,    6,  -10,
         -21,   -8,    3,    9,    9,    3,   -8,  -21,
         -34,  -19,  -10,   -8,   -8,  -10,  -19,  -34,
    ],
    [
         -23,  -13,  -11,  -10,  -10,  -11,  -13,  -23,
         -16,   -4,    3,    5,    5,    3,   -4,  -16,
          -9,    4,   11,   12,   12,   11,    4,   -9,
          -5,    9,   12,   16,   16,   12,    9,   -5,
          -2,    6,    9,   16,   16,    9,    6,   -2,
          -7,   11,    6,    8,    8,    6,   11,   -7,
          -8,   14,    5,    6,    6,    5,   14,   -8,
         -18,  -10,   -6,  -10,  -10,   -6,  -10,  -18,
    ],
    [
           8,   10,   14,   18,   18,   14,   10,    8,
          11,   15,   19,   22,   22,   19,   15,   11,
          -7,    2,    4,    6,    6,    4,    2,   -7,
         -15,   -8,   -2,    3,    3,   -2,   -8,  -15,
         -16,   -9,   -4,    0,    0,   -4,   -9,  -16,
         -14,   -8,   -7,   -1,   -1,   -7,   -8,  -14,
         -15,   -8,   -6,   -2,   -2,   -6,   -8,  -15,
         -10,   -5,    2,    2,    2,    2,   -5,  -10,
    ],
    [
         -12,   -8,   -4,    0,    0,   -4,   -8,  -12,
          -9,   -4,    0,    2,    2,    0,   -4,   -9,
          -7,    0,    4,    6,    6,    4,    0,   -7,
          -6,    3,    7,    8,    8,    7,    3,   -6,
          -7,    1,    5,    6,    6,    5,    1,   -7,
          -6,    4,    6,    6,    6,    6,    4,   -6,
          -6,    1,    6,    4,    4,    6,    1,   -6,
          -8,   -4,   -1,    9,    9,   -1,   -4,   -8,
    ],
    [
         -21,  -17,  -21,  -29,  -29,  -21,  -17,  -21,
         -17,  -13,  -17,  -25,  -25,  -17,  -13,  -17,
         -11,   -9,  -15,  -23,  -23,  -15,   -9,  -10,
          -5,   -3,   -9,  -19,  -18,   -9,   -3,   -5,
           1,    4,   -3,  -13,  -13,   -2,    3,    1,
          11,   13,    7,   -4,   -5,    5,   14,   11,
          32,   36,   23,    4,    5,   14,   38,   36,
          42,   51,   47,    9,   17,   13,   52,   47,
    ],
];

#[rustfmt::skip]
pub const EG_PSQT: [[i32; 64]; 6] = [
    [
           0,    0,    0,    0,    0,    0,    0,    0,
          68,   70,   72,   74,   74,   72,   70,   68,
          35,   37,   39,   37,   37,   39,   37,   35,
          15,   13,   11,   12,   12,   11,   13,   15,
           1,    3,    0,    1,    1,    0,    3,    1,
         -13,  -10,   -3,   -2,   -2,   -3,  -10,  -13,
          -9,   -7,   -5,   -6,   -6,   -5,   -7,   -9,
           0,    0,    0,    0,    0,    0,    0,    0,
    ],
    [
         -34,  -22,  -14,  -10,  -10,  -14,  -22,  -34,
         -20,   -8,    4,   10,   10,    4,   -8,  -20,
         -10,    6,   18,   22,   22,   18,    6,  -10,
          -5,   11,   23,   27,   27,   23,   11,   -5,
          -5,   10,   22,   28,   28,   22,   10,   -5,
          -8,    8,   13,   20,   20,   13,    8,   -8,
         -19,   -8,    2,   10,   10,    2,   -8,  -19,
         -32,  -19,  -11,   -7,   -7,  -11,  -19,  -32,
    ],
    [
         -18,  -12,   -8,   -6,   -6,   -8,  -12,  -18,
         -12,   -2,    4,    6,    6,    4,   -2,  -12,
          -8,    4,   11,   14,   14,   11,    4,   -8,
          -5,    5,   14,   17,   17,   14,    5,   -5,
          -6,    5,   13,   16,   16,   13,    5,   -6,
          -7,    2,    7,   14,   14,    7,    2,   -7,
         -12,   -2,    2,    6,    6,    2,   -2,  -12,
         -18,  -12,   -6,   -6,   -6,   -6,  -12,  -18,
    ],
    [
           8,   10,   11,   14,   14,   11,   10,    8,
           9,   10,   12,   14,   14,   12,   10,    9,
           4,    8,    7,   10,   10,    7,    8,    4,
          -1,    1,    3,    5,    5,    3,    1,   -1,
          -4,   -2,    0,    0,    0,    0,   -2,   -4,
          -9,   -8,   -8,   -4,   -4,   -8,   -8,   -9,
         -15,  -13,  -11,  -11,  -11,  -11,  -13,  -15,
         -11,  -10,   -7,  -10,  -10,   -7,  -10,  -11,
    ],
    [
         -23,  -15,   -9,   -5,   -5,   -9,  -15,  -23,
         -15,   -1,    7,   11,   11,    7,   -1,  -15,
          -9,    5,   15,   19,   19,   15,    5,   -9,
          -5,    9,   19,   25,   25,   19,    9,   -5,
          -5,    9,   19,   25,   25,   19,    9,   -5,
         -12,    3,   11,   14,   14,   11,    3,  -12,
         -19,   -8,   -1,    2,    2,   -1,   -8,  -19,
         -27,  -19,  -13,   -8,   -8,  -13,  -19,  -27,
    ],
    [
         -37,  -25,  -17,  -13,  -13,  -17,  -25,  -37,
         -21,   -5,    7,   13,   13,    7,   -5,  -21,
         -13,    7,   20,   27,   27,   21,    7,  -13,
          -9,   13,   27,   34,   35,   27,   13,   -9,
          -9,   14,   26,   34,   35,   28,   11,   -9,
         -13,    6,   22,   25,   24,   20,    7,  -14,
         -24,   -9,    3,   11,   11,    4,   -9,  -21,
         -37,  -28,  -20,  -12,  -10,  -13,  -29,  -38,
    ],
];
