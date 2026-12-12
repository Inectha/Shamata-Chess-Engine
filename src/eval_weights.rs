//! Texel-tuned evaluation weights for Shamata (trained on TWIC 2026 GM games).

pub const MG_VALUE: [i32; 6] = [76, 349, 365, 470, 1050, 0];
pub const EG_VALUE: [i32; 6] = [123, 337, 329, 581, 979, 0];

pub const BISHOP_PAIR_MG: i32 = 39;
pub const BISHOP_PAIR_EG: i32 = 104;
pub const DOUBLED_MG: i32 = -9;
pub const DOUBLED_EG: i32 = -3;
pub const ISOLATED_MG: i32 = -9;
pub const ISOLATED_EG: i32 = -15;
pub const BACKWARD_MG: i32 = -23;
pub const BACKWARD_EG: i32 = -18;
pub const PHALANX_MG: i32 = 8;
pub const PHALANX_EG: i32 = 9;
pub const PROTECTED_MG: i32 = 18;
pub const PROTECTED_EG: i32 = 12;
pub const ROOK_OPEN_MG: i32 = 24;
pub const ROOK_OPEN_EG: i32 = 28;
pub const ROOK_SEMI_MG: i32 = 10;
pub const ROOK_SEMI_EG: i32 = 30;
pub const ROOK_7TH_MG: i32 = -9;
pub const ROOK_7TH_EG: i32 = 21;
pub const OUTPOST_MG: i32 = 11;
pub const OUTPOST_EG: i32 = 17;
pub const KING_SHIELD_MG: i32 = 6;
pub const KING_OPEN_OWN_MG: i32 = -10;
pub const KING_OPEN_BOTH_MG: i32 = -21;
pub const THREAT_MINOR_MG: i32 = 24;
pub const THREAT_MINOR_EG: i32 = 26;
pub const THREAT_ROOK_MG: i32 = 48;
pub const THREAT_ROOK_EG: i32 = 35;
pub const THREAT_QUEEN_MG: i32 = 61;
pub const THREAT_QUEEN_EG: i32 = 49;
pub const MOB_KNIGHT_MG: i32 = 4;
pub const MOB_KNIGHT_EG: i32 = 11;
pub const MOB_BISHOP_MG: i32 = 5;
pub const MOB_BISHOP_EG: i32 = 8;
pub const MOB_ROOK_MG: i32 = 2;
pub const MOB_ROOK_EG: i32 = 4;
pub const MOB_QUEEN_MG: i32 = 1;
pub const MOB_QUEEN_EG: i32 = 4;
pub const ROOK_CONNECTED_MG: i32 = 6;
pub const ROOK_CONNECTED_EG: i32 = 5;
pub const ROOK_BEHIND_PASSER_MG: i32 = 13;
pub const ROOK_BEHIND_PASSER_EG: i32 = 26;
pub const BAD_BISHOP_FIXED_MG: i32 = -8;
pub const BAD_BISHOP_FIXED_EG: i32 = -13;
pub const BISHOP_TWO_FLANK_EG: i32 = 24;
pub const KNIGHT_LOCKED_CENTER_MG: i32 = 6;
pub const KNIGHT_LOCKED_CENTER_EG: i32 = 10;
pub const BISHOP_OUTPOST_MG: i32 = 16;
pub const BISHOP_OUTPOST_EG: i32 = 12;
pub const BISHOP_LONG_DIAG_MG: i32 = 12;
pub const QUEENSIDE_MAJ_MG: i32 = 6;
pub const QUEENSIDE_MAJ_EG: i32 = 14;
pub const QUEENSIDE_ADV_EG: i32 = 7;
pub const CENTER_CTRL_MG: i32 = 5;
pub const CENTER_DUO_MG: i32 = 12;
pub const CENTER_SPACE_MG: i32 = 2;
pub const KING_STORM_MG: i32 = -12;
pub const KING_ADJ_OPEN_MG: i32 = -11;
pub const KING_EXPOSURE_MG: i32 = -4;
pub const KING_ACTIVE_EG: i32 = 9;
pub const KING_PAWN_ATTACK_EG: i32 = 16;
pub const TEMPO: i32 = 12;

pub const PASSED_PAWN_MG: [i32; 8] = [0, -12, 4, -18, 16, 68, 74, 0];
pub const PASSED_PAWN_EG: [i32; 8] = [0, 31, 20, 45, 64, 64, 81, 0];

#[rustfmt::skip]
pub const MG_PSQT: [[i32; 64]; 6] = [
    [
           0,    0,    0,    0,    0,    0,    0,    0,
          92,  129,   63,   98,   68,  123,   28,  -20,
          -5,   14,   35,   53,   58,   52,   30,  -15,
           3,   11,   -3,    7,   32,   11,    8,   -2,
          -2,  -12,  -10,  -10,   14,   16,    4,   -8,
         -26,  -26,  -25,  -16,    9,    9,   -8,  -27,
          -9,  -18,  -18,   28,  -18,   24,   12,  -23,
           0,    0,    0,    0,    0,    0,    0,    0,
    ],
    [
        -166,  -87,  -33,  -48,   62,  -97,  -16, -106,
         -72,  -39,   67,   42,   26,   60,    5,  -20,
         -42,   57,   40,   55,   82,  132,   83,   41,
          16,   -1,   19,   33,   12,   41,    8,   26,
          -3,  -10,   21,    7,   28,   20,   -3,    0,
         -19,   -9,    3,    9,   29,   10,   12,    2,
         -27,  -35,  -29,   19,   12,   16,   -8,  -14,
        -110,    1,  -56,  -38,   -8,  -16,   -1,  -22,
    ],
    [
         -27,    1,  -80,  -41,  -27,  -41,    7,   -8,
         -24,   14,  -16,  -14,   26,   56,   13,  -49,
         -12,   22,   51,   21,   38,   60,   33,   -2,
          -9,   14,    0,   49,   30,   44,    2,    8,
          -7,    8,   -6,   26,   32,    3,    1,   28,
           6,   25,   -6,   11,   21,   19,   26,   -5,
           2,    1,   11,   -7,   -5,   32,   42,   17,
         -26,   21,   -5,  -22,  -19,   13,  -19,  -14,
    ],
    [
          39,   43,   23,   49,   65,   12,   31,   47,
          21,   21,   48,   53,   77,   65,   28,   45,
           2,   25,   24,   31,   15,   47,   65,   22,
         -17,  -12,   19,   44,   21,   33,   -5,  -17,
         -36,  -24,   -9,    5,   19,  -21,    9,  -15,
         -32,    3,  -14,  -27,   18,   10,  -10,  -11,
         -54,  -22,  -11,  -19,  -23,   -1,  -26,  -64,
         -20,  -23,  -21,  -17,  -10,   -2,  -19,  -11,
    ],
    [
         -28,   -3,   25,   11,   56,   44,   41,   42,
          -9,  -14,    4,   -5,  -13,   56,   20,   58,
         -10,   -8,    8,   -1,   23,   58,   35,   21,
         -15,  -19,   -7,  -12,    9,    4,   -3,  -26,
           9,   -1,    0,  -22,  -12,   -3,  -18,  -47,
          -5,   -7,   -8,    4,  -10,    3,  -11,   -2,
         -26,    1,    5,    4,   25,   15,   -7,   12,
           8,  -15,   -4,   17,   -2,   -1,  -26,  -47,
    ],
    [
         -65,   23,   16,  -15,  -56,  -34,    2,   13,
          29,    0,  -17,   -7,   -8,   -4,  -38,  -29,
          -9,   24,    2,  -15,  -17,    9,   22,  -22,
         -17,  -19,   -9,  -29,  -28,  -23,  -12,  -37,
         -49,   -2,  -26,  -39,  -45,  -39,  -31,  -48,
         -17,   -9,  -15,  -35,  -47,  -32,  -25,  -35,
          -7,   20,  -15,  -63,  -36,   -5,   16,    0,
          -8,   52,    3,  -52,   -1,  -34,   -4,   -5,
    ],
];

#[rustfmt::skip]
pub const EG_PSQT: [[i32; 64]; 6] = [
    [
           0,    0,    0,    0,    0,    0,    0,    0,
         164,  159,  142,  133,  132,  123,  165,  178,
          77,   96,   82,   46,   22,   67,   92,   87,
          63,   33,  -10,  -34,  -24,   20,   34,   33,
          28,   31,  -22,   14,   -9,    8,   17,    6,
           5,   16,  -10,   21,   21,   14,  -18,  -10,
          20,    8,   -1,   19,   38,   14,    9,  -10,
           0,    0,    0,    0,    0,    0,    0,    0,
    ],
    [
         -57,  -30,  -10,  -24,  -30,  -25,  -61,  -97,
         -26,   -8,  -29,    2,   -5,  -25,  -23,  -55,
         -22,  -12,   21,   11,  -10,   -2,  -14,  -38,
         -11,  -13,   28,   25,   20,   18,    6,  -10,
          -7,   -4,   10,   32,   15,   36,    5,  -13,
         -26,  -17,   -2,   -5,    2,  -14,  -26,  -17,
         -39,  -13,   -5,  -14,    0,  -36,  -23,  -38,
         -27,  -49,  -21,  -11,  -19,  -10,  -43,  -65,
    ],
    [
         -13,  -22,    1,   -7,   -4,   -7,  -12,  -22,
          -7,  -10,   14,   -7,   -3,  -11,   -7,  -11,
           4,  -16,    2,  -13,    0,   19,   -4,    9,
          -1,   16,   -7,    2,   22,   17,   17,   15,
          -2,  -19,   -3,   27,   11,    9,  -17,   -5,
          -8,   -6,    2,    5,   26,    4,   -3,  -19,
          -3,  -33,  -14,  -11,   -8,  -18,  -13,  -18,
         -16,   -7,   -9,   -5,   -6,   -4,    4,  -13,
    ],
    [
          13,    6,   10,   16,   15,   17,   10,    3,
          16,    1,   -3,    4,    1,   11,   12,    4,
          25,   20,    9,   10,    3,    3,   10,    9,
          22,    6,   21,    7,   15,    4,   18,    9,
          11,    1,    8,    9,    6,  -10,    3,   -7,
           4,    3,   -6,   -5,    7,  -20,   -8,  -24,
           1,  -15,   -6,  -30,  -10,  -19,  -16,   -7,
          13,  -10,   -1,   -5,   -9,   -4,  -20,  -20,
    ],
    [
          -8,   19,   19,   26,   24,   20,    7,   17,
         -12,   29,   36,   40,   61,   26,   30,    4,
         -21,   12,   11,   49,   48,   36,   14,    0,
          10,   27,   31,   51,   61,   38,   56,   28,
         -15,   33,   31,   46,   33,   37,   31,   12,
         -24,  -23,   26,   17,   15,   19,    1,    1,
         -21,  -25,  -13,  -18,  -21,  -23,  -40,  -31,
         -35,  -22,  -18,  -43,   -5,  -31,  -19,  -41,
    ],
    [
         -75,  -34,  -17,  -18,  -10,   15,    6,  -18,
         -14,   25,   20,   15,   20,   45,   22,   10,
          11,   15,   30,   28,   33,   61,   47,    9,
         -11,   32,   27,   27,   36,   43,   40,    4,
         -21,   -1,   27,   33,   47,   40,   14,   -5,
         -14,   -8,   15,   17,   17,   10,    2,  -23,
         -31,    0,   -6,    7,   -3,    0,  -16,  -33,
         -49,  -37,  -31,  -10,  -50,  -23,  -23,  -90,
    ],
];

