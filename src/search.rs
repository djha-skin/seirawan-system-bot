//! Iterative deepening negamax with the same move ordering and bounded quiescence as Python.
use crate::eval::{evaluate, insufficient, Mode, VALUES};
use cozy_chess::util::display_uci_move;
use cozy_chess::{Board, Color, Move, Piece};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
pub const MATE: i32 = 100000;
const CACHE_LIMIT: usize = 32768;
const Q_CAPTURE_PLIES: usize = 6;
const Q_HARD_PLIES: usize = 8;
#[derive(Clone, Copy, Debug)]
pub struct SearchResult {
    pub mv: Option<Move>,
    pub score: i32,
    pub depth: usize,
    pub nodes: u64,
    pub qnodes: u64,
}
#[derive(Clone, Copy, Debug)]
struct Stopped;
struct Candidate {
    mv: Move,
    child: Board,
    key: (bool, bool, bool, i32, i32, i32, u32),
    capture: bool,
}

#[inline]
fn capture_piece(b: &Board, m: Move) -> Option<Piece> {
    let c = b.side_to_move();
    let p = b.piece_on(m.from).unwrap();
    if b.colors(!c).has(m.to) {
        return b.piece_on(m.to);
    }
    if p == Piece::Pawn && m.from.file() != m.to.file() && !b.occupied().has(m.to) {
        return Some(Piece::Pawn);
    }
    None
}
pub fn legal_moves(b: &Board) -> Vec<Move> {
    let mut v = Vec::with_capacity(40);
    b.generate_moves(|ms| {
        v.extend(ms);
        false
    });
    v
}
#[inline]
pub fn uci_move(b: &Board, m: Move) -> String {
    display_uci_move(b, m).to_string()
}
// UCI lexical tie-breaker (file, rank, file, rank, promotion), matching Python.
#[inline]
fn move_lex_key(b: &Board, m: Move) -> u32 {
    let from = m.from;
    let mut to = m.to;
    if b.piece_on(from) == Some(Piece::King) && b.colors(b.side_to_move()).has(to) {
        to = cozy_chess::Square::index_const(
            (from.rank() as usize) * 8
                + if to.file() as usize > from.file() as usize {
                    6
                } else {
                    2
                },
        );
    }
    let promotion = match m.promotion {
        Some(Piece::Queen) => b'q',
        Some(Piece::Rook) => b'r',
        Some(Piece::Bishop) => b'b',
        Some(Piece::Knight) => b'n',
        _ => 0,
    } as u32;
    ((((from.file() as u32 * 8 + from.rank() as u32) * 64
        + to.file() as u32 * 8
        + to.rank() as u32)
        * 128)
        + promotion) as u32
}
fn repeated(b: &Board, hist: &[Board]) -> bool {
    if b.halfmove_clock() < 8 {
        return false;
    }
    let mut n = 0;
    for p in hist
        .iter()
        .rev()
        .take(b.halfmove_clock() as usize + 1)
        .step_by(2)
    {
        if p.hash_without_ep() == b.hash_without_ep() && p.same_position(b) {
            n += 1;
            if n >= 3 {
                return true;
            }
        }
    }
    false
}
fn terminal(b: &Board, hist: &[Board], ply: usize, has_moves: bool) -> Option<i32> {
    if !has_moves {
        return Some(if b.checkers().is_empty() {
            0
        } else {
            -MATE + ply as i32
        });
    }
    if insufficient(b) || b.halfmove_clock() >= 100 || repeated(b, hist) {
        return Some(0);
    }
    None
}
pub struct Search {
    mode: Mode,
    max_depth: usize,
    node_limit: Option<u64>,
    deadline: Option<Instant>,
    stop: Arc<AtomicBool>,
    quiescence: bool,
    cache: bool,
    pub nodes: u64,
    pub qnodes: u64,
    eval_cache: HashMap<[u64; 9], i32>,
    preferred: HashMap<u64, Move>,
    killers: Vec<[Option<Move>; 2]>,
    history: HashMap<(Color, Move), i32>,
}
impl Search {
    pub fn new(
        mode: Mode,
        max_depth: usize,
        nodes: Option<u64>,
        seconds: Option<Duration>,
        stop: Arc<AtomicBool>,
        quiescence: bool,
        cache: bool,
    ) -> Self {
        Self {
            mode,
            max_depth,
            node_limit: nodes,
            deadline: seconds.map(|s| Instant::now() + s),
            stop,
            quiescence,
            cache,
            nodes: 0,
            qnodes: 0,
            eval_cache: HashMap::new(),
            preferred: HashMap::new(),
            killers: vec![[None; 2]; 64],
            history: HashMap::new(),
        }
    }
    fn tick(&mut self) -> Result<(), Stopped> {
        if self.stop.load(Ordering::Relaxed)
            || self.node_limit.is_some_and(|n| self.nodes >= n)
            || self.deadline.is_some_and(|d| Instant::now() >= d)
        {
            return Err(Stopped);
        }
        self.nodes += 1;
        Ok(())
    }
    fn static_score(&mut self, b: &Board) -> i32 {
        if !self.cache {
            return evaluate(b, self.mode);
        }
        let key = [
            b.pieces(Piece::Pawn).0,
            b.pieces(Piece::Knight).0,
            b.pieces(Piece::Bishop).0,
            b.pieces(Piece::Rook).0,
            b.pieces(Piece::Queen).0,
            b.pieces(Piece::King).0,
            b.colors(Color::White).0,
            b.colors(Color::Black).0,
            b.side_to_move() as u64,
        ];
        if let Some(&v) = self.eval_cache.get(&key) {
            return v;
        }
        let v = evaluate(b, self.mode);
        if self.eval_cache.len() < CACHE_LIMIT {
            self.eval_cache.insert(key, v);
        }
        v
    }
    fn ordered(
        &self,
        b: &Board,
        prefer: Option<Move>,
        ply: usize,
        tactical_only: bool,
    ) -> Vec<Candidate> {
        let mut v = Vec::with_capacity(if tactical_only { 12 } else { 40 });
        let color = b.side_to_move();
        let checked = !b.checkers().is_empty();
        let killers = if self.cache {
            self.killers.get(ply).copied().unwrap_or([None; 2])
        } else {
            [None; 2]
        };
        b.generate_moves(|ms| {
            for mv in ms {
                let victim = capture_piece(b, mv);
                let capture = victim.is_some();
                let promotion = mv.promotion.is_some();
                if tactical_only && !checked && !capture && !promotion {
                    continue;
                }
                let mut child = b.clone();
                child.play_unchecked(mv);
                let checking = !child.checkers().is_empty();
                let tactical = checking || capture || promotion;
                let val = victim
                    .map(|p| {
                        10 * VALUES[p as usize] - VALUES[b.piece_on(mv.from).unwrap() as usize]
                    })
                    .unwrap_or(0)
                    + mv.promotion.map(|p| VALUES[p as usize]).unwrap_or(0);
                let killer = if tactical {
                    0
                } else if killers[0] == Some(mv) {
                    2
                } else if killers[1] == Some(mv) {
                    1
                } else {
                    0
                };
                let history = if self.cache && !tactical {
                    *self.history.get(&(color, mv)).unwrap_or(&0)
                } else {
                    0
                };
                v.push(Candidate {
                    mv,
                    child,
                    key: (
                        prefer == Some(mv),
                        checking,
                        tactical,
                        val,
                        killer,
                        history,
                        move_lex_key(b, mv),
                    ),
                    capture,
                });
            }
            false
        });
        v.sort_unstable_by(|a, b| b.key.cmp(&a.key));
        v
    }
    fn remember_cutoff(&mut self, b: &Board, m: &Candidate, ply: usize, depth: usize) {
        if !self.cache || m.capture || m.mv.promotion.is_some() {
            return;
        }
        if let Some(ks) = self.killers.get_mut(ply) {
            if ks[0] != Some(m.mv) {
                ks[1] = ks[0];
                ks[0] = Some(m.mv);
            }
        }
        let h = self.history.entry((b.side_to_move(), m.mv)).or_default();
        *h = (*h + (depth * depth) as i32).min(1000000);
    }
    fn qsearch(
        &mut self,
        b: &Board,
        hist: &mut Vec<Board>,
        mut alpha: i32,
        beta: i32,
        ply: usize,
        qply: usize,
        counted: bool,
    ) -> Result<i32, Stopped> {
        if !counted {
            self.tick()?;
            if let Some(v) = terminal(b, hist, ply, b.generate_moves(|_| true)) {
                return Ok(v);
            }
        }
        self.qnodes += 1;
        let checked = !b.checkers().is_empty();
        if qply >= Q_HARD_PLIES {
            return Ok(self.static_score(b));
        }
        let mut best;
        if checked {
            best = -MATE;
        } else {
            best = self.static_score(b);
            if best >= beta || qply >= Q_CAPTURE_PLIES {
                return Ok(best);
            }
            alpha = alpha.max(best);
        }
        for m in self.ordered(b, None, ply, true) {
            hist.push(m.child.clone());
            let score = self.qsearch(&m.child, hist, -beta, -alpha, ply + 1, qply + 1, false);
            hist.pop();
            let score = -score?;
            best = best.max(score);
            alpha = alpha.max(score);
            if alpha >= beta {
                break;
            }
        }
        Ok(best)
    }
    fn negamax(
        &mut self,
        b: &Board,
        hist: &mut Vec<Board>,
        depth: usize,
        mut alpha: i32,
        beta: i32,
        ply: usize,
    ) -> Result<i32, Stopped> {
        self.tick()?;
        if depth == 0 {
            if let Some(v) = terminal(b, hist, ply, b.generate_moves(|_| true)) {
                return Ok(v);
            }
            return if self.quiescence {
                self.qsearch(b, hist, alpha, beta, ply, 0, true)
            } else {
                Ok(self.static_score(b))
            };
        }
        let key = b.hash();
        let pref = if self.cache {
            self.preferred.get(&key).copied()
        } else {
            None
        };
        let moves = self.ordered(b, pref, ply, false);
        if let Some(v) = terminal(b, hist, ply, !moves.is_empty()) {
            return Ok(v);
        }
        let mut best = -MATE;
        let mut best_move = None;
        for m in moves {
            hist.push(m.child.clone());
            let score = self.negamax(&m.child, hist, depth - 1, -beta, -alpha, ply + 1);
            hist.pop();
            let score = -score?;
            if best_move.is_none() || score > best {
                best = score;
                best_move = Some(m.mv);
            }
            alpha = alpha.max(score);
            if alpha >= beta {
                self.remember_cutoff(b, &m, ply, depth);
                break;
            }
        }
        if self.cache && (self.preferred.len() < CACHE_LIMIT || self.preferred.contains_key(&key)) {
            if let Some(m) = best_move {
                self.preferred.insert(key, m);
            }
        }
        Ok(best)
    }
    pub fn run<F: FnMut(SearchResult)>(
        &mut self,
        b: &Board,
        history: &[Board],
        mut info: F,
    ) -> SearchResult {
        let mut hist = history.to_vec();
        if hist.last() != Some(b) {
            hist.push(b.clone());
        }
        let first = self.ordered(b, None, 0, false);
        if first.is_empty() {
            return SearchResult {
                mv: None,
                score: if b.checkers().is_empty() { 0 } else { -MATE },
                depth: 0,
                nodes: 0,
                qnodes: 0,
            };
        }
        let mut result = SearchResult {
            mv: Some(first[0].mv),
            score: self.static_score(b),
            depth: 0,
            nodes: 0,
            qnodes: 0,
        };
        for depth in 1..=self.max_depth {
            let mut alpha = -MATE;
            let mut best = None;
            let mut interrupted = false;
            for m in self.ordered(b, result.mv, 0, false) {
                hist.push(m.child.clone());
                let score = self.negamax(&m.child, &mut hist, depth - 1, -MATE, -alpha, 1);
                hist.pop();
                let score = match score {
                    Ok(v) => -v,
                    Err(_) => {
                        interrupted = true;
                        break;
                    }
                };
                if best.is_none() || score > alpha {
                    alpha = score;
                    best = Some(m.mv);
                }
            }
            if interrupted {
                break;
            }
            result = SearchResult {
                mv: best,
                score: alpha,
                depth,
                nodes: self.nodes,
                qnodes: self.qnodes,
            };
            info(result);
            if alpha.abs() > MATE - 1000 {
                break;
            }
        }
        result.nodes = self.nodes;
        result.qnodes = self.qnodes;
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn search(b: &Board, depth: usize, nodes: Option<u64>, q: bool) -> SearchResult {
        Search::new(
            Mode::Material,
            depth,
            nodes,
            None,
            Arc::new(AtomicBool::new(false)),
            q,
            true,
        )
        .run(b, &[], |_| {})
    }
    #[test]
    fn pawn_recapture() {
        let b: Board = "6k1/8/2p5/3r4/4Q3/8/8/4K3 w - - 0 1".parse().unwrap();
        assert_eq!(uci_move(&b, search(&b, 1, None, false).mv.unwrap()), "e4d5");
        assert_ne!(uci_move(&b, search(&b, 1, None, true).mv.unwrap()), "e4d5");
    }
    #[test]
    fn node_limit() {
        let b = Board::default();
        let r = search(&b, 8, Some(25), true);
        assert!(r.nodes <= 25 && b.is_legal(r.mv.unwrap()));
    }
    #[test]
    fn mate() {
        let b: Board = "7k/5Q2/6K1/8/8/8/8/8 w - - 0 1".parse().unwrap();
        let r = search(&b, 3, None, true);
        let mut c = b.clone();
        c.play_unchecked(r.mv.unwrap());
        assert!(!c.generate_moves(|_| true) && !c.checkers().is_empty());
    }
    #[test]
    fn repetition() {
        let mut b = Board::default();
        let mut h = vec![b.clone()];
        for s in ["g1f3", "g8f6", "f3g1", "f6g8"].repeat(2) {
            let m = cozy_chess::util::parse_uci_move(&b, s).unwrap();
            b.play_unchecked(m);
            h.push(b.clone());
        }
        assert!(repeated(&b, &h));
    }
}
