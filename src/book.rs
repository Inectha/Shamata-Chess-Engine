//! Native Polyglot (`.bin`) opening book reader for Shamata.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::bitboard::{file_of, make_square, square_to_uci, PAWN_ATTACKS};
use crate::board::{Board, CASTLE_BK, CASTLE_BQ, CASTLE_WK, CASTLE_WQ};
use crate::polyglot_keys::POLYGLOT_RANDOM;
use crate::types::{Color, Move, Piece};

#[derive(Copy, Clone, Debug)]
pub struct BookEntry {
    pub uci_move: [u8; 5],
    pub uci_len: usize,
    pub weight: u16,
}

impl BookEntry {
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.uci_move[..self.uci_len]).unwrap_or("")
    }
}

/// Computes the exact Polyglot specification 64-bit Zobrist hash for `board`.
pub fn polyglot_hash(board: &Board) -> u64 {
    let mut h = 0u64;

    for sq in 0..64u8 {
        if let Some((color, piece)) = board.mailbox[sq as usize] {
            let kind = match (color, piece) {
                (Color::Black, Piece::Pawn) => 0,
                (Color::White, Piece::Pawn) => 1,
                (Color::Black, Piece::Knight) => 2,
                (Color::White, Piece::Knight) => 3,
                (Color::Black, Piece::Bishop) => 4,
                (Color::White, Piece::Bishop) => 5,
                (Color::Black, Piece::Rook) => 6,
                (Color::White, Piece::Rook) => 7,
                (Color::Black, Piece::Queen) => 8,
                (Color::White, Piece::Queen) => 9,
                (Color::Black, Piece::King) => 10,
                (Color::White, Piece::King) => 11,
            };
            h ^= POLYGLOT_RANDOM[64 * kind + sq as usize];
        }
    }

    if (board.castling & CASTLE_WK) != 0 {
        h ^= POLYGLOT_RANDOM[768];
    }
    if (board.castling & CASTLE_WQ) != 0 {
        h ^= POLYGLOT_RANDOM[769];
    }
    if (board.castling & CASTLE_BK) != 0 {
        h ^= POLYGLOT_RANDOM[770];
    }
    if (board.castling & CASTLE_BQ) != 0 {
        h ^= POLYGLOT_RANDOM[771];
    }

    // Polyglot spec: only hash EP file if side-to-move has a pawn capable of capturing EP
    if let Some(ep_sq) = board.ep_square {
        let us = board.side;
        let them = us.opposite();
        if (PAWN_ATTACKS[them.index()][ep_sq as usize]
            & board.pieces[us.index()][Piece::Pawn.index()])
            != 0
        {
            h ^= POLYGLOT_RANDOM[772 + file_of(ep_sq) as usize];
        }
    }

    if board.side == Color::White {
        h ^= POLYGLOT_RANDOM[780];
    }

    h
}

fn decode_polyglot_move(board: &Board, raw: u16) -> String {
    let to_file = (raw & 7) as u8;
    let to_rank = ((raw >> 3) & 7) as u8;
    let from_file = ((raw >> 6) & 7) as u8;
    let from_rank = ((raw >> 9) & 7) as u8;
    let promo = (raw >> 12) & 7;

    let from_sq = make_square(from_file, from_rank);
    let mut to_sq = make_square(to_file, to_rank);

    // Convert Polyglot castling notation (king captures own rook) to standard UCI castling
    if let Some((_, Piece::King)) = board.mailbox[from_sq as usize] {
        if from_sq == 4 && to_sq == 7 {
            to_sq = 6; // e1h1 -> e1g1
        } else if from_sq == 4 && to_sq == 0 {
            to_sq = 2; // e1a1 -> e1c1
        } else if from_sq == 60 && to_sq == 63 {
            to_sq = 62; // e8h8 -> e8g8
        } else if from_sq == 60 && to_sq == 56 {
            to_sq = 58; // e8a8 -> e8c8
        }
    }

    let mut s = format!("{}{}", square_to_uci(from_sq), square_to_uci(to_sq));
    match promo {
        1 => s.push('n'),
        2 => s.push('b'),
        3 => s.push('r'),
        4 => s.push('q'),
        _ => {}
    }
    s
}

/// Probes a Polyglot `.bin` file for all matching entries at `board`.
pub fn probe_entries(path: &Path, board: &Board) -> Vec<(String, u16)> {
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let Ok(meta) = file.metadata() else {
        return Vec::new();
    };
    let num_entries = (meta.len() / 16) as usize;
    if num_entries == 0 {
        return Vec::new();
    }

    let target_key = polyglot_hash(board);
    let mut lo = 0usize;
    let mut hi = num_entries;
    let mut buf = [0u8; 16];

    // Binary search for lower bound of `target_key`
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if file.seek(SeekFrom::Start((mid * 16) as u64)).is_err()
            || file.read_exact(&mut buf).is_err()
        {
            return Vec::new();
        }
        let key = u64::from_be_bytes(buf[0..8].try_into().unwrap());
        if key < target_key {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }

    let mut results = Vec::new();
    let mut idx = lo;
    while idx < num_entries {
        if file.seek(SeekFrom::Start((idx * 16) as u64)).is_err()
            || file.read_exact(&mut buf).is_err()
        {
            break;
        }
        let key = u64::from_be_bytes(buf[0..8].try_into().unwrap());
        if key != target_key {
            break;
        }
        let raw_mv = u16::from_be_bytes([buf[8], buf[9]]);
        let weight = u16::from_be_bytes([buf[10], buf[11]]);
        results.push((decode_polyglot_move(board, raw_mv), weight));
        idx += 1;
    }

    results
}

/// Picks a legal weighted book move from `path` if available.
pub fn probe_book_move(path: &Path, board: &mut Board, best_only: bool) -> Option<Move> {
    let raw_entries = probe_entries(path, board);
    if raw_entries.is_empty() {
        return None;
    }

    let mut legal_entries: Vec<(Move, u32)> = Vec::new();
    for (uci, weight) in raw_entries {
        if let Some(mv) = board.parse_uci_move(&uci) {
            legal_entries.push((mv, (weight as u32).max(1)));
        }
    }
    if legal_entries.is_empty() {
        return None;
    }

    if best_only || legal_entries.len() == 1 {
        return legal_entries
            .into_iter()
            .max_by_key(|&(_, w)| w)
            .map(|(m, _)| m);
    }

    let total: u64 = legal_entries.iter().map(|&(_, w)| w as u64).sum();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0u64, |d| d.subsec_nanos() as u64);
    let mut x = board.hash ^ nanos.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 31;
    let pick = x % total;

    let mut acc = 0u64;
    for (mv, w) in legal_entries {
        acc += w as u64;
        if pick < acc {
            return Some(mv);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polyglot_startpos_hash_matches_spec() {
        let board = Board::startpos();
        assert_eq!(polyglot_hash(&board), 0x463b_9618_1691_fc9c);
    }

    #[test]
    fn polyglot_probes_gm2001_book() {
        let path = Path::new("books/gm2001.bin");
        if path.exists() {
            let mut board = Board::startpos();
            let entries = probe_entries(path, &board);
            assert!(
                !entries.is_empty(),
                "Expected startpos moves in books/gm2001.bin"
            );
            let mv = probe_book_move(path, &mut board, true);
            assert!(mv.is_some());
        }
    }
}
