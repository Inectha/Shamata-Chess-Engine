//! Non-blocking Universal Chess Interface (UCI) protocol handler for Shamata
//! with Multi-Core Lazy SMP (`Threads`), instant `stop`, `UCI_ShowWDL`,
//! live `go infinite` broadcast updates, and `BroadcastJson` telemetry.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use crate::board::Board;
use crate::book::probe_book_move;
use crate::eval::StyleWeights;
use crate::human::{compute_objective_wdl, decide_human_move, HumanConfig, HumanDecision};
use crate::movegen::perft;
use crate::search::{run_parallel_search, SearchLimits, SearchPool, SearchResult, MAX_DEPTH};
use crate::syzygy::SyzygyTablebase;
use crate::tt::TranspositionTable;
use crate::types::{Color, Move};

#[derive(Clone, Debug)]
pub struct EngineOptions {
    pub hash_mb: usize,
    pub threads: usize,
    pub multi_pv: usize,
    pub own_book: bool,
    pub book_file: String,
    pub syzygy_path: String,
    pub human: HumanConfig,
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self {
            hash_mb: 64,
            threads: 1,
            multi_pv: 1,
            own_book: false,
            book_file: "books/gm2001.bin".to_string(),
            syzygy_path: "syzygy".to_string(),
            human: HumanConfig::default(),
        }
    }
}

fn stop_and_join(stop_flag: &Arc<AtomicBool>, handle: &mut Option<JoinHandle<()>>) {
    if let Some(h) = handle.take() {
        stop_flag.store(true, Ordering::Relaxed);
        let _ = h.join();
    }
}

fn wait_for_join(handle: &mut Option<JoinHandle<()>>) {
    if let Some(h) = handle.take() {
        let _ = h.join();
    }
}

/// Resolves the final UCI `bestmove` and runs Studio / `SHAMATA_JSON` telemetry when active.
/// When `HumanMode = false` (`!human_cfg.is_active()`) and `BroadcastJson = true`, emits the full
/// Studio analysis & `SHAMATA_JSON` while keeping `bestmove` strictly equal to `result.best_move`.
pub fn resolve_post_search_move(
    search_board: &Board,
    result: &SearchResult,
    tt: &TranspositionTable,
    human_cfg: &HumanConfig,
    weights: &StyleWeights,
) -> (Move, Option<HumanDecision>) {
    if human_cfg.is_active() {
        let mut eval_board = search_board.clone();
        let decision = decide_human_move(&mut eval_board, result, tt, human_cfg, weights, false);
        let chosen = decision.chosen_move;
        (chosen, Some(decision))
    } else if human_cfg.wants_studio_telemetry() {
        let mut eval_board = search_board.clone();
        let decision = decide_human_move(&mut eval_board, result, tt, human_cfg, weights, false);
        (result.best_move, Some(decision))
    } else {
        (result.best_move, None)
    }
}

fn resolve_resource_path(raw: &str) -> PathBuf {
    let p = PathBuf::from(raw);
    if p.exists() || p.is_absolute() {
        return p;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(raw);
            if candidate.exists() {
                return candidate;
            }
        }
    }
    p
}

pub fn run_uci_loop() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut board = Board::startpos();
    let mut options = EngineOptions::default();
    let mut tt = Arc::new(TranspositionTable::new(options.hash_mb));
    let pool = Arc::new(Mutex::new(SearchPool::new(options.threads)));
    let mut tb: Option<Arc<SyzygyTablebase>> = SyzygyTablebase::load_dir(
        &resolve_resource_path(&options.syzygy_path).to_string_lossy(),
    )
    .ok()
    .map(Arc::new);
    let stop_flag = Arc::new(AtomicBool::new(false));
    let ponder_flag = Arc::new(AtomicBool::new(false));
    let mut search_handle: Option<JoinHandle<()>> = None;

    for line in stdin.lock().lines() {
        let Ok(raw) = line else { break };
        let cmd = raw.trim_start_matches('\u{feff}').trim();
        if cmd.is_empty() {
            continue;
        }

        let mut tokens = cmd.split_whitespace();
        let Some(first) = tokens.next() else { continue };

        match first {
            "uci" => {
                println!("id name Shamata 0.18.0");
                println!("id author Shamata Project");
                println!("option name Hash type spin default 64 min 1 max 2048");
                println!("option name Threads type spin default 1 min 1 max 64");
                println!("option name MultiPV type spin default 1 min 1 max 10");
                println!("option name Ponder type check default true");
                println!("option name OwnBook type check default false");
                println!("option name BookFile type string default books/gm2001.bin");
                println!("option name SyzygyPath type string default syzygy");
                println!("option name UCI_ShowWDL type check default false");
                println!("option name UCI_LimitStrength type check default false");
                println!("option name UCI_Elo type spin default 2000 min 800 max 3000");
                println!("option name HumanMode type check default false");
                println!("option name BroadcastJson type check default false");
                println!(
                    "option name Style type combo default Balanced var Balanced var Attack var Defense var Practical"
                );
                println!(
                    "option name SparringFocus type combo default Normal var Normal var TestDefense var TestEndgame var TestTactics"
                );
                println!("option name TimePressure type spin default 0 min 0 max 100");
                println!("uciok");
            }
            "isready" => {
                println!("readyok");
            }
            "stop" => {
                ponder_flag.store(false, Ordering::Relaxed);
                stop_and_join(&stop_flag, &mut search_handle);
            }
            "ponderhit" => {
                ponder_flag.store(false, Ordering::Relaxed);
            }
            "ucinewgame" => {
                ponder_flag.store(false, Ordering::Relaxed);
                stop_and_join(&stop_flag, &mut search_handle);
                tt.clear();
                if let Ok(mut p) = pool.lock() {
                    p.clear();
                }
                board = Board::startpos();
            }
            "setoption" => {
                stop_and_join(&stop_flag, &mut search_handle);
                let prev_hash = options.hash_mb;
                let prev_threads = options.threads;
                let prev_syzygy = options.syzygy_path.clone();
                parse_setoption(cmd, &mut options);
                if options.hash_mb != prev_hash {
                    tt = Arc::new(TranspositionTable::new(options.hash_mb));
                }
                if options.threads != prev_threads {
                    if let Ok(mut p) = pool.lock() {
                        p.set_threads(options.threads);
                    }
                }
                if options.syzygy_path != prev_syzygy {
                    tb = if options.syzygy_path.is_empty() {
                        None
                    } else {
                        SyzygyTablebase::load_dir(
                            &resolve_resource_path(&options.syzygy_path).to_string_lossy(),
                        )
                        .ok()
                        .map(Arc::new)
                    };
                }
            }
            "position" => {
                stop_and_join(&stop_flag, &mut search_handle);
                parse_position(&mut board, tokens);
            }
            "go" => {
                ponder_flag.store(false, Ordering::Relaxed);
                stop_and_join(&stop_flag, &mut search_handle);
                stop_flag.store(false, Ordering::Relaxed);

                let (raw_limits, is_infinite, is_ponder, auto_tp) =
                    parse_go(&board, &options, tokens);
                if is_ponder {
                    ponder_flag.store(true, Ordering::Relaxed);
                }

                // Probe Polyglot opening book immediately if OwnBook is enabled and not analyzing/pondering
                if options.own_book && !is_infinite && !is_ponder && !options.human.limit_strength {
                    let book_path = resolve_resource_path(&options.book_file);
                    if let Some(book_mv) = probe_book_move(&book_path, &mut board, false) {
                        println!("info string Shamata Book: {} ({})", book_mv.to_uci(), options.book_file);
                        println!("bestmove {}", book_mv.to_uci());
                        let _ = stdout.flush();
                        continue;
                    }
                }

                // Probe Syzygy DTZ tables at the root for instant mathematically optimal endgame moves
                if !is_infinite
                    && !is_ponder
                    && !options.human.limit_strength
                    && !options.human.broadcast_json
                {
                    if let Some(ref tablebase) = tb {
                        if let Some((tb_mv, tb_score)) = tablebase.probe_root_move(&mut board) {
                            let wdl_str = if options.human.show_wdl {
                                let (w, d, l) = if tb_score == 0 {
                                    (0, 1000, 0)
                                } else {
                                    compute_objective_wdl(tb_score)
                                };
                                format!(" wdl {w} {d} {l}")
                            } else {
                                String::new()
                            };
                            println!(
                                "info depth 1 score cp {tb_score}{wdl_str} nodes 1 time 1 pv {}",
                                tb_mv.to_uci()
                            );
                            println!("info string Shamata Syzygy TB exact move: {}", tb_mv.to_uci());
                            println!("bestmove {}", tb_mv.to_uci());
                            let _ = stdout.flush();
                            continue;
                        }
                    }
                }

                let mut human_cfg = options.human.clone();
                if (human_cfg.human_mode || human_cfg.limit_strength)
                    && human_cfg.time_pressure == 0
                    && auto_tp > 0
                {
                    // On full GM strength (!limit_strength), never let clock-based auto_tp
                    // cross the 40% threshold that caps search depth (5-7 ply) and triggers
                    // softmax blunder sampling.
                    human_cfg.time_pressure = if human_cfg.limit_strength {
                        auto_tp
                    } else {
                        auto_tp.min(35)
                    };
                }
                let mut limits = human_cfg.adjust_limits(raw_limits);
                limits.show_wdl = human_cfg.show_wdl;
                limits.live_broadcast =
                    (human_cfg.is_active() && is_infinite) || human_cfg.broadcast_json;
                limits.ponder = if is_ponder {
                    Some(ponder_flag.clone())
                } else {
                    None
                };

                let weights = if human_cfg.is_active() || human_cfg.style != "Balanced" {
                    StyleWeights::for_style(&human_cfg.style)
                } else {
                    StyleWeights::default()
                };

                let search_board = board.clone();
                let tt_clone = tt.clone();
                let tt_for_human = tt.clone();
                let tb_clone = tb.clone();
                let pool_clone = pool.clone();
                let threads = options.threads;
                let stop_clone = stop_flag.clone();
                let ponder_clone = ponder_flag.clone();

                search_handle = Some(thread::spawn(move || {
                    let live_ref = if limits.live_broadcast {
                        Some(&human_cfg)
                    } else {
                        None
                    };
                    let result = {
                        let mut p = pool_clone.lock().unwrap();
                        p.search(
                            &search_board,
                            tt_clone,
                            threads,
                            weights,
                            limits,
                            stop_clone.clone(),
                            live_ref,
                            tb_clone,
                        )
                    };

                    // UCI rule: during `go ponder`, never send `bestmove` until `ponderhit` or `stop`!
                    while is_ponder
                        && ponder_clone.load(Ordering::Relaxed)
                        && !stop_clone.load(Ordering::Relaxed)
                    {
                        thread::sleep(std::time::Duration::from_millis(5));
                    }

                    let (final_move, _) = resolve_post_search_move(
                        &search_board,
                        &result,
                        &tt_for_human,
                        &human_cfg,
                        &weights,
                    );

                    println!("bestmove {}", final_move.to_uci());
                    let _ = io::stdout().flush();
                }));
            }
            "bench" => {
                stop_and_join(&stop_flag, &mut search_handle);
                let depth = tokens
                    .next()
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(7);
                run_bench(depth, options.threads);
            }
            "perft" => {
                stop_and_join(&stop_flag, &mut search_handle);
                let depth = tokens
                    .next()
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(4);
                let start = Instant::now();
                let nodes = perft(&mut board, depth);
                let elapsed_ms = start.elapsed().as_millis().max(1);
                println!("perft({depth}) = {nodes} nodes in {elapsed_ms} ms");
            }
            "quit" => {
                stop_and_join(&stop_flag, &mut search_handle);
                break;
            }
            _ => {}
        }
        let _ = stdout.flush();
    }

    // If stdin reaches EOF without an explicit `quit`/`stop`, allow any active finite search to complete
    wait_for_join(&mut search_handle);
}

fn parse_go<'a>(
    board: &Board,
    options: &EngineOptions,
    mut tokens: impl Iterator<Item = &'a str>,
) -> (SearchLimits, bool, bool, u8) {
    let mut depth: Option<u8> = None;
    let mut movetime: Option<u64> = None;
    let mut wtime: Option<u64> = None;
    let mut btime: Option<u64> = None;
    let mut winc: u64 = 0;
    let mut binc: u64 = 0;
    let mut movestogo: Option<u64> = None;
    let mut max_nodes: Option<u64> = None;
    let mut infinite = false;
    let mut ponder = false;

    while let Some(tok) = tokens.next() {
        match tok {
            "depth" => depth = tokens.next().and_then(|s| s.parse().ok()),
            "movetime" => movetime = tokens.next().and_then(|s| s.parse().ok()),
            "wtime" => wtime = tokens.next().and_then(|s| s.parse().ok()),
            "btime" => btime = tokens.next().and_then(|s| s.parse().ok()),
            "winc" => winc = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0),
            "binc" => binc = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0),
            "movestogo" => movestogo = tokens.next().and_then(|s| s.parse().ok()),
            "nodes" => max_nodes = tokens.next().and_then(|s| s.parse().ok()),
            "infinite" => infinite = true,
            "ponder" => ponder = true,
            _ => {}
        }
    }

    let (soft_time_ms, hard_time_ms) = if let Some(mt) = movetime {
        let safe = mt.saturating_sub(15).max(10);
        (None, Some(safe))
    } else if infinite || depth.is_some() || max_nodes.is_some() {
        (None, None)
    } else {
        let (our_time, our_inc) = match board.side {
            Color::White => (wtime, winc),
            Color::Black => (btime, binc),
        };
        if let Some(t) = our_time {
            let mtg = movestogo.unwrap_or(30).max(1);
            let overhead = 30u64;
            let usable = t.saturating_sub(overhead);
            let base = usable / mtg + (our_inc * 3) / 4;
            let soft = base.clamp(15, (usable / 2).max(15));
            let hard = (base * 3).clamp(soft, (usable * 4 / 5).max(soft));
            (Some(soft), Some(hard))
        } else {
            (Some(1000), Some(2000))
        }
    };

    let auto_tp: u8 = if let (Some(wt), Some(bt)) = (wtime, btime) {
        let (our_t, opp_t) = match board.side {
            Color::White => (wt, bt),
            Color::Black => (bt, wt),
        };
        let base_tp: u8 = if our_t < 10_000 {
            85
        } else if our_t < 30_000 {
            65
        } else if our_t < 60_000 {
            45
        } else if our_t < 180_000 {
            20
        } else {
            0
        };
        let rel_bonus: u8 = if our_t > 0 && opp_t > our_t.saturating_mul(3) {
            15
        } else {
            0
        };
        base_tp.saturating_add(rel_bonus).min(100)
    } else {
        0
    };

    (
        SearchLimits {
            max_depth: depth.unwrap_or(MAX_DEPTH).clamp(1, MAX_DEPTH),
            soft_time_ms,
            hard_time_ms,
            max_nodes,
            multi_pv: options.multi_pv,
            emit_info: true,
            show_wdl: options.human.show_wdl,
            live_broadcast: false,
            ponder: None,
        },
        infinite,
        ponder,
        auto_tp,
    )
}

fn parse_setoption(cmd: &str, options: &mut EngineOptions) {
    let Some(name_pos) = cmd.find("name ") else {
        return;
    };
    let rest = &cmd[name_pos + 5..];
    let (name, value) = if let Some(val_pos) = rest.find(" value ") {
        (rest[..val_pos].trim(), rest[val_pos + 7..].trim())
    } else {
        (rest.trim(), "")
    };

    match name {
        "Hash" => {
            if let Ok(mb) = value.parse::<usize>() {
                options.hash_mb = mb.clamp(1, 2048);
            }
        }
        "Threads" => {
            if let Ok(t) = value.parse::<usize>() {
                options.threads = t.clamp(1, 64);
            }
        }
        "MultiPV" => {
            if let Ok(mpv) = value.parse::<usize>() {
                options.multi_pv = mpv.clamp(1, 10);
            }
        }
        "OwnBook" => options.own_book = value == "true",
        "BookFile" => {
            if !value.is_empty() {
                options.book_file = value.to_string();
            }
        }
        "SyzygyPath" => {
            if value != "<empty>" {
                options.syzygy_path = value.to_string();
            }
        }
        "UCI_ShowWDL" => options.human.show_wdl = value.eq_ignore_ascii_case("true"),
        "UCI_LimitStrength" => options.human.limit_strength = value == "true",
        "UCI_Elo" => {
            if let Ok(elo) = value.parse::<u16>() {
                options.human.elo = elo.clamp(800, 3000);
            }
        }
        "HumanMode" => options.human.human_mode = value == "true",
        "BroadcastJson" => options.human.broadcast_json = value == "true",
        "Style" => options.human.style = value.to_string(),
        "SparringFocus" => options.human.sparring_focus = value.to_string(),
        "TimePressure" => {
            if let Ok(tp) = value.parse::<u8>() {
                options.human.time_pressure = tp.clamp(0, 100);
            }
        }
        _ => {}
    }
}

fn parse_position<'a>(board: &mut Board, mut tokens: impl Iterator<Item = &'a str>) {
    let Some(kind) = tokens.next() else { return };
    match kind {
        "startpos" => {
            *board = Board::startpos();
            if let Some("moves") = tokens.next() {
                apply_moves(board, &mut tokens);
            }
        }
        "fen" => {
            let mut fen_parts = Vec::with_capacity(6);
            let mut has_moves = false;
            for tok in tokens.by_ref() {
                if tok == "moves" {
                    has_moves = true;
                    break;
                }
                fen_parts.push(tok);
            }
            if let Ok(b) = Board::from_fen(&fen_parts.join(" ")) {
                *board = b;
                if has_moves {
                    apply_moves(board, &mut tokens);
                }
            }
        }
        _ => {}
    }
}

fn apply_moves<'a>(board: &mut Board, tokens: &mut impl Iterator<Item = &'a str>) {
    for mv_str in tokens {
        if let Some(mv) = board.parse_uci_move(mv_str) {
            let _ = board.make_move(mv);
        }
    }
}

pub fn run_bench(depth: u8, threads: usize) {
    const BENCH_FENS: [&str; 6] = [
        Board::START_FEN,
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        "r1bqk2r/pp1nbppp/2p1pn2/3p4/2PP4/2N1PN2/PP2BPPP/R1BQ1RK1 b kq - 2 7",
        "2rr3k/pp3pp1/1nnqbN1p/3pN3/2pP4/2P3Q1/PPB4P/R4RK1 w - - 0 1",
        "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        "r2q1rk1/1pp2ppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP2PPP/R2Q1RK1 w - - 0 9",
    ];

    let tt = Arc::new(TranspositionTable::new(32));
    let stop = Arc::new(AtomicBool::new(false));
    let mut total_nodes = 0u64;
    let start = Instant::now();

    for fen in BENCH_FENS {
        tt.clear();
        stop.store(false, Ordering::Relaxed);
        let board = Board::from_fen(fen).expect("valid bench FEN");
        let limits = SearchLimits {
            max_depth: depth,
            emit_info: false,
            ..Default::default()
        };
        let res = run_parallel_search(
            &board,
            tt.clone(),
            threads,
            StyleWeights::default(),
            limits,
            stop.clone(),
            None,
        );
        total_nodes += res.nodes;
    }

    let elapsed_ms = start.elapsed().as_millis().max(1) as u64;
    let nps = (total_nodes * 1000) / elapsed_ms;
    println!(
        "Bench depth {depth} ({threads} thread(s)): {total_nodes} nodes in {elapsed_ms} ms ({nps} nps)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uci_options_combine_multipv_human_mode_and_wdl_sparring_focus() {
        let mut options = EngineOptions::default();
        parse_setoption("setoption name MultiPV value 3", &mut options);
        parse_setoption("setoption name HumanMode value true", &mut options);
        parse_setoption("setoption name UCI_ShowWDL value true", &mut options);
        parse_setoption("setoption name SparringFocus value TestTactics", &mut options);
        parse_setoption("setoption name Style value Attack", &mut options);

        assert_eq!(options.multi_pv, 3);
        assert!(options.human.human_mode);
        assert!(options.human.show_wdl);
        assert_eq!(options.human.sparring_focus, "TestTactics");
        assert_eq!(options.human.style, "Attack");
        assert!(options.human.is_active());

        let raw = SearchLimits {
            max_depth: 20,
            multi_pv: 1,
            show_wdl: options.human.show_wdl,
            ..Default::default()
        };
        let adjusted = options.human.adjust_limits(raw.clone());
        assert_eq!(adjusted.multi_pv, 3, "full GM strength must speed up to MultiPV=3");
        assert!(adjusted.show_wdl);
        assert_eq!(adjusted.max_depth, 20);

        // With UCI_LimitStrength=true or TimePressure>=40, MultiPV=5 remains active
        parse_setoption("setoption name UCI_LimitStrength value true", &mut options);
        assert_eq!(options.human.adjust_limits(raw.clone()).multi_pv, 5);
        parse_setoption("setoption name UCI_LimitStrength value false", &mut options);
        parse_setoption("setoption name TimePressure value 45", &mut options);
        assert_eq!(options.human.adjust_limits(raw).multi_pv, 5);
    }

    #[test]
    fn uci_sparring_focus_activates_human_layer_with_wdl() {
        let mut options = EngineOptions::default();
        parse_setoption("setoption name UCI_ShowWDL value True", &mut options);
        parse_setoption("setoption name SparringFocus value TestDefense", &mut options);

        assert!(options.human.show_wdl);
        assert!(options.human.is_active());

        let board = Board::startpos();
        let tokens = "depth 4".split_whitespace();
        let (raw, is_inf, is_ponder, _) = parse_go(&board, &options, tokens);
        assert!(!is_inf);
        assert!(!is_ponder);

        let mut limits = options.human.adjust_limits(raw);
        limits.show_wdl = options.human.show_wdl;
        assert!(limits.show_wdl);
        assert_eq!(limits.multi_pv, 3);
        assert_eq!(limits.max_depth, 4);
    }

    #[test]
    fn broadcast_json_works_with_human_mode_false_while_preserving_objective_bestmove() {
        let mut options = EngineOptions::default();
        parse_setoption("setoption name HumanMode value false", &mut options);
        parse_setoption("setoption name BroadcastJson value true", &mut options);
        // Pick an assertive style so HumanGM recommendation could even differ within <=25cp,
        // yet UCI bestmove MUST strictly remain result.best_move!
        parse_setoption("setoption name Style value Defense", &mut options);
        options.human.emit_commentary = false;

        assert!(!options.human.human_mode);
        assert!(!options.human.is_active());
        assert!(options.human.wants_studio_telemetry());

        let board = Board::from_fen(
            "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQK2R w KQkq - 2 6",
        )
        .unwrap();
        let (raw_limits, is_infinite, _, _) = parse_go(&board, &options, "depth 5".split_whitespace());
        let mut limits = options.human.adjust_limits(raw_limits);
        limits.emit_info = false;
        limits.live_broadcast =
            (options.human.is_active() && is_infinite) || options.human.broadcast_json;
        assert_eq!(limits.multi_pv, 3, "BroadcastJson=true must search at least MultiPV=3 for Studio");
        assert!(limits.live_broadcast, "BroadcastJson=true must enable live broadcast even when HumanMode=false");

        let tt = Arc::new(TranspositionTable::new(8));
        let stop = Arc::new(AtomicBool::new(false));
        let result = run_parallel_search(
            &board,
            tt.clone(),
            1,
            StyleWeights::default(),
            limits,
            stop,
            None,
        );
        assert!(result.pv_lines.len() >= 3);

        let (final_move, studio_dec) = resolve_post_search_move(
            &board,
            &result,
            &tt,
            &options.human,
            &StyleWeights::default(),
        );
        let dec = studio_dec.expect("Studio decision must be generated when BroadcastJson=true");
        assert_eq!(
            final_move, result.best_move,
            "bestmove must strictly remain result.best_move when HumanMode=false"
        );
        assert!(dec.candidates.len() >= 3);
    }
}
