//! Texel-tuned evaluation weights for Shamata (trained on TWIC 2026 GM games).

pub const MG_VALUE: [i32; 6] = [100, 323, 336, 499, 957, 0];
pub const EG_VALUE: [i32; 6] = [118, 323, 334, 526, 960, 0];

pub const BISHOP_PAIR_MG: i32 = 36;
pub const BISHOP_PAIR_EG: i32 = 88;
pub const DOUBLED_MG: i32 = -4;
pub const DOUBLED_EG: i32 = -5;
pub const ISOLATED_MG: i32 = -15;
pub const ISOLATED_EG: i32 = -19;
pub const BACKWARD_MG: i32 = -21;
pub const BACKWARD_EG: i32 = -10;
pub const PHALANX_MG: i32 = 4;
pub const PHALANX_EG: i32 = 14;
pub const PROTECTED_MG: i32 = 19;
pub const PROTECTED_EG: i32 = 17;
pub const ROOK_OPEN_MG: i32 = 21;
pub const ROOK_OPEN_EG: i32 = 25;
pub const ROOK_SEMI_MG: i32 = 15;
pub const ROOK_SEMI_EG: i32 = 17;
pub const ROOK_7TH_MG: i32 = 11;
pub const ROOK_7TH_EG: i32 = 20;
pub const OUTPOST_MG: i32 = 16;
pub const OUTPOST_EG: i32 = 23;
pub const KING_SHIELD_MG: i32 = 8;
pub const KING_OPEN_OWN_MG: i32 = -8;
pub const KING_OPEN_BOTH_MG: i32 = -18;
pub const THREAT_MINOR_MG: i32 = 26;
pub const THREAT_MINOR_EG: i32 = 28;
pub const THREAT_ROOK_MG: i32 = 40;
pub const THREAT_ROOK_EG: i32 = 33;
pub const THREAT_QUEEN_MG: i32 = 54;
pub const THREAT_QUEEN_EG: i32 = 44;
pub const MOB_KNIGHT_MG: i32 = 4;
pub const MOB_KNIGHT_EG: i32 = 11;
pub const MOB_BISHOP_MG: i32 = 5;
pub const MOB_BISHOP_EG: i32 = 8;
pub const MOB_ROOK_MG: i32 = 2;
pub const MOB_ROOK_EG: i32 = 4;
pub const MOB_QUEEN_MG: i32 = 1;
pub const MOB_QUEEN_EG: i32 = 4;
pub const ROOK_CONNECTED_MG: i32 = 4;
pub const ROOK_CONNECTED_EG: i32 = 2;
pub const ROOK_BEHIND_PASSER_MG: i32 = 18;
pub const ROOK_BEHIND_PASSER_EG: i32 = 28;
pub const BAD_BISHOP_FIXED_MG: i32 = -3;
pub const BAD_BISHOP_FIXED_EG: i32 = -9;
pub const BISHOP_TWO_FLANK_EG: i32 = 26;
pub const KNIGHT_LOCKED_CENTER_MG: i32 = 3;
pub const KNIGHT_LOCKED_CENTER_EG: i32 = 15;
pub const BISHOP_OUTPOST_MG: i32 = 19;
pub const BISHOP_OUTPOST_EG: i32 = 10;
pub const BISHOP_LONG_DIAG_MG: i32 = 17;
pub const QUEENSIDE_MAJ_MG: i32 = 1;
pub const QUEENSIDE_MAJ_EG: i32 = 19;
pub const QUEENSIDE_ADV_EG: i32 = 2;
pub const CENTER_CTRL_MG: i32 = 3;
pub const CENTER_DUO_MG: i32 = 8;
pub const CENTER_SPACE_MG: i32 = 2;
pub const KING_STORM_MG: i32 = -8;
pub const KING_ADJ_OPEN_MG: i32 = -8;
pub const KING_EXPOSURE_MG: i32 = -1;
pub const KING_ACTIVE_EG: i32 = 15;
pub const KING_PAWN_ATTACK_EG: i32 = 20;
pub const THREAT_MINOR_ON_ROOK_MG: i32 = 24;
pub const THREAT_MINOR_ON_ROOK_EG: i32 = 22;
pub const THREAT_MINOR_ON_QUEEN_MG: i32 = 30;
pub const THREAT_MINOR_ON_QUEEN_EG: i32 = 26;
pub const THREAT_ROOK_ON_QUEEN_MG: i32 = 25;
pub const THREAT_ROOK_ON_QUEEN_EG: i32 = 18;
pub const HANGING_PIECE_MG: i32 = 31;
pub const HANGING_PIECE_EG: i32 = 31;
pub const TEMPO: i32 = 12;

pub const PASSED_PAWN_MG: [i32; 8] = [0, 2, 5, 11, 29, 57, 95, 0];
pub const PASSED_PAWN_EG: [i32; 8] = [0, 16, 24, 32, 58, 95, 147, 0];

#[rustfmt::skip]
pub const MG_PSQT: [[i32; 64]; 6] = [
    [
           0,    0,    0,    0,    0,    0,    0,    0,
          33,   41,   50,   58,   58,   50,   41,   33,
          12,   18,   26,   32,   32,   26,   18,   12,
           1,    5,    9,   19,   19,    9,    5,    1,
          -5,   -2,    2,   10,   10,    2,   -2,   -5,
          -8,   -5,   -3,    3,    3,   -3,   -5,   -8,
         -12,   -5,    0,   -7,   -7,    0,   -5,  -12,
           0,    0,    0,    0,    0,    0,    0,    0,
    ],
    [
         -40,  -24,  -14,  -10,  -10,  -14,  -24,  -40,
         -23,   -6,    5,   10,   10,    5,   -6,  -23,
          -8,    9,   22,   25,   25,   22,    9,   -8,
           0,   12,   27,   30,   30,   27,   12,    0,
          -6,   11,   21,   29,   29,   21,   11,   -6,
         -12,    8,   14,   20,   20,   14,    8,  -12,
         -22,   -9,    0,    7,    7,    0,   -9,  -22,
         -34,  -19,  -13,   -9,   -9,  -13,  -19,  -34,
    ],
    [
         -23,  -14,  -12,  -10,  -10,  -12,  -14,  -23,
         -16,   -4,    2,    4,    4,    2,   -4,  -16,
         -10,    5,   12,   13,   13,   12,    5,  -10,
          -5,   10,   13,   17,   17,   13,   10,   -5,
          -3,    6,   11,   18,   18,   11,    6,   -3,
          -6,   13,    7,    9,    9,    7,   13,   -6,
          -7,   12,    5,    3,    3,    5,   12,   -7,
         -20,  -10,   -9,  -11,  -11,   -9,  -10,  -20,
    ],
    [
           9,   11,   13,   19,   19,   13,   11,    9,
          12,   15,   20,   22,   22,   20,   15,   12,
          -7,    1,    4,    6,    6,    4,    1,   -7,
         -14,   -8,   -1,    4,    4,   -1,   -8,  -14,
         -15,  -12,   -4,    2,    2,   -4,  -12,  -15,
         -14,   -8,   -8,   -3,   -3,   -8,   -8,  -14,
         -13,   -8,   -6,   -2,   -2,   -6,   -8,  -13,
         -10,  -10,    1,    5,    5,    1,  -10,  -10,
    ],
    [
         -12,   -7,   -4,    0,    0,   -4,   -7,  -12,
          -9,   -3,    1,    2,    2,    1,   -3,   -9,
          -7,    1,    4,    7,    7,    4,    1,   -7,
          -5,    3,    8,    9,    9,    8,    3,   -5,
          -4,    4,    8,    6,    6,    8,    4,   -4,
          -8,    3,    7,    6,    6,    7,    3,   -8,
          -7,    2,    5,    4,    4,    5,    2,   -7,
          -9,   -6,   -2,    4,    4,   -2,   -6,   -9,
    ],
    [
         -21,  -17,  -21,  -29,  -29,  -21,  -17,  -21,
         -17,  -13,  -17,  -25,  -25,  -16,  -13,  -17,
         -11,   -9,  -15,  -22,  -23,  -15,   -8,  -11,
          -5,   -3,   -9,  -19,  -18,   -8,   -3,   -5,
           1,    3,   -2,  -13,  -12,   -2,    3,    2,
          10,   14,    7,   -5,   -6,    4,   13,   12,
          30,   37,   23,    5,    1,   14,   41,   35,
          43,   57,   48,    9,   15,    9,   55,   45,
    ],
];

#[rustfmt::skip]
pub const EG_PSQT: [[i32; 64]; 6] = [
    [
           0,    0,    0,    0,    0,    0,    0,    0,
          64,   66,   69,   70,   70,   69,   66,   64,
          32,   34,   37,   38,   38,   37,   34,   32,
          13,   15,   13,   15,   15,   13,   15,   13,
           2,    4,    1,    4,    4,    1,    4,    2,
         -11,   -9,   -7,   -2,   -2,   -7,   -9,  -11,
         -15,   -8,   -7,   -9,   -9,   -7,   -8,  -15,
           0,    0,    0,    0,    0,    0,    0,    0,
    ],
    [
         -34,  -22,  -14,   -9,   -9,  -14,  -22,  -34,
         -21,   -8,    3,   10,   10,    3,   -8,  -21,
         -10,    7,   19,   22,   22,   19,    7,  -10,
          -5,   10,   24,   28,   28,   24,   10,   -5,
          -6,   11,   24,   29,   29,   24,   11,   -6,
         -10,    7,   14,   20,   20,   14,    7,  -10,
         -19,   -9,    1,    8,    8,    1,   -9,  -19,
         -32,  -20,  -12,   -9,   -9,  -12,  -20,  -32,
    ],
    [
         -18,  -12,   -8,   -6,   -6,   -8,  -12,  -18,
         -13,   -2,    5,    6,    6,    5,   -2,  -13,
          -7,    3,   12,   13,   13,   12,    3,   -7,
          -6,    5,   13,   19,   19,   13,    5,   -6,
          -6,    4,   13,   19,   19,   13,    4,   -6,
          -9,    4,   10,   15,   15,   10,    4,   -9,
         -12,   -2,    0,    4,    4,    0,   -2,  -12,
         -19,  -13,   -6,   -6,   -6,   -6,  -13,  -19,
    ],
    [
           8,   10,   10,   14,   14,   10,   10,    8,
          10,   10,   13,   15,   15,   13,   10,   10,
           4,    7,    8,   10,   10,    8,    7,    4,
          -1,    2,    5,    6,    6,    5,    2,   -1,
          -4,   -3,    0,    3,    3,    0,   -3,   -4,
         -10,   -8,   -9,   -6,   -6,   -9,   -8,  -10,
         -14,  -12,  -11,  -11,  -11,  -11,  -12,  -14,
         -13,  -14,  -10,   -9,   -9,  -10,  -14,  -13,
    ],
    [
         -23,  -15,   -9,   -5,   -5,   -9,  -15,  -23,
         -15,   -1,    7,   11,   11,    7,   -1,  -15,
          -9,    5,   15,   19,   19,   15,    5,   -9,
          -5,    9,   20,   25,   25,   20,    9,   -5,
          -5,    9,   20,   24,   24,   20,    9,   -5,
         -13,    3,   12,   13,   13,   12,    3,  -13,
         -19,   -8,   -1,    1,    1,   -1,   -8,  -19,
         -26,  -19,  -13,   -8,   -8,  -13,  -19,  -26,
    ],
    [
         -37,  -25,  -17,  -13,  -13,  -17,  -25,  -37,
         -21,   -6,    7,   13,   13,    7,   -5,  -21,
         -13,    7,   21,   27,   26,   21,    8,  -13,
          -9,   12,   27,   34,   36,   28,   14,   -9,
          -9,   13,   27,   35,   36,   28,   12,   -8,
         -13,    6,   21,   23,   23,   18,    9,  -12,
         -22,   -8,    4,   11,    7,    4,   -9,  -21,
         -37,  -27,  -19,  -12,  -11,  -19,  -26,  -39,
    ],
];

