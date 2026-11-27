use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use crate::game::{EMPTY, Move, Outcome, Position, other};

const WIN: i32 = 1_000_000;
const INF: i32 = 2 * WIN;

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn now_ms() -> f64;
}

fn clock_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    // SAFETY: the page and worker loaders always provide env.now_ms.
    unsafe {
        now_ms()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static STARTED: OnceLock<Instant> = OnceLock::new();
        STARTED.get_or_init(Instant::now).elapsed().as_secs_f64() * 1_000.0
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SearchConfig {
    pub node_budget: u32,
    pub max_depth: u8,
    pub root_band: i32,
    pub seed: u64,
    pub time_budget_ms: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SearchResult {
    pub selected: Option<Move>,
    pub score: i32,
    pub selected_score: i32,
    pub depth: u8,
    pub nodes: u32,
}

type Edge = (u8, u8);

fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn position_hash(pos: &Position, side: u8) -> u64 {
    pos.board()
        .iter()
        .enumerate()
        .filter(|&(_, &cell)| cell != EMPTY)
        .fold(mix(u64::from(side)), |hash, (i, &cell)| {
            hash ^ mix(4 * (i as u64 + 1) + u64::from(cell))
        })
}

fn weights(pos: &Position, side: u8, i: usize) -> i32 {
    let maps = &pos.spec().distance;
    let distance = i32::from(maps[usize::from(side - 1)][i]);
    let back = i32::from(maps[usize::from(other(side) - 1)][i]);
    // Squared distance brings the tail forward; the sum of distances to both
    // tips penalizes pieces that stray into the unused arms.
    distance * 100 + distance * distance * 4 + (distance + back) * 3
}

fn evaluate(pos: &Position, side: u8) -> i32 {
    pos.board()
        .iter()
        .enumerate()
        .filter(|&(_, &cell)| cell != EMPTY)
        .map(|(i, &cell)| weights(pos, cell, i) * if cell == side { -1 } else { 1 })
        .sum()
}

fn terminal_score(outcome: Outcome, side: u8, ply: u8) -> Option<i32> {
    match outcome {
        Outcome::Playing => None,
        Outcome::Win(winner) | Outcome::Blocked(Some(winner)) => {
            let score = WIN - i32::from(ply);
            Some(if winner == side { score } else { -score })
        }
        Outcome::Blocked(None) | Outcome::Repetition => Some(0),
    }
}

struct Searcher {
    config: SearchConfig,
    start_ms: f64,
    nodes: u32,
    previous: HashMap<u64, usize>,
    path: Vec<u64>,
    best: HashMap<u64, Edge>,
}

impl Searcher {
    fn repetitions(&self, hash: u64) -> u8 {
        let count = 1
            + self.previous.get(&hash).copied().unwrap_or(0)
            + self.path.iter().filter(|&&h| h == hash).count();
        count.min(3) as u8
    }

    fn negamax(
        &mut self,
        pos: &Position,
        side: u8,
        depth: u8,
        ply: u8,
        window: (i32, i32),
    ) -> Option<i32> {
        if self.nodes >= self.config.node_budget
            || (self.nodes & 127 == 0
                && self.config.time_budget_ms > 0.0
                && clock_ms() - self.start_ms >= self.config.time_budget_ms)
        {
            return None;
        }
        self.nodes += 1;
        let hash = position_hash(pos, side);
        if let Some(score) = terminal_score(pos.outcome(side, self.repetitions(hash)), side, ply) {
            return Some(score);
        }
        if depth == 0 {
            return Some(evaluate(pos, side));
        }

        let mut moves = pos.destinations(side);
        let preferred = self.best.get(&hash).copied();
        moves.sort_unstable_by_key(|&(from, to)| {
            (
                preferred != Some((from, to)),
                weights(pos, side, to as usize) - weights(pos, side, from as usize),
                from,
                to,
            )
        });
        let (mut alpha, beta) = window;
        let mut best_score = -INF;
        let mut best_move = moves[0];
        self.path.push(hash);
        for (from, to) in moves {
            let result = self.negamax(
                &pos.apply_legal(from, to),
                other(side),
                depth - 1,
                ply + 1,
                (-beta, -alpha),
            );
            let Some(score) = result.map(|n| -n) else {
                self.path.pop();
                return None;
            };
            if score > best_score {
                best_score = score;
                best_move = (from, to);
            }
            alpha = alpha.max(score);
            if alpha >= beta {
                break;
            }
        }
        self.path.pop();
        // Repetition scores depend on the path, so cache ordering, not scores.
        self.best.insert(hash, best_move);
        Some(best_score)
    }
}

pub(crate) fn search(
    pos: Position,
    side: u8,
    history: &[(Position, u8)],
    config: SearchConfig,
) -> SearchResult {
    let mut searcher = Searcher {
        config,
        start_ms: clock_ms(),
        nodes: 0,
        previous: HashMap::new(),
        path: Vec::new(),
        best: HashMap::new(),
    };
    for (past, turn) in history {
        *searcher
            .previous
            .entry(position_hash(past, *turn))
            .or_default() += 1;
    }
    let root = position_hash(&pos, side);
    if let Some(score) = terminal_score(pos.outcome(side, searcher.repetitions(root)), side, 0) {
        return SearchResult {
            selected: None,
            score,
            selected_score: score,
            depth: 0,
            nodes: 0,
        };
    }
    searcher.path.push(root);
    let legal = pos.legal_moves(side);
    let next_side = other(side);
    let mut scored: Vec<_> = legal
        .iter()
        .enumerate()
        .map(|(i, mv)| {
            let next = pos.apply_legal(mv.from, mv.to);
            let outcome = next.outcome(
                next_side,
                searcher.repetitions(position_hash(&next, next_side)),
            );
            (
                i,
                terminal_score(outcome, side, 1).unwrap_or_else(|| evaluate(&next, side)),
            )
        })
        .collect();
    scored.sort_by_key(|&(_, score)| -score);
    let mut depth = 1;
    let band = config.root_band.clamp(0, 1_000);
    for limit in 2..=config.max_depth.min(16) {
        if scored[0].1 >= WIN - 16 {
            break;
        }
        let mut scores = Vec::with_capacity(scored.len());
        let mut best = -INF;
        for &(i, _) in &scored {
            let mv = &legal[i];
            let next = pos.apply_legal(mv.from, mv.to);
            // A fail-low outside the selection band can't be chosen. Every
            // candidate inside it receives an exact score.
            let floor = (best - band - 1).max(-INF);
            let Some(value) = searcher.negamax(&next, next_side, limit - 1, 1, (-INF, -floor))
            else {
                break;
            };
            let value = -value;
            best = best.max(value);
            scores.push((i, value));
        }
        if scores.len() != scored.len() {
            break;
        }
        scores.sort_by_key(|&(_, score)| -score);
        scored = scores;
        depth = limit;
    }
    let score = scored[0].1;
    let cutoff = if score.abs() >= WIN - 16 {
        score
    } else {
        score - band
    };
    let candidates = scored.partition_point(|&(_, value)| value >= cutoff);
    let (i, selected_score) = scored[(mix(config.seed ^ root) % candidates as u64) as usize];
    SearchResult {
        selected: Some(legal[i].clone()),
        score,
        selected_score,
        depth,
        nodes: searcher.nodes,
    }
}
