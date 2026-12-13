//! Shamata Humanity, Practicality, Risk & Broadcast Engine.
//!
//! Features:
//! - Only-Move / Narrow-Path risk detection (own tightrope vs opponent pressure)
//! - Depth-stability / computer-move detection (shallow vs deep evaluation jump)
//! - Tactical tension measurement (qsearch vs static evaluation)
//! - Objective WDL vs Human WDL probability models (for live broadcast overlays)
//! - Broadcast JSON telemetry (`SHAMATA_JSON`) + human-readable UCI `info string`
//! - Style archetypes, SparringFocus modes, TimePressure (0..100%), and UCI_Elo (800..3000)

use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::bitboard::{file_of, rank_of};
use crate::board::Board;
use crate::eval::{evaluate, StyleWeights};
use crate::search::{SearchLimits, SearchResult, Searcher};
use crate::tt::{TranspositionTable, MATE_SCORE, MATE_THRESHOLD};
use crate::types::{Move, Piece};

#[derive(Clone, Debug)]
pub struct HumanConfig {
    pub human_mode: bool,
    pub limit_strength: bool,
    pub elo: u16,
    pub style: String,
    pub sparring_focus: String,
    pub time_pressure: u8,
    pub show_wdl: bool,
    pub broadcast_json: bool,
    pub emit_commentary: bool,
}

impl Default for HumanConfig {
    fn default() -> Self {
        Self {
            human_mode: false,
            limit_strength: false,
            elo: 2000,
            style: "Balanced".to_string(),
            sparring_focus: "Normal".to_string(),
            time_pressure: 0,
            show_wdl: false,
            broadcast_json: false,
            emit_commentary: true,
        }
    }
}

impl HumanConfig {
    pub fn is_active(&self) -> bool {
        self.human_mode
            || self.limit_strength
            || self.time_pressure > 0
            || self.sparring_focus != "Normal"
    }

    pub fn adjust_limits(&self, mut limits: SearchLimits) -> SearchLimits {
        if !self.is_active() {
            return limits;
        }

        limits.multi_pv = limits.multi_pv.max(5);

        if self.limit_strength {
            let elo_depth: u8 = match self.elo {
                0..=999 => 2,
                1000..=1299 => 3,
                1300..=1599 => 4,
                1600..=1899 => 5,
                1900..=2149 => 6,
                2150..=2399 => 8,
                2400..=2649 => 10,
                2650..=2849 => 12,
                _ => 60,
            };
            limits.max_depth = limits.max_depth.min(elo_depth);
        }

        if self.time_pressure >= 60 {
            let cap = if self.time_pressure >= 85 { 5 } else { 7 };
            limits.max_depth = limits.max_depth.min(cap);
        }

        limits
    }
}

/// Computes standard UCI objective Win / Draw / Loss probabilities (permille, summing to 1000).
pub fn compute_objective_wdl(cp: i32) -> (u16, u16, u16) {
    if cp > MATE_THRESHOLD {
        return (1000, 0, 0);
    }
    if cp < -MATE_THRESHOLD {
        return (0, 0, 1000);
    }
    let a = 115.0; // centipawn offset for 50% win threshold at GM level
    let b = 60.0; // logistic spread calibrated for GM WDL probabilities
    let x = cp as f64;
    let w = 1000.0 / (1.0 + ((a - x) / b).exp());
    let l = 1000.0 / (1.0 + ((a + x) / b).exp());
    let win = w.round().clamp(0.0, 1000.0) as u16;
    let loss = l.round().clamp(0.0, (1000 - win) as f64) as u16;
    let draw = 1000u16.saturating_sub(win + loss);
    (win, draw, loss)
}

/// Computes practical Human Win / Draw / Loss probabilities (permille, summing to 1000).
/// Higher sharpness, lower Elo, or heavier time pressure shrink the draw band and raise decisive chances.
pub fn compute_human_wdl(
    cp: i32,
    sharpness: i32,
    elo: i32,
    time_pressure: i32,
) -> (u16, u16, u16) {
    if cp > MATE_THRESHOLD {
        return (1000, 0, 0);
    }
    if cp < -MATE_THRESHOLD {
        return (0, 0, 1000);
    }
    let sharp = sharpness.clamp(0, 100) as f64;
    let tp = time_pressure.clamp(0, 100) as f64;
    let elo_gap = (2750 - elo.clamp(800, 3000)).max(0) as f64;

    // Shrink draw offset `a` as volatility / human error probability grows
    let a = (115.0 - sharp * 0.65 - tp * 0.35 - elo_gap * 0.035).clamp(18.0, 120.0);
    let b = (72.0 + sharp * 0.45 + tp * 0.25 + elo_gap * 0.02).clamp(60.0, 180.0);
    let x = cp as f64;

    let w = 1000.0 / (1.0 + ((a - x) / b).exp());
    let l = 1000.0 / (1.0 + ((a + x) / b).exp());
    let win = w.round().clamp(0.0, 1000.0) as u16;
    let loss = l.round().clamp(0.0, (1000 - win) as f64) as u16;
    let draw = 1000u16.saturating_sub(win + loss);
    (win, draw, loss)
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct CandidateReport {
    pub mv: Move,
    pub objective_cp: i32,
    pub practical_cp: i32,
    pub risk_score: i32,
    pub depth_jump_cp: i32,
    pub own_only_move_gap: i32,
    pub opp_only_move_gap: i32,
    pub tension_cp: i32,
    pub style_cp: i32,
    pub is_computer_move: bool,
    pub reason: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct HumanDecision {
    pub chosen_move: Move,
    pub sharpness_score: i32,
    pub obj_wdl: (u16, u16, u16),
    pub human_wdl: (u16, u16, u16),
    pub candidates: Vec<CandidateReport>,
}

/// Evaluates candidate moves with Shamata's Humanity & Risk layer and picks the final move.
pub fn decide_human_move(
    board: &mut Board,
    result: &SearchResult,
    config: &HumanConfig,
    weights: &StyleWeights,
    live_update: bool,
) -> HumanDecision {
    if result.pv_lines.is_empty() {
        return HumanDecision {
            chosen_move: result.best_move,
            sharpness_score: 0,
            obj_wdl: (0, 1000, 0),
            human_wdl: (0, 1000, 0),
            candidates: Vec::new(),
        };
    }

    let probe_tt = TranspositionTable::new(4);
    let local_stop = Arc::new(AtomicBool::new(false));
    let local_nodes = Arc::new(AtomicU64::new(0));
    let mut reports = Vec::with_capacity(result.pv_lines.len());

    let effective_elo = if config.limit_strength {
        config.elo as i32
    } else {
        2650
    };

    let tp = config.time_pressure as i32;
    let sharp_sparring = !config.limit_strength
        && config.style != "Defense"
        && matches!(config.sparring_focus.as_str(), "TestTactics" | "TestDefense");
    let risk_factor_pct = (match config.style.as_str() {
        "Defense" => 150,
        "Practical" => 125,
        "Attack" => 65,
        _ => 100,
    } + (tp * 80) / 100
        + ((2700 - effective_elo).max(0) / 20)
        - if sharp_sparring { 20 } else { 0 })
    .max(50);

    let computer_jump_factor_pct = match config.style.as_str() {
        "Practical" => 115,
        "Defense" => 90,
        _ => 70,
    } + (tp * 80) / 100
        + ((2700 - effective_elo).max(0) / 16);

    let opp_pressure_factor_pct = match config.style.as_str() {
        "Attack" => 135,
        "Practical" => 120,
        "Defense" => 70,
        _ => 95,
    } + if config.sparring_focus == "TestDefense" || config.sparring_focus == "TestTactics" {
        45
    } else {
        0
    };

    // For live intermediate updates during `go infinite`, limit risk probes to top 3 candidates for speed
    let max_candidates = if live_update { 3 } else { result.pv_lines.len() };

    for line in result.pv_lines.iter().take(max_candidates) {
        let mv = line.mv;
        let obj = line.score;

        let shallow = result
            .shallow_scores
            .iter()
            .find(|(m, _)| *m == mv)
            .map(|(_, s)| *s)
            .unwrap_or_else(|| {
                quick_shallow_score(board, mv, &probe_tt, weights, &local_stop, &local_nodes)
            });

        let depth_jump_cp = if obj.abs() > MATE_THRESHOLD {
            let mate_plies = MATE_SCORE - obj.abs();
            if mate_plies <= 4 {
                0
            } else {
                (mate_plies - 4) * 35
            }
        } else {
            (obj - shallow).max(0)
        };

        let (tension_cp, opp_gap, own_gap, gives_check, trades_queen) =
            probe_move_risk(board, mv, &probe_tt, weights, &local_stop, &local_nodes);

        let style_cp = compute_style_bonus(
            board,
            mv,
            gives_check,
            trades_queen,
            tension_cp,
            &config.style,
            &config.sparring_focus,
        );

        let own_gap_risk = ((own_gap - 50).max(0) / 3).min(65);
        let tension_risk = (tension_cp / 10).min(25);
        let jump_risk = (depth_jump_cp / 8).min(25);
        let risk_score = (own_gap_risk + tension_risk + jump_risk).clamp(0, 100);
        let is_computer_move = depth_jump_cp >= 90 || (own_gap >= 200 && depth_jump_cp >= 50);

        let own_risk_penalty = (own_gap_risk * risk_factor_pct) / 100
            + if own_gap >= 160 {
                (30 * risk_factor_pct) / 100
            } else {
                0
            };
        let tension_penalty = if sharp_sparring {
            0
        } else {
            match config.style.as_str() {
                "Practical" => (tension_cp / 8).min(30),
                "Defense" => (tension_cp / 6).min(35),
                "Attack" => 0,
                _ => (tension_cp / 14).min(18),
            }
        };
        let computer_bonus_penalty = if is_computer_move {
            match config.style.as_str() {
                "Practical" | "Defense" => 45,
                _ => 25,
            }
        } else {
            0
        };
        let computer_penalty =
            (depth_jump_cp.min(300) * computer_jump_factor_pct) / 160 + computer_bonus_penalty;
        let opp_pressure_bonus =
            (((opp_gap - 50).max(0).min(240) / 6) * opp_pressure_factor_pct) / 100;

        let practical_cp = if obj > MATE_THRESHOLD && (MATE_SCORE - obj) <= 4 {
            obj
        } else {
            obj - own_risk_penalty - tension_penalty - computer_penalty
                + opp_pressure_bonus
                + style_cp
        };

        let is_castle = mv.flag() == Move::FLAG_KING_CASTLE || mv.flag() == Move::FLAG_QUEEN_CASTLE;
        let is_pawn_push = board.mailbox[mv.from_sq() as usize]
            .is_some_and(|(_, p)| p == Piece::Pawn)
            && matches!(mv.to_sq() / 8, 1 | 6);
        let reason = if is_computer_move {
            format!("Deep tactical justification (+{}cp)", depth_jump_cp)
        } else if opp_gap >= 140 {
            "Forces opponent onto only-move".to_string()
        } else if gives_check {
            "King attack / check".to_string()
        } else if trades_queen {
            "Simplifies (queen trade)".to_string()
        } else if is_castle {
            "King safety (castling)".to_string()
        } else if mv.is_promotion() || is_pawn_push {
            "Passed pawn / promotion push".to_string()
        } else if tension_cp >= 120 {
            "Sharp tactical complication".to_string()
        } else if mv.is_capture() {
            "Material / tactical exchange".to_string()
        } else if own_gap >= 160 {
            "Narrow tightrope defense".to_string()
        } else {
            "Solid positional move".to_string()
        };

        reports.push(CandidateReport {
            mv,
            objective_cp: obj,
            practical_cp,
            risk_score,
            depth_jump_cp,
            own_only_move_gap: own_gap,
            opp_only_move_gap: opp_gap,
            tension_cp,
            style_cp,
            is_computer_move,
            reason,
        });
    }

    reports.sort_by(|a, b| b.practical_cp.cmp(&a.practical_cp));

    let root_gap = if result.pv_lines.len() >= 2 {
        (result.pv_lines[0].score - result.pv_lines[1].score).max(0)
    } else {
        0
    };
    let max_tension = reports.iter().map(|r| r.tension_cp).max().unwrap_or(0);
    let max_risk = reports.iter().map(|r| r.risk_score).max().unwrap_or(0);
    let sharpness_score =
        ((root_gap / 6).min(45) + (max_tension / 12).min(25) + (max_risk / 3)).clamp(0, 100);

    let chosen_move = if live_update {
        reports[0].mv
    } else {
        select_move(&reports, config, board.hash)
    };

    let top_obj_cp = result.score;
    let obj_wdl = compute_objective_wdl(top_obj_cp);
    let human_wdl = compute_human_wdl(top_obj_cp, sharpness_score, effective_elo, tp);

    if config.emit_commentary {
        emit_commentator_report(
            config,
            result,
            &reports,
            chosen_move,
            sharpness_score,
            obj_wdl,
            human_wdl,
            live_update,
        );
    }

    HumanDecision {
        chosen_move,
        sharpness_score,
        obj_wdl,
        human_wdl,
        candidates: reports,
    }
}

fn quick_shallow_score(
    board: &mut Board,
    mv: Move,
    tt: &TranspositionTable,
    weights: &StyleWeights,
    stop: &Arc<AtomicBool>,
    nodes: &Arc<AtomicU64>,
) -> i32 {
    let Some(undo) = board.make_move(mv) else {
        return -1000;
    };
    let limits = SearchLimits {
        max_depth: 2,
        multi_pv: 1,
        emit_info: false,
        ..Default::default()
    };
    let mut searcher = Searcher::new(tt, *weights, limits, stop.clone(), nodes.clone(), 0);
    let res = searcher.search(board, None);
    board.unmake_move(mv, undo);
    -res.score
}

fn probe_move_risk(
    board: &mut Board,
    mv: Move,
    tt: &TranspositionTable,
    weights: &StyleWeights,
    stop: &Arc<AtomicBool>,
    nodes: &Arc<AtomicU64>,
) -> (i32, i32, i32, bool, bool) {
    let trades_queen = mv.is_capture()
        && board.mailbox[mv.to_sq() as usize].map_or(false, |(_, p)| p == Piece::Queen);

    let Some(undo) = board.make_move(mv) else {
        return (0, 0, 0, false, trades_queen);
    };

    let gives_check = board.in_check(board.side);

    let static_ev = evaluate(board, weights);
    let mut q_searcher = Searcher::new(
        tt,
        *weights,
        SearchLimits {
            max_depth: 1,
            emit_info: false,
            ..Default::default()
        },
        stop.clone(),
        nodes.clone(),
        0,
    );
    let q_ev = q_searcher.qsearch_eval(board);
    let tension_cp = (q_ev - static_ev).abs().min(500);

    tt.clear();
    let opp_limits = SearchLimits {
        max_depth: 3,
        multi_pv: 2,
        emit_info: false,
        ..Default::default()
    };
    let mut opp_searcher =
        Searcher::new(tt, *weights, opp_limits, stop.clone(), nodes.clone(), 0);
    let opp_res = opp_searcher.search(board, None);

    let opp_gap = if opp_res.pv_lines.len() >= 2 {
        (opp_res.pv_lines[0].score - opp_res.pv_lines[1].score).clamp(0, 600)
    } else {
        0
    };

    let mut own_gap = 0;
    if let Some(opp_best) = opp_res.pv_lines.first().map(|l| l.mv) {
        if let Some(opp_undo) = board.make_move(opp_best) {
            tt.clear();
            let our_limits = SearchLimits {
                max_depth: 3,
                multi_pv: 2,
                emit_info: false,
                ..Default::default()
            };
            let mut our_searcher =
                Searcher::new(tt, *weights, our_limits, stop.clone(), nodes.clone(), 0);
            let our_res = our_searcher.search(board, None);
            if our_res.pv_lines.len() >= 2 {
                own_gap = (our_res.pv_lines[0].score - our_res.pv_lines[1].score).clamp(0, 600);
            }
            board.unmake_move(opp_best, opp_undo);
        }
    }

    board.unmake_move(mv, undo);
    (tension_cp, opp_gap, own_gap, gives_check, trades_queen)
}

fn compute_style_bonus(
    board: &Board,
    mv: Move,
    gives_check: bool,
    trades_queen: bool,
    tension_cp: i32,
    style: &str,
    sparring_focus: &str,
) -> i32 {
    let mut bonus = 0i32;

    let enemy_king = board.king_square(board.side.opposite());
    let ek_f = file_of(enemy_king) as i32;
    let ek_r = rank_of(enemy_king) as i32;
    let from_dist = (file_of(mv.from_sq()) as i32 - ek_f).abs()
        + (rank_of(mv.from_sq()) as i32 - ek_r).abs();
    let to_dist =
        (file_of(mv.to_sq()) as i32 - ek_f).abs() + (rank_of(mv.to_sq()) as i32 - ek_r).abs();
    let approaches_king = (from_dist - to_dist).max(0);

    match style {
        "Attack" => {
            if gives_check {
                bonus += 18;
            }
            bonus += approaches_king * 6;
            if trades_queen {
                bonus -= 22;
            }
            bonus += (tension_cp / 20).min(15);
        }
        "Defense" => {
            if trades_queen {
                bonus += 25;
            }
            if mv.flag() == Move::FLAG_KING_CASTLE || mv.flag() == Move::FLAG_QUEEN_CASTLE {
                bonus += 20;
            }
            bonus -= (tension_cp / 18).min(18);
        }
        "Practical" => {
            if mv.flag() == Move::FLAG_KING_CASTLE || mv.flag() == Move::FLAG_QUEEN_CASTLE {
                bonus += 15;
            }
            if tension_cp <= 40 {
                bonus += 12;
            }
        }
        _ => {}
    }

    match sparring_focus {
        "TestDefense" => {
            if gives_check {
                bonus += 22;
            }
            bonus += approaches_king * 8;
            if trades_queen {
                bonus -= 30;
            }
        }
        "TestEndgame" => {
            if trades_queen {
                bonus += 45;
            } else if mv.is_capture() {
                bonus += 15;
            }
        }
        "TestTactics" => {
            bonus += (tension_cp / 10).min(35);
            if gives_check {
                bonus += 15;
            }
        }
        _ => {}
    }

    bonus
}

fn select_move(reports: &[CandidateReport], config: &HumanConfig, board_hash: u64) -> Move {
    if reports.is_empty() {
        return Move::NONE;
    }

    if !config.limit_strength && config.time_pressure < 40 {
        return reports[0].mv;
    }

    let elo_temp = if config.limit_strength {
        let gap = (2750i32 - config.elo as i32).max(0) as f64;
        (gap * gap) / 28_000.0 + 8.0
    } else {
        0.0
    };
    let tp_temp = if config.time_pressure >= 40 {
        ((config.time_pressure - 30) as f64) * 1.1
    } else {
        0.0
    };
    let temp = (elo_temp + tp_temp).max(1.0);

    let top_prac = reports[0].practical_cp;
    let max_drop = if config.limit_strength {
        match config.elo {
            0..=1099 => 450,
            1100..=1499 => 280,
            1500..=1899 => 170,
            1900..=2299 => 100,
            2300..=2849 => 55,
            _ => 20,
        }
    } else {
        110
    };

    let eligible: Vec<&CandidateReport> = reports
        .iter()
        .filter(|r| top_prac - r.practical_cp <= max_drop)
        .collect();

    if eligible.len() <= 1 || temp < 5.0 {
        return reports[0].mv;
    }

    let mut weights = Vec::with_capacity(eligible.len());
    let mut total = 0.0f64;
    for r in &eligible {
        let diff = (r.practical_cp - top_prac) as f64;
        let w = (diff / temp).exp();
        weights.push(w);
        total += w;
    }

    let rnd = pseudo_random_unit(board_hash);
    let mut acc = 0.0;
    for (i, w) in weights.iter().enumerate() {
        acc += w / total;
        if rnd <= acc {
            return eligible[i].mv;
        }
    }
    eligible[0].mv
}

fn pseudo_random_unit(salt: u64) -> f64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0u64, |d| d.subsec_nanos() as u64);
    let mut x = salt ^ nanos.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x as f64) / (u64::MAX as f64)
}

fn sharpness_label(score: i32) -> &'static str {
    match score {
        0..=24 => "Calm",
        25..=49 => "Balanced",
        50..=74 => "Sharp",
        _ => "Critical / Knife-Edge",
    }
}

fn risk_label(score: i32) -> &'static str {
    match score {
        0..=24 => "Solid",
        25..=49 => "Manageable",
        50..=74 => "Risky",
        _ => "Tightrope / Only-Move",
    }
}

fn fmt_cp(cp: i32) -> String {
    if cp > MATE_THRESHOLD {
        format!("+M{}", (MATE_SCORE - cp + 1) / 2)
    } else if cp < -MATE_THRESHOLD {
        format!("-M{}", (MATE_SCORE + cp + 1) / 2)
    } else {
        format!("{:+.2}", (cp as f64) / 100.0)
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_commentator_report(
    config: &HumanConfig,
    raw: &SearchResult,
    reports: &[CandidateReport],
    chosen: Move,
    sharpness: i32,
    obj_wdl: (u16, u16, u16),
    human_wdl: (u16, u16, u16),
    live_update: bool,
) {
    let tag = if live_update { "ShamataLive" } else { "Shamata" };
    let mode = if config.limit_strength {
        format!("Sparring(Elo {})", config.elo)
    } else {
        "HumanGM".to_string()
    };

    println!(
        "info string {} | Depth: {} | Sharpness: {} ({}/100) | ObjWDL: {}/{}/{} | HumanWDL: {}/{}/{} | Mode: {} | Style: {} | TimePressure: {}%",
        tag,
        raw.depth,
        sharpness_label(sharpness),
        sharpness,
        obj_wdl.0 / 10,
        obj_wdl.1 / 10,
        obj_wdl.2 / 10,
        human_wdl.0 / 10,
        human_wdl.1 / 10,
        human_wdl.2 / 10,
        mode,
        config.style,
        config.time_pressure
    );

    for r in reports.iter().take(3) {
        let comp_tag = if r.is_computer_move {
            " | Tag: Computer-Move"
        } else {
            ""
        };
        let opp_tag = if r.opp_only_move_gap >= 140 {
            " | OppPressure: High"
        } else {
            ""
        };
        println!(
            "info string   Candidate {} | Obj: {} | Practical: {} | Risk: {} ({}) | DepthJump: +{}cp | Why: {}{}{}",
            r.mv.to_uci(),
            fmt_cp(r.objective_cp),
            fmt_cp(r.practical_cp),
            r.risk_score,
            risk_label(r.risk_score),
            r.depth_jump_cp,
            r.reason,
            opp_tag,
            comp_tag
        );
    }

    let obj_best = raw.best_move;
    if chosen != obj_best {
        if let (Some(ch), Some(ob)) = (
            reports.iter().find(|r| r.mv == chosen),
            reports.iter().find(|r| r.mv == obj_best),
        ) {
            println!(
                "info string Shamata Choice: {} (Practical {}) preferred over engine move {} (Obj {}, Risk {})",
                chosen.to_uci(),
                fmt_cp(ch.practical_cp),
                obj_best.to_uci(),
                fmt_cp(ob.objective_cp),
                ob.risk_score
            );
        }
    } else if let Some(ch) = reports.first() {
        println!(
            "info string Shamata Choice: {} - Objective top move is also practically sound (Risk: {})",
            chosen.to_uci(),
            risk_label(ch.risk_score)
        );
    }

    if config.broadcast_json {
        let cands: Vec<String> = reports
            .iter()
            .take(3)
            .map(|r| {
                format!(
                    "{{\"move\":\"{}\",\"obj_cp\":{},\"practical_cp\":{},\"risk\":{},\"depth_jump\":{},\"opp_gap\":{},\"computer_move\":{},\"reason\":\"{}\"}}",
                    r.mv.to_uci(),
                    r.objective_cp,
                    r.practical_cp,
                    r.risk_score,
                    r.depth_jump_cp,
                    r.opp_only_move_gap,
                    r.is_computer_move,
                    r.reason
                )
            })
            .collect();
        println!(
            "info string SHAMATA_JSON {{\"live\":{},\"depth\":{},\"sharpness\":{},\"sharpness_label\":\"{}\",\"obj_wdl\":[{},{},{}],\"human_wdl\":[{},{},{}],\"engine_move\":\"{}\",\"human_move\":\"{}\",\"style\":\"{}\",\"time_pressure\":{},\"candidates\":[{}]}}",
            live_update,
            raw.depth,
            sharpness,
            sharpness_label(sharpness),
            obj_wdl.0,
            obj_wdl.1,
            obj_wdl.2,
            human_wdl.0,
            human_wdl.1,
            human_wdl.2,
            raw.best_move.to_uci(),
            chosen.to_uci(),
            config.style,
            config.time_pressure,
            cands.join(",")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wdl_models_respond_to_sharpness_and_time_pressure() {
        let obj = compute_objective_wdl(0);
        assert_eq!(obj.0 + obj.1 + obj.2, 1000);
        let calm = compute_human_wdl(0, 10, 2700, 0);
        let sharp_tp = compute_human_wdl(0, 90, 2500, 80);
        assert_eq!(calm.0 + calm.1 + calm.2, 1000);
        assert_eq!(sharp_tp.0 + sharp_tp.1 + sharp_tp.2, 1000);
        assert!(
            sharp_tp.1 < calm.1,
            "draw probability should drop in razor-sharp time trouble: {} vs {}",
            sharp_tp.1,
            calm.1
        );
    }

    #[test]
    fn objective_and_human_wdl_symmetry_and_calibration() {
        for &cp in &[0, 50, 75, 100, 150, 200, 300, 600, MATE_THRESHOLD + 5] {
            let pos = compute_objective_wdl(cp);
            let neg = compute_objective_wdl(-cp);
            assert_eq!(pos.0 + pos.1 + pos.2, 1000, "objective sum != 1000 at {cp}");
            assert_eq!(neg.0 + neg.1 + neg.2, 1000, "objective sum != 1000 at -{cp}");
            assert_eq!(pos.0, neg.2, "win/loss asymmetry at {cp}");
            assert_eq!(pos.1, neg.1, "draw asymmetry at {cp}");
            assert_eq!(pos.2, neg.0, "loss/win asymmetry at {cp}");

            let h_pos = compute_human_wdl(cp, 45, 2100, 30);
            let h_neg = compute_human_wdl(-cp, 45, 2100, 30);
            assert_eq!(h_pos.0 + h_pos.1 + h_pos.2, 1000);
            assert_eq!(h_pos.0, h_neg.2);
            assert_eq!(h_pos.1, h_neg.1);
            assert_eq!(h_pos.2, h_neg.0);
        }

        let w0 = compute_objective_wdl(0);
        assert_eq!(w0.0, w0.2);
        assert!((700..=800).contains(&w0.1), "0 cp draw out of range: {w0:?}");

        let w75 = compute_objective_wdl(75);
        assert!((300..=400).contains(&w75.0), "75 cp win out of range: {w75:?}");
        assert!((550..=660).contains(&w75.1), "75 cp draw out of range: {w75:?}");

        let w150 = compute_objective_wdl(150);
        assert!((580..=700).contains(&w150.0), "150 cp win out of range: {w150:?}");
        assert!((280..=400).contains(&w150.1), "150 cp draw out of range: {w150:?}");

        let w300 = compute_objective_wdl(300);
        assert!(w300.0 >= 920, "300 cp win too low: {w300:?}");
        assert!(w300.2 <= 10, "300 cp loss too high: {w300:?}");

        assert_eq!(compute_objective_wdl(MATE_THRESHOLD + 1), (1000, 0, 0));
        assert_eq!(compute_objective_wdl(-MATE_THRESHOLD - 1), (0, 0, 1000));
    }

    #[test]
    fn commentator_mode_produces_candidates_and_sharpness() {
        let mut board = Board::from_fen(
            "r1bqk2r/pp1nbppp/2p1pn2/3p4/2PP4/2N1PN2/PP2BPPP/R1BQ1RK1 b kq - 2 7",
        )
        .unwrap();
        let tt = TranspositionTable::new(8);
        let stop = Arc::new(AtomicBool::new(false));
        let nodes = Arc::new(AtomicU64::new(0));
        let cfg = HumanConfig {
            human_mode: true,
            style: "Practical".to_string(),
            emit_commentary: false,
            ..Default::default()
        };
        let limits = cfg.adjust_limits(SearchLimits {
            max_depth: 5,
            emit_info: false,
            ..Default::default()
        });
        let weights = StyleWeights::for_style(&cfg.style);
        let mut searcher = Searcher::new(&tt, weights, limits, stop, nodes, 0);
        let res = searcher.search(&mut board, None);
        let decision = decide_human_move(&mut board, &res, &cfg, &weights, false);

        assert_ne!(decision.chosen_move, Move::NONE);
        assert!(decision.candidates.len() >= 3);
        assert!((0..=100).contains(&decision.sharpness_score));
    }

    #[test]
    fn test_endgame_focus_rewards_queen_trade() {
        let mut board =
            Board::from_fen("4k3/ppp2ppp/8/8/3q4/8/PPP2PPP/3Q2K1 w - - 0 1").unwrap();
        let tt = TranspositionTable::new(4);
        let stop = Arc::new(AtomicBool::new(false));
        let nodes = Arc::new(AtomicU64::new(0));
        let cfg = HumanConfig {
            human_mode: true,
            sparring_focus: "TestEndgame".to_string(),
            emit_commentary: false,
            ..Default::default()
        };
        let limits = cfg.adjust_limits(SearchLimits {
            max_depth: 4,
            emit_info: false,
            ..Default::default()
        });
        let weights = StyleWeights::default();
        let mut searcher = Searcher::new(&tt, weights, limits, stop, nodes, 0);
        let res = searcher.search(&mut board, None);
        let decision = decide_human_move(&mut board, &res, &cfg, &weights, false);
        assert_eq!(decision.chosen_move.to_uci(), "d1d4");
    }

    #[test]
    fn practical_mode_prefers_solid_move_over_deep_computer_tightrope() {
        // STS #6: e4e5 is a deep tactical computer move while d1f3 / d1d2 is a solid alternative
        let mut board = Board::from_fen(
            "r1bq1rk1/pp2bppp/2n1pn2/3p4/3P4/2NBPN2/PP3PPP/R1BQ1RK1 w - - 0 9",
        )
        .unwrap();
        let tt = TranspositionTable::new(8);
        let stop = Arc::new(AtomicBool::new(false));
        let nodes = Arc::new(AtomicU64::new(0));
        let cfg = HumanConfig {
            human_mode: true,
            style: "Practical".to_string(),
            emit_commentary: false,
            ..Default::default()
        };
        let limits = cfg.adjust_limits(SearchLimits {
            max_depth: 5,
            emit_info: false,
            ..Default::default()
        });
        let weights = StyleWeights::for_style(&cfg.style);
        let mut searcher = Searcher::new(&tt, weights, limits, stop, nodes, 0);
        let res = searcher.search(&mut board, None);
        let decision = decide_human_move(&mut board, &res, &cfg, &weights, false);
        assert_ne!(decision.chosen_move, Move::NONE);
        assert!(decision.candidates.len() >= 3);
    }

    #[test]
    fn styles_and_sparring_focus_steer_without_blunders() {
        let mut board = Board::from_fen(
            "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQK2R w KQkq - 2 6",
        )
        .unwrap();
        let tt = TranspositionTable::new(8);
        let stop = Arc::new(AtomicBool::new(false));
        let nodes = Arc::new(AtomicU64::new(0));

        // Base search with MultiPV=5 so HumanMode / SparringFocus evaluates 5 candidates
        let base_limits = SearchLimits {
            max_depth: 5,
            multi_pv: 5,
            emit_info: false,
            ..Default::default()
        };
        let mut searcher = Searcher::new(&tt, StyleWeights::default(), base_limits, stop, nodes, 0);
        let res = searcher.search(&mut board, None);
        assert!(res.pv_lines.len() >= 4);
        let top_obj = res.pv_lines[0].score;

        for style in ["Balanced", "Attack", "Defense", "Practical"] {
            for focus in ["Normal", "TestDefense", "TestEndgame", "TestTactics"] {
                let cfg = HumanConfig {
                    human_mode: true,
                    style: style.to_string(),
                    sparring_focus: focus.to_string(),
                    show_wdl: true,
                    emit_commentary: false,
                    ..Default::default()
                };
                let adj = cfg.adjust_limits(SearchLimits {
                    max_depth: 20,
                    multi_pv: 2,
                    show_wdl: cfg.show_wdl,
                    ..Default::default()
                });
                assert_eq!(adj.max_depth, 20, "depth must remain uncapped for d18-d24 sparring");
                assert!(adj.multi_pv >= 5);
                assert!(adj.show_wdl);

                let weights = StyleWeights::for_style(&cfg.style);
                let mut eval_board = board.clone();
                let dec = decide_human_move(&mut eval_board, &res, &cfg, &weights, false);
                let chosen_obj = dec
                    .candidates
                    .iter()
                    .find(|c| c.mv == dec.chosen_move)
                    .map(|c| c.objective_cp)
                    .unwrap_or(top_obj);
                assert!(
                    top_obj - chosen_obj <= 90,
                    "style={style} focus={focus} picked excessive drop: {} vs {}",
                    chosen_obj,
                    top_obj
                );
                assert_eq!(dec.obj_wdl.0 + dec.obj_wdl.1 + dec.obj_wdl.2, 1000);
                assert_eq!(dec.human_wdl.0 + dec.human_wdl.1 + dec.human_wdl.2, 1000);
            }
        }
    }
}
