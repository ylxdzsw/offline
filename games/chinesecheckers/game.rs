use std::sync::OnceLock;

pub(crate) const EMPTY: u8 = 0;
pub(crate) const P1: u8 = 1;
pub(crate) const P2: u8 = 2;
pub(crate) const NONE: u8 = u8::MAX;
pub(crate) const MAX_BOARD: usize = 121;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BoardKind {
    Small,
    Standard,
}

impl BoardKind {
    pub(crate) fn from_str(name: &str) -> Result<Self, String> {
        match name {
            "small" => Ok(Self::Small),
            "standard" => Ok(Self::Standard),
            _ => Err(format!("unknown board size {name:?}")),
        }
    }

    pub(crate) fn from_len(len: usize) -> Result<Self, String> {
        match len {
            73 => Ok(Self::Small),
            121 => Ok(Self::Standard),
            _ => Err(format!("invalid board length {len}")),
        }
    }

    pub(crate) fn spec(self) -> &'static BoardSpec {
        static SMALL: OnceLock<BoardSpec> = OnceLock::new();
        static STANDARD: OnceLock<BoardSpec> = OnceLock::new();
        match self {
            Self::Small => SMALL.get_or_init(|| BoardSpec::new(3)),
            Self::Standard => STANDARD.get_or_init(|| BoardSpec::new(4)),
        }
    }
}

pub(crate) struct BoardSpec {
    pub rank: i8,
    pub points: Vec<[i8; 2]>,
    pub adj: Vec<[u8; 6]>,
    pub n_pieces: usize,
    pub distance: [[u8; MAX_BOARD]; 2],
}

impl BoardSpec {
    fn new(rank: i8) -> Self {
        // Doubled horizontal coordinates make each row integral. Number holes
        // from the bottom tip, left to right within each row, as in CC0.
        let points: Vec<_> = (0..=4 * rank)
            .flat_map(|y| {
                let row = y.min(4 * rank - y);
                let width = if row < rank {
                    row + 1
                } else {
                    4 * rank + 1 - row
                };
                (0..width).map(move |col| [2 * col + 1 - width, y])
            })
            .collect();
        let directions = [[-1, 1], [1, 1], [2, 0], [1, -1], [-1, -1], [-2, 0]];
        let adj: Vec<_> = points
            .iter()
            .map(|&[x, y]| {
                directions.map(|[dx, dy]| {
                    points
                        .iter()
                        .position(|&p| p == [x + dx, y + dy])
                        .map_or(NONE, |i| i as u8)
                })
            })
            .collect();
        let distance = [points.len() - 1, 0].map(|tip| {
            let mut dist = [NONE; MAX_BOARD];
            let mut queue = std::collections::VecDeque::from([tip]);
            dist[tip] = 0;
            while let Some(i) = queue.pop_front() {
                for j in adj[i].into_iter().filter(|&j| j != NONE).map(usize::from) {
                    if dist[j] == NONE {
                        dist[j] = dist[i] + 1;
                        queue.push_back(j);
                    }
                }
            }
            dist
        });
        Self {
            rank,
            points,
            adj,
            n_pieces: (rank * (rank + 1) / 2) as usize,
            distance,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Move {
    pub from: u8,
    pub to: u8,
    pub path: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Playing,
    Win(u8),
    Blocked(Option<u8>),
    Repetition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Position {
    pub kind: BoardKind,
    pub cells: [u8; MAX_BOARD],
}

impl Position {
    pub(crate) fn initial(kind: BoardKind) -> Self {
        let spec = kind.spec();
        let mut cells = [EMPTY; MAX_BOARD];
        cells[..spec.n_pieces].fill(P1);
        let end = spec.points.len();
        cells[end - spec.n_pieces..end].fill(P2);
        Self { kind, cells }
    }

    pub(crate) fn from_slice(slice: &[u8]) -> Result<Self, String> {
        let kind = BoardKind::from_len(slice.len())?;
        let spec = kind.spec();
        let mut cells = [EMPTY; MAX_BOARD];
        let mut p1_count = 0usize;
        let mut p2_count = 0usize;
        for (i, &cell) in slice.iter().enumerate() {
            match cell {
                EMPTY => {}
                P1 => p1_count += 1,
                P2 => p2_count += 1,
                _ => return Err(format!("invalid cell value {cell} at {i}")),
            }
            cells[i] = cell;
        }
        if p1_count != spec.n_pieces || p2_count != spec.n_pieces {
            return Err(format!(
                "expected {} pieces per side, got P1={p1_count} P2={p2_count}",
                spec.n_pieces
            ));
        }
        Ok(Self { kind, cells })
    }

    pub(crate) fn board(&self) -> &[u8] {
        &self.cells[..self.spec().points.len()]
    }

    pub(crate) fn spec(&self) -> &'static BoardSpec {
        self.kind.spec()
    }

    pub(crate) fn distance(&self, side: u8) -> u32 {
        let map = &self.spec().distance[usize::from(side - 1)];
        self.pieces(side).map(|i| u32::from(map[i as usize])).sum()
    }

    pub(crate) fn winner_by_goal(&self) -> Option<u8> {
        let size = self.spec().n_pieces;
        if self.board().iter().rev().take(size).all(|&cell| cell == P1) {
            Some(P1)
        } else if self.board()[..size].iter().all(|&cell| cell == P2) {
            Some(P2)
        } else {
            None
        }
    }

    fn pieces(&self, side: u8) -> impl Iterator<Item = u8> + '_ {
        self.board()
            .iter()
            .enumerate()
            .filter(move |&(_, &cell)| cell == side)
            .map(|(i, _)| i as u8)
    }

    fn adjacent_empty(&self, from: u8) -> impl Iterator<Item = u8> + '_ {
        self.spec().adj[from as usize]
            .into_iter()
            .filter(|&to| to != NONE && self.cells[to as usize] == EMPTY)
    }

    fn hops(&self, from: u8, origin: u8) -> impl Iterator<Item = u8> + '_ {
        let adj = &self.spec().adj;
        let occupied = move |i| i != origin && self.cells[i as usize] != EMPTY;
        adj[from as usize]
            .into_iter()
            .enumerate()
            .filter_map(move |(dir, mut to)| {
                let mut gap = 0;
                while to != NONE && !occupied(to) {
                    gap += 1;
                    to = adj[to as usize][dir];
                }
                if to == NONE {
                    return None;
                }
                for _ in 0..=gap {
                    to = adj[to as usize][dir];
                    if to == NONE || occupied(to) {
                        return None;
                    }
                }
                Some(to)
            })
    }

    // Search only hop edges here. An adjacent step is a different kind of turn;
    // it must not replace a waypoint in a longer hop path.
    fn hop_tree(&self, origin: u8) -> ([u8; MAX_BOARD], [u8; MAX_BOARD], usize) {
        let mut parent = [NONE; MAX_BOARD];
        let mut queue = [0; MAX_BOARD];
        parent[origin as usize] = origin;
        queue[0] = origin;
        let (mut head, mut tail) = (0, 1);
        while head < tail {
            let from = queue[head];
            head += 1;
            for to in self.hops(from, origin) {
                if parent[to as usize] == NONE {
                    parent[to as usize] = from;
                    queue[tail] = to;
                    tail += 1;
                }
            }
        }
        (parent, queue, tail)
    }

    pub(crate) fn has_move(&self, side: u8) -> bool {
        self.pieces(side).any(|from| {
            self.adjacent_empty(from).next().is_some() || self.hops(from, from).next().is_some()
        })
    }

    pub(crate) fn destinations(&self, side: u8) -> Vec<(u8, u8)> {
        let mut result = Vec::new();
        for from in self.pieces(side) {
            let (parent, queue, end) = self.hop_tree(from);
            result.extend(queue[1..end].iter().map(|&to| (from, to)));
            result.extend(
                self.adjacent_empty(from)
                    .filter(|&to| parent[to as usize] == NONE)
                    .map(|to| (from, to)),
            );
        }
        result
    }

    pub(crate) fn legal_moves(&self, side: u8) -> Vec<Move> {
        if self.winner_by_goal().is_some() {
            return Vec::new();
        }
        let mut moves = Vec::new();
        for from in self.pieces(side) {
            let (parent, queue, end) = self.hop_tree(from);
            let steps: Vec<_> = self.adjacent_empty(from).collect();
            for &to in &steps {
                moves.push(Move {
                    from,
                    to,
                    path: vec![to],
                });
            }
            for &to in &queue[1..end] {
                if steps.contains(&to) {
                    continue;
                }
                let mut path = vec![to];
                let mut prev = parent[to as usize];
                while prev != from {
                    path.push(prev);
                    prev = parent[prev as usize];
                }
                path.reverse();
                moves.push(Move { from, to, path });
            }
        }
        moves
    }

    pub(crate) fn apply_legal(&self, from: u8, to: u8) -> Self {
        let mut next = *self;
        let piece = next.cells[from as usize];
        next.cells[from as usize] = EMPTY;
        next.cells[to as usize] = piece;
        next
    }

    pub(crate) fn position_key(&self, side: u8) -> String {
        let mut key = String::with_capacity(self.board().len() + 2);
        key.push(if side == P1 { '1' } else { '2' });
        key.push(':');
        for &cell in self.board() {
            key.push(match cell {
                P1 => '1',
                P2 => '2',
                _ => '0',
            });
        }
        key
    }

    pub(crate) fn outcome(&self, turn: u8, repetitions: u8) -> Outcome {
        if let Some(winner) = self.winner_by_goal() {
            return Outcome::Win(winner);
        }
        if repetitions >= 3 {
            return Outcome::Repetition;
        }
        if !self.has_move(turn) {
            return Outcome::Blocked(match self.distance(P1).cmp(&self.distance(P2)) {
                std::cmp::Ordering::Less => Some(P1),
                std::cmp::Ordering::Greater => Some(P2),
                std::cmp::Ordering::Equal => None,
            });
        }
        Outcome::Playing
    }
}

pub(crate) fn other(side: u8) -> u8 {
    if side == P1 { P2 } else { P1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openings_match_cc0() {
        for (kind, size, count) in [(BoardKind::Small, 73, 10), (BoardKind::Standard, 121, 14)] {
            let pos = Position::initial(kind);
            assert_eq!(pos.board().len(), size);
            assert_eq!(pos.legal_moves(P1).len(), count);
            assert_eq!(pos.legal_moves(P2).len(), count);
        }
    }
}
