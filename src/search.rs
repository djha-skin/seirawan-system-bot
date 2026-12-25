//! Iterative deepening negamax with the same move ordering and bounded quiescence as Python.
use crate::clock::{AdaptivePlan, MoveStability, TimeTarget, SEARCH_RESERVE_MS};
use crate::eval::{evaluate, insufficient, Mode, PawnCache, VALUES};
use crate::tt::{Bound, Entry, Key, Table};
use cozy_chess::util::display_uci_move;
use cozy_chess::{Board, Color, Move, Piece};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
    thread,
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
    shared_nodes: Option<Arc<AtomicU64>>,
    threads: usize,
    deadline: Option<Instant>,
    adaptive_time: Option<(Instant, MoveStability<Move>)>,
    stop: Arc<AtomicBool>,
    quiescence: bool,
    cache: bool,
    pvs: bool,
    pub nodes: u64,
    pub qnodes: u64,
    pub tt_hits: u64,
    pub tt_cutoffs: u64,
    pub tt_prior_hits: u64,
    pub tt_prior_cutoffs: u64,
    table: Option<Arc<Table>>,
    generation: u32,
    seed: Option<SearchResult>,
    eval_cache: HashMap<[u64; 9], i32>,
    pawn_cache: PawnCache,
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
            shared_nodes: None,
            threads: 1,
            deadline: seconds.map(|s| Instant::now() + s),
            adaptive_time: None,
            stop,
            quiescence,
            cache,
            pvs: true,
            nodes: 0,
            qnodes: 0,
            tt_hits: 0,
            tt_cutoffs: 0,
            tt_prior_hits: 0,
            tt_prior_cutoffs: 0,
            table: None,
            generation: 0,
            seed: None,
            eval_cache: HashMap::new(),
            pawn_cache: PawnCache::default(),
            preferred: HashMap::new(),
            killers: vec![[None; 2]; 64],
            history: HashMap::new(),
        }
    }
    /// Total search workers, including the calling search thread.
    pub fn with_threads(mut self, threads: usize) -> Self {
        self.threads = threads.clamp(1, 64);
        self
    }
    pub fn with_table(mut self, table: Option<Arc<Table>>) -> Self {
        self.generation = table.as_ref().map_or(0, |t| t.next_generation());
        self.table = table;
        self
    }
    /// A completed result for this exact board/history, obtained during
    /// speculation. The caller validates the board and history.
    pub fn with_seed(mut self, seed: Option<SearchResult>) -> Self {
        self.seed = seed;
        self
    }
    /// Only real clock-managed moves use this controller. All deadlines are
    /// absolute from the beginning of our turn, never the speculative start.
    pub fn with_adaptive_time(mut self, start: Instant, plan: AdaptivePlan) -> Self {
        self.deadline =
            Some(start + Duration::from_millis(plan.soft_ms.saturating_sub(SEARCH_RESERVE_MS)));
        self.adaptive_time = Some((start, MoveStability::new(plan)));
        self
    }
    pub fn adaptive_target(&self) -> Option<TimeTarget> {
        self.adaptive_time
            .as_ref()
            .map(|(_, policy)| policy.target())
    }
    fn observe_iteration(&mut self, result: SearchResult) {
        if let (Some((start, policy)), Some(mv)) = (self.adaptive_time.as_mut(), result.mv) {
            let target = policy.observe(result.depth, mv, result.score);
            self.deadline =
                Some(*start + Duration::from_millis(target.ms.saturating_sub(SEARCH_RESERVE_MS)));
        }
    }
    /// Rank the opponent's legal replies with a full window, not fail-low
    /// alpha-beta bounds from ordinary root selection. Budgeted by stop.
    pub fn rank_replies(&mut self, b: &Board, history: &[Board], depth: usize) -> Vec<Move> {
        let mut hist = history.to_vec();
        if hist.last() != Some(b) {
            hist.push(b.clone());
        }
        let moves = self.ordered(b, self.root_hint(b, &hist), 0, false);
        let mut scored = Vec::with_capacity(moves.len());
        for (i, m) in moves.iter().enumerate() {
            hist.push(m.child.clone());
            let score = self.negamax(&m.child, &mut hist, depth.saturating_sub(1), -MATE, MATE, 1);
            hist.pop();
            match score {
                Ok(v) => scored.push((i, -v)),
                Err(_) => break,
            }
        }
        scored.sort_by_key(|&(i, score)| (std::cmp::Reverse(score), i));
        let mut result: Vec<_> = scored.iter().map(|&(i, _)| moves[i].mv).collect();
        for m in moves {
            if !result.contains(&m.mv) {
                result.push(m.mv);
            }
        }
        result
    }
    fn root_hint(&self, b: &Board, hist: &[Board]) -> Option<Move> {
        self.table
            .as_ref()?
            .probe(Key::new(b, hist, self.mode, self.quiescence))?
            .mv
    }
    fn tick(&mut self) -> Result<(), Stopped> {
        if self.stop.load(Ordering::Relaxed)
            || (self.shared_nodes.is_none() && self.node_limit.is_some_and(|n| self.nodes >= n))
            || self.deadline.is_some_and(|d| Instant::now() >= d)
        {
            return Err(Stopped);
        }
        if let (Some(counter), Some(limit)) = (&self.shared_nodes, self.node_limit) {
            counter
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                    (n < limit).then(|| n + 1)
                })
                .map_err(|_| Stopped)?;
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
        let v = if self.mode == Mode::Seirawan {
            self.pawn_cache.evaluate(b)
        } else {
            evaluate(b, self.mode)
        };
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
        let tt_key = self
            .table
            .as_ref()
            .map(|_| Key::new(b, hist, self.mode, self.quiescence));
        let entry = tt_key.and_then(|k| self.table.as_ref()?.probe(k));
        if let Some(entry) = entry {
            self.tt_hits += 1;
            if entry.generation != self.generation {
                self.tt_prior_hits += 1;
            }
            if let Some(score) = entry.cutoff(tt_key.unwrap(), depth, alpha, beta, ply) {
                self.tt_cutoffs += 1;
                if entry.generation != self.generation {
                    self.tt_prior_cutoffs += 1;
                }
                return Ok(score);
            }
        }
        let original_alpha = alpha;
        let pref = entry.and_then(|e| e.mv).or_else(|| {
            if self.cache {
                self.preferred.get(&key).copied()
            } else {
                None
            }
        });
        let moves = self.ordered(b, pref, ply, false);
        if let Some(v) = terminal(b, hist, ply, !moves.is_empty()) {
            return Ok(v);
        }
        let mut best = -MATE;
        let mut best_move = None;
        for (index, m) in moves.into_iter().enumerate() {
            hist.push(m.child.clone());
            // Principal variation search: later moves only need to prove
            // they can improve alpha. Re-search any promising non-cutoff
            // result at the original full window to retain exact minimax.
            let score = if self.pvs && index > 0 && alpha + 1 < beta {
                match self.negamax(&m.child, hist, depth - 1, -alpha - 1, -alpha, ply + 1) {
                    Ok(v) if -v > alpha && -v < beta => {
                        self.negamax(&m.child, hist, depth - 1, -beta, -alpha, ply + 1)
                    }
                    result => result,
                }
            } else {
                self.negamax(&m.child, hist, depth - 1, -beta, -alpha, ply + 1)
            };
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
        if let (Some(table), Some(key)) = (&self.table, tt_key) {
            let bound = if best <= original_alpha {
                Bound::Upper
            } else if best >= beta {
                Bound::Lower
            } else {
                Bound::Exact
            };
            table.store(Entry::new(
                key,
                depth,
                bound,
                best,
                best_move,
                self.generation,
                ply,
            ));
        }
        Ok(best)
    }
    // Each worker keeps its evaluation cache and move-ordering heuristics
    // across iterative-deepening rounds. The optional transposition table
    // is shared through short, sharded locks; static and preferred caches stay private.
    fn root_jobs(
        &mut self,
        moves: &[Candidate],
        history: &[Board],
        depth: usize,
        next: &AtomicUsize,
        alpha: &AtomicI32,
    ) -> Result<Vec<(usize, i32)>, Stopped> {
        let mut hist = history.to_vec();
        let mut scores = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(m) = moves.get(i) else {
                return Ok(scores);
            };
            // Search one point below the shared best so a tied move is exact,
            // not merely an upper bound. Preserve root ordering on exact ties.
            let bound = (alpha.load(Ordering::Relaxed) - 1).max(-MATE);
            hist.push(m.child.clone());
            let score = self.negamax(&m.child, &mut hist, depth - 1, -MATE, -bound, 1);
            hist.pop();
            let score = -score?;
            alpha.fetch_max(score, Ordering::Relaxed);
            scores.push((i, score));
        }
    }
    fn run_parallel<F: FnMut(SearchResult)>(
        &mut self,
        b: &Board,
        history: &[Board],
        mut info: F,
    ) -> SearchResult {
        let mut hist = history.to_vec();
        if hist.last() != Some(b) {
            hist.push(b.clone());
        }
        let first = self.ordered(b, self.root_hint(b, &hist), 0, false);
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
        if let Some(seed) = self.seed.filter(|r| {
            r.depth > 0 && r.depth <= self.max_depth && r.mv.is_some_and(|m| b.is_legal(m))
        }) {
            result = SearchResult {
                nodes: 0,
                qnodes: 0,
                ..seed
            };
            self.observe_iteration(result);
            info(result);
        }
        let start_depth = result.depth + 1;
        self.shared_nodes = self.node_limit.map(|_| Arc::new(AtomicU64::new(0)));
        let mut workers: Vec<_> = (1..self.threads.min(first.len()))
            .map(|_| {
                let mut worker = Search::new(
                    self.mode,
                    self.max_depth,
                    self.node_limit,
                    None,
                    Arc::clone(&self.stop),
                    self.quiescence,
                    self.cache,
                );
                worker.pvs = self.pvs;
                worker.deadline = self.deadline;
                worker.shared_nodes = self.shared_nodes.clone();
                worker.table = self.table.clone();
                worker.generation = self.generation;
                worker
            })
            .collect();
        for depth in start_depth..=self.max_depth {
            // The adaptive deadline changes only between completed root
            // iterations. Child workers receive the same absolute deadline.
            for worker in &mut workers {
                worker.deadline = self.deadline;
            }
            let moves = self.ordered(b, result.mv, 0, false);
            // Young brothers wait: establish an exact PV score first.
            hist.push(moves[0].child.clone());
            let first_score = self.negamax(&moves[0].child, &mut hist, depth - 1, -MATE, MATE, 1);
            hist.pop();
            let Ok(first_score) = first_score else {
                break;
            };
            let first_score = -first_score;
            let next = AtomicUsize::new(1);
            let alpha = AtomicI32::new(first_score);
            let scores = thread::scope(|scope| {
                let mut jobs = Vec::new();
                for worker in &mut workers {
                    let (moves, hist, next, alpha) = (&moves, &hist, &next, &alpha);
                    jobs.push(
                        scope.spawn(move || worker.root_jobs(moves, hist, depth, next, alpha)),
                    );
                }
                let own = self.root_jobs(&moves, &hist, depth, &next, &alpha);
                let mut all = own;
                for job in jobs {
                    match (all.as_mut(), job.join().expect("root worker panicked")) {
                        (Ok(a), Ok(mut scores)) => a.append(&mut scores),
                        (_, Err(e)) => all = Err(e),
                        _ => {}
                    }
                }
                all
            });
            let Ok(scores) = scores else {
                break;
            };
            let mut best = (0, first_score);
            for (i, score) in scores {
                if score > best.1 || (score == best.1 && i < best.0) {
                    best = (i, score);
                }
            }
            result = SearchResult {
                mv: Some(moves[best.0].mv),
                score: best.1,
                depth,
                nodes: self.nodes + workers.iter().map(|w| w.nodes).sum::<u64>(),
                qnodes: self.qnodes + workers.iter().map(|w| w.qnodes).sum::<u64>(),
            };
            self.observe_iteration(result);
            info(result);
            if best.1.abs() > MATE - 1000 {
                break;
            }
        }
        self.nodes += workers.iter().map(|w| w.nodes).sum::<u64>();
        self.qnodes += workers.iter().map(|w| w.qnodes).sum::<u64>();
        self.tt_hits += workers.iter().map(|w| w.tt_hits).sum::<u64>();
        self.tt_cutoffs += workers.iter().map(|w| w.tt_cutoffs).sum::<u64>();
        self.tt_prior_hits += workers.iter().map(|w| w.tt_prior_hits).sum::<u64>();
        self.tt_prior_cutoffs += workers.iter().map(|w| w.tt_prior_cutoffs).sum::<u64>();
        result.nodes = self.nodes;
        result.qnodes = self.qnodes;
        result
    }
    pub fn run<F: FnMut(SearchResult)>(
        &mut self,
        b: &Board,
        history: &[Board],
        mut info: F,
    ) -> SearchResult {
        if self.threads > 1 {
            return self.run_parallel(b, history, info);
        }
        let mut hist = history.to_vec();
        if hist.last() != Some(b) {
            hist.push(b.clone());
        }
        let first = self.ordered(b, self.root_hint(b, &hist), 0, false);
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
        if let Some(seed) = self.seed.filter(|r| {
            r.depth > 0 && r.depth <= self.max_depth && r.mv.is_some_and(|m| b.is_legal(m))
        }) {
            result = SearchResult {
                nodes: 0,
                qnodes: 0,
                ..seed
            };
            self.observe_iteration(result);
            info(result);
        }
        let start_depth = result.depth + 1;
        for depth in start_depth..=self.max_depth {
            let mut alpha = -MATE;
            let mut best = None;
            let mut interrupted = false;
            for (index, m) in self.ordered(b, result.mv, 0, false).into_iter().enumerate() {
                hist.push(m.child.clone());
                let score = if self.pvs && index > 0 && alpha + 1 < MATE {
                    match self.negamax(&m.child, &mut hist, depth - 1, -alpha - 1, -alpha, 1) {
                        Ok(v) if -v > alpha && -v < MATE => {
                            self.negamax(&m.child, &mut hist, depth - 1, -MATE, -alpha, 1)
                        }
                        result => result,
                    }
                } else {
                    self.negamax(&m.child, &mut hist, depth - 1, -MATE, -alpha, 1)
                };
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
            self.observe_iteration(result);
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
    fn parallel_matches_serial() {
        let positions = [
            Board::default(),
            "6k1/8/2p5/3r4/4Q3/8/8/4K3 w - - 0 1".parse().unwrap(),
            "7k/5Q2/6K1/8/8/8/8/8 w - - 0 1".parse().unwrap(),
        ];
        for b in positions {
            let serial = search(&b, 4, None, true);
            for threads in [2, 3, 4] {
                let parallel = Search::new(
                    Mode::Material,
                    4,
                    None,
                    None,
                    Arc::new(AtomicBool::new(false)),
                    true,
                    true,
                )
                .with_threads(threads)
                .run(&b, &[], |_| {});
                assert_eq!(
                    (parallel.score, parallel.mv, parallel.depth),
                    (serial.score, serial.mv, serial.depth)
                );
            }
        }
    }
    #[test]
    fn parallel_respects_shared_node_limit_and_stop() {
        let b = Board::default();
        for threads in [2, 3, 4] {
            let stop = Arc::new(AtomicBool::new(false));
            let r = Search::new(
                Mode::Five,
                8,
                Some(1000),
                None,
                Arc::clone(&stop),
                true,
                true,
            )
            .with_threads(threads)
            .run(&b, &[], |_| {});
            assert_eq!(r.nodes, 1000);
            assert!(b.is_legal(r.mv.unwrap()));
            stop.store(true, Ordering::Relaxed);
            let r = Search::new(Mode::Five, 8, None, None, stop, true, true)
                .with_threads(threads)
                .run(&b, &[], |_| {});
            assert_eq!(r.nodes, 0);
            assert!(b.is_legal(r.mv.unwrap()));
        }
    }
    #[test]
    fn transposition_reuses_previous_search_and_preserves_scores() {
        let b = Board::default();
        let table = Arc::new(Table::new(4));
        let baseline = search(&b, 4, None, true);
        let mut first = Search::new(
            Mode::Material,
            4,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        )
        .with_table(Some(table.clone()));
        assert_eq!(first.run(&b, &[], |_| {}).score, baseline.score);
        let mut again = Search::new(
            Mode::Material,
            4,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        )
        .with_threads(3)
        .with_table(Some(table));
        let reused = again.run(&b, &[], |_| {});
        assert_eq!(reused.score, baseline.score);
        assert!(again.tt_prior_hits > 0);
        assert!(again.tt_cutoffs > 0);
        assert!(b.is_legal(reused.mv.unwrap()));
    }
    #[test]
    fn pvs_preserves_full_window_minimax() {
        let positions = [
            Board::default(),
            "6k1/8/2p5/3r4/4Q3/8/8/4K3 w - - 0 1".parse().unwrap(),
            "7k/5Q2/6K1/8/8/8/8/8 w - - 0 1".parse().unwrap(),
            "4k3/8/4p3/3pP3/3P4/2K5/8/8 w - - 0 1".parse().unwrap(),
            "r3k2r/ppp2ppp/1bn1bn2/3qp3/3P4/2N1BN2/PPP1BPPP/R2QK2R w KQkq - 0 1"
                .parse()
                .unwrap(),
        ];
        for b in positions {
            for threads in [1, 3] {
                let mut results = Vec::new();
                for pvs in [false, true] {
                    let mut search = Search::new(
                        Mode::Seirawan,
                        4,
                        None,
                        None,
                        Arc::new(AtomicBool::new(false)),
                        true,
                        true,
                    )
                    .with_threads(threads)
                    .with_table(Some(Arc::new(Table::new(4))));
                    search.pvs = pvs;
                    let r = search.run(&b, &[], |_| {});
                    assert!(b.is_legal(r.mv.unwrap()));
                    results.push((r.score, r.depth));
                }
                assert_eq!(results[0], results[1], "{b}");
            }
        }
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
