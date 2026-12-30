//! Iterative deepening negamax with the same move ordering and bounded quiescence as Python.
use crate::clock::{AdaptivePlan, MoveStability, TimeTarget, SEARCH_RESERVE_MS};
use crate::eval::{evaluate, insufficient, Mode, PawnCache, VALUES};
use crate::tt::{Bound, Entry, Key, Table};
use cozy_chess::util::display_uci_move;
#[cfg(any(feature = "staged-children-experiment", test))]
use cozy_chess::{
    get_bishop_moves, get_bishop_rays, get_king_moves, get_knight_moves, get_pawn_attacks,
    get_rook_moves, get_rook_rays,
};
use cozy_chess::{Board, Color, Move, Piece, Rank};
use std::{
    borrow::Cow,
    cell::Cell,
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
#[cfg(feature = "fast-eval-cache-experiment")]
const EVAL_MEMO_SIZE: usize = 1 << 15;
#[cfg(feature = "fast-eval-cache-experiment")]
#[cfg(not(feature = "profile-compact-memo"))]
const EVAL_KEY_WORDS: usize = 9;
#[cfg(feature = "profile-compact-memo")]
const EVAL_KEY_WORDS: usize = 5;
#[cfg(feature = "fast-eval-cache-experiment")]
#[derive(Copy, Clone)]
struct EvalMemoEntry {
    key: [u64; EVAL_KEY_WORDS],
    value: i32,
}
/// Three exact piece-type bitplanes, one white-occupancy plane and side.
/// Empty squares have code zero; the nonzero codes 1..6 are injective.
#[cfg(feature = "profile-compact-memo")]
#[inline]
fn compact_eval_key(b: &Board) -> [u64; 5] {
    let p = b.pieces(Piece::Pawn).0;
    let n = b.pieces(Piece::Knight).0;
    let bs = b.pieces(Piece::Bishop).0;
    let r = b.pieces(Piece::Rook).0;
    let q = b.pieces(Piece::Queen).0;
    let k = b.pieces(Piece::King).0;
    [
        p | bs | q,
        n | bs | k,
        r | q | k,
        b.colors(Color::White).0,
        b.side_to_move() as u64,
    ]
}

const Q_CAPTURE_PLIES: usize = 6;
const Q_HARD_PLIES: usize = 8;
// A selective root-only proof; no changes to the static evaluator or qsearch.
const ROOT_PROOF_MIN_DEPTH: usize = 3;
const ROOT_PROOF_MIN_SCORE: i32 = 150;
const ROOT_PROOF_PLIES: usize = 14;
const ROOT_PROOF_NODES: usize = 256;
const MAX_PV: usize = 24;
const ASPIRATION_HALF_WIDTH: i32 = 24;
/// Principal moves followed by the completed ordinary search. A short line
/// is possible after a terminal position or an exact TT hit with a missing
/// tail; never invent a move to fill the requested depth.
#[derive(Clone, Copy, Debug)]
pub struct PvLine {
    moves: [Option<Move>; MAX_PV],
    len: usize,
}
impl Default for PvLine {
    fn default() -> Self {
        Self {
            moves: [None; MAX_PV],
            len: 0,
        }
    }
}
impl PvLine {
    fn single(m: Move) -> Self {
        let mut line = Self::default();
        line.push(m);
        line
    }
    fn push(&mut self, mv: Move) {
        if self.len < MAX_PV {
            self.moves[self.len] = Some(mv);
            self.len += 1;
        }
    }
    fn prepend(&mut self, mv: Move, child: &Self) {
        let n = child.len.min(MAX_PV - 1);
        self.moves[0] = Some(mv);
        self.moves[1..1 + n].copy_from_slice(&child.moves[..n]);
        self.len = 1 + n;
    }
    pub fn iter(&self) -> impl Iterator<Item = Move> + '_ {
        self.moves[..self.len].iter().map(|m| m.expect("PV prefix"))
    }
    pub fn len(&self) -> usize {
        self.len
    }
}
#[derive(Clone, Copy, Debug)]
pub struct SearchResult {
    pub mv: Option<Move>,
    pub score: i32,
    pub depth: usize,
    pub nodes: u64,
    pub qnodes: u64,
    /// A forced check sequence proves only an upper bound of draw, not a draw guarantee.
    pub upper_bound: bool,
    pub pv: PvLine,
}
#[derive(Clone, Copy, Debug)]
struct Stopped;
// The same lexicographically ordered fields, optionally encoded in one
// word. History is nonnegative and capped at 1,000,000 by QuietHistory::add;
// legal capture/promotion ordering value is 0..9800, killers 0..2, UCI
// lex key < 2^19. The packed word preserves every tuple comparison.
#[cfg(not(feature = "profile-packed-order"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct OrderKey((bool, bool, bool, i32, i32, i32, u32));
#[cfg(feature = "profile-packed-order")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct OrderKey(u64);
impl OrderKey {
    #[inline]
    fn new(
        prefer: bool,
        checking: bool,
        tactical: bool,
        val: i32,
        killer: i32,
        history: i32,
        lex: u32,
    ) -> Self {
        #[cfg(feature = "profile-packed-order")]
        {
            debug_assert!((0..16384).contains(&val));
            debug_assert!((0..=2).contains(&killer));
            debug_assert!((0..=1000000).contains(&history));
            debug_assert!(lex < 1 << 19);
            Self(
                ((prefer as u64) << 57)
                    | ((checking as u64) << 56)
                    | ((tactical as u64) << 55)
                    | ((val as u64) << 41)
                    | ((killer as u64) << 39)
                    | ((history as u64) << 19)
                    | lex as u64,
            )
        }
        #[cfg(not(feature = "profile-packed-order"))]
        {
            Self((prefer, checking, tactical, val, killer, history, lex))
        }
    }
    #[inline]
    fn preferred(self) -> bool {
        #[cfg(feature = "profile-packed-order")]
        {
            self.0 & (1 << 57) != 0
        }
        #[cfg(not(feature = "profile-packed-order"))]
        {
            self.0 .0
        }
    }
    #[inline]
    fn checking(self) -> bool {
        #[cfg(feature = "profile-packed-order")]
        {
            self.0 & (1 << 56) != 0
        }
        #[cfg(not(feature = "profile-packed-order"))]
        {
            self.0 .1
        }
    }
    #[inline]
    fn tactical(self) -> bool {
        #[cfg(feature = "profile-packed-order")]
        {
            self.0 & (1 << 55) != 0
        }
        #[cfg(not(feature = "profile-packed-order"))]
        {
            self.0 .2
        }
    }
    #[inline]
    fn killer(self) -> i32 {
        #[cfg(feature = "profile-packed-order")]
        {
            ((self.0 >> 39) & 3) as i32
        }
        #[cfg(not(feature = "profile-packed-order"))]
        {
            self.0 .4
        }
    }
    #[inline]
    fn history(self) -> i32 {
        #[cfg(feature = "profile-packed-order")]
        {
            ((self.0 >> 19) & 0xfffff) as i32
        }
        #[cfg(not(feature = "profile-packed-order"))]
        {
            self.0 .5
        }
    }
}
struct Candidate {
    mv: Move,
    #[cfg(not(feature = "staged-children-experiment"))]
    child: Board,
    key: OrderKey,
    capture: bool,
}

// Preserve the total ordering key of v0.17. At interior nodes the
// preferred move and tactical moves precede every ordinary quiet move.
// Sort that prefix first, and only sort the remaining quiet suffix if
// it is actually reached. History/killers were snapshotted before search.
struct MovePicker {
    moves: std::vec::IntoIter<Candidate>,
    #[cfg(any(feature = "staged-picker-experiment", test))]
    prefix_remaining: usize,
    #[cfg(any(feature = "staged-picker-experiment", test))]
    quiet_pending: bool,
}
impl MovePicker {
    fn new(v: Vec<Candidate>) -> Self {
        #[cfg(feature = "staged-picker-experiment")]
        {
            Self::staged(v)
        }
        #[cfg(not(feature = "staged-picker-experiment"))]
        {
            let mut v = v;
            v.sort_unstable_by(|a, b| b.key.cmp(&a.key));
            Self {
                moves: v.into_iter(),
                #[cfg(test)]
                prefix_remaining: 0,
                #[cfg(test)]
                quiet_pending: false,
            }
        }
    }
    #[cfg(any(feature = "staged-picker-experiment", test))]
    fn staged(mut v: Vec<Candidate>) -> Self {
        let mut prefix = 0;
        for i in 0..v.len() {
            if v[i].key.preferred() || v[i].key.tactical() {
                v.swap(prefix, i);
                prefix += 1;
            }
        }
        v[..prefix].sort_unstable_by(|a, b| b.key.cmp(&a.key));
        let quiet_pending = prefix < v.len();
        Self {
            moves: v.into_iter(),
            prefix_remaining: prefix,
            quiet_pending,
        }
    }
    fn is_empty(&self) -> bool {
        self.moves.len() == 0
    }
    fn unsorted_quiets(&self) -> usize {
        #[cfg(any(feature = "staged-picker-experiment", test))]
        {
            if self.quiet_pending {
                self.moves.len().saturating_sub(self.prefix_remaining)
            } else {
                0
            }
        }
        #[cfg(not(any(feature = "staged-picker-experiment", test)))]
        {
            0
        }
    }
}
impl Iterator for MovePicker {
    type Item = Candidate;
    fn next(&mut self) -> Option<Candidate> {
        #[cfg(any(feature = "staged-picker-experiment", test))]
        {
            if self.prefix_remaining > 0 {
                self.prefix_remaining -= 1;
            } else if self.quiet_pending {
                self.moves
                    .as_mut_slice()
                    .sort_unstable_by(|a, b| b.key.cmp(&a.key));
                self.quiet_pending = false;
            }
        }
        self.moves.next()
    }
}
impl Candidate {
    #[inline]
    fn board<'a>(&'a self, parent: &Board) -> Cow<'a, Board> {
        #[cfg(not(feature = "staged-children-experiment"))]
        {
            let _ = parent;
            Cow::Borrowed(&self.child)
        }
        #[cfg(feature = "staged-children-experiment")]
        {
            let mut child = parent.clone();
            child.play_unchecked(self.mv);
            Cow::Owned(child)
        }
    }
}
// Check classification for an already legal move, using occupancy delta
// instead of fully making the move and updating the child state's caches.
// A position has no existing check on the opponent's king, so only direct
// checks and newly exposed sliding rays need to be considered. Special
// double-square occupancy changes (castle/en passant) fall back to Board.
#[cfg(any(feature = "staged-children-experiment", test))]
#[inline]
fn check_without_child(b: &Board, mv: Move) -> (bool, bool) {
    let side = b.side_to_move();
    let moving = b.piece_on(mv.from).expect("legal move");
    if (moving == Piece::King && b.colors(side).has(mv.to))
        || (moving == Piece::Pawn && mv.from.file() != mv.to.file() && !b.occupied().has(mv.to))
    {
        let mut child = b.clone();
        child.play_unchecked(mv);
        return (!child.checkers().is_empty(), true);
    }
    let piece = mv.promotion.unwrap_or(moving);
    let king = b.king(!side);
    if (piece == Piece::Pawn && get_pawn_attacks(mv.to, side).has(king))
        || (piece == Piece::Knight && get_knight_moves(mv.to).has(king))
        || (piece == Piece::King && get_king_moves(mv.to).has(king))
    {
        return (true, false);
    }
    let diag = get_bishop_rays(king);
    let orth = get_rook_rays(king);
    let direct_diag = matches!(piece, Piece::Bishop | Piece::Queen) && diag.has(mv.to);
    let direct_orth = matches!(piece, Piece::Rook | Piece::Queen) && orth.has(mv.to);
    if !(direct_diag || direct_orth || diag.has(mv.from) || orth.has(mv.from)) {
        return (false, false);
    }
    let occ = (b.occupied() & !mv.from.bitboard()) | mv.to.bitboard();
    let own = b.colors(side) & !mv.from.bitboard();
    let queens = b.pieces(Piece::Queen);
    if direct_diag || diag.has(mv.from) {
        let attacks = get_bishop_moves(king, occ);
        if (direct_diag && attacks.has(mv.to))
            || !(attacks & own & (b.pieces(Piece::Bishop) | queens)).is_empty()
        {
            return (true, false);
        }
    }
    if direct_orth || orth.has(mv.from) {
        let attacks = get_rook_moves(king, occ);
        if (direct_orth && attacks.has(mv.to))
            || !(attacks & own & (b.pieces(Piece::Rook) | queens)).is_empty()
        {
            return (true, false);
        }
    }
    (false, false)
}

#[cfg(feature = "profile-grouped-moves")]
struct MoveGeometry {
    side: Color,
    king: cozy_chess::Square,
    own: cozy_chess::BitBoard,
    enemy: cozy_chess::BitBoard,
    occupied: cozy_chess::BitBoard,
    diag: cozy_chess::BitBoard,
    orth: cozy_chess::BitBoard,
    bishops: cozy_chess::BitBoard,
    rooks: cozy_chess::BitBoard,
}
#[cfg(feature = "profile-grouped-moves")]
impl MoveGeometry {
    #[inline]
    fn new(b: &Board) -> Self {
        let side = b.side_to_move();
        let king = b.king(!side);
        let queens = b.pieces(Piece::Queen);
        Self {
            side,
            king,
            own: b.colors(side),
            enemy: b.colors(!side),
            occupied: b.occupied(),
            diag: get_bishop_rays(king),
            orth: get_rook_rays(king),
            bishops: b.pieces(Piece::Bishop) | queens,
            rooks: b.pieces(Piece::Rook) | queens,
        }
    }
    #[inline]
    fn capture(&self, b: &Board, mv: Move, moving: Piece) -> Option<Piece> {
        if self.enemy.has(mv.to) {
            return b.piece_on(mv.to);
        }
        if moving == Piece::Pawn && mv.from.file() != mv.to.file() && !self.occupied.has(mv.to) {
            return Some(Piece::Pawn);
        }
        None
    }
    #[inline]
    fn checking(
        &self,
        b: &Board,
        mv: Move,
        moving: Piece,
        from_diag: bool,
        from_orth: bool,
    ) -> (bool, bool) {
        if (moving == Piece::King && self.own.has(mv.to))
            || (moving == Piece::Pawn
                && mv.from.file() != mv.to.file()
                && !self.occupied.has(mv.to))
        {
            let mut child = b.clone();
            child.play_unchecked(mv);
            return (!child.checkers().is_empty(), true);
        }
        let piece = mv.promotion.unwrap_or(moving);
        if (piece == Piece::Pawn && get_pawn_attacks(mv.to, self.side).has(self.king))
            || (piece == Piece::Knight && get_knight_moves(mv.to).has(self.king))
            || (piece == Piece::King && get_king_moves(mv.to).has(self.king))
        {
            return (true, false);
        }
        let direct_diag = matches!(piece, Piece::Bishop | Piece::Queen) && self.diag.has(mv.to);
        let direct_orth = matches!(piece, Piece::Rook | Piece::Queen) && self.orth.has(mv.to);
        if !(direct_diag || direct_orth || from_diag || from_orth) {
            return (false, false);
        }
        let occ = (self.occupied & !mv.from.bitboard()) | mv.to.bitboard();
        let own = self.own & !mv.from.bitboard();
        if direct_diag || from_diag {
            let attacks = get_bishop_moves(self.king, occ);
            if (direct_diag && attacks.has(mv.to)) || !(attacks & own & self.bishops).is_empty() {
                return (true, false);
            }
        }
        if direct_orth || from_orth {
            let attacks = get_rook_moves(self.king, occ);
            if (direct_orth && attacks.has(mv.to)) || !(attacks & own & self.rooks).is_empty() {
                return (true, false);
            }
        }
        (false, false)
    }
}
// Intersect grouped legal destinations before expanding them into individual
// moves. Captures and quiet promotions remain; EP and check evasions are
// handled explicitly. No rule, ordering key, or terminal test is changed.
#[cfg(any(feature = "masked-qsearch-experiment", test))]
#[inline]
fn tactical_group(
    mut moves: cozy_chess::PieceMoves,
    enemy: cozy_chess::BitBoard,
    pawn_extra: cozy_chess::BitBoard,
) -> cozy_chess::PieceMoves {
    moves.to &= if moves.piece == Piece::Pawn {
        enemy | pawn_extra
    } else {
        enemy
    };
    moves
}
#[cfg(any(feature = "masked-qsearch-experiment", test))]
#[inline]
fn tactical_masks(b: &Board) -> (cozy_chess::BitBoard, cozy_chess::BitBoard) {
    let side = b.side_to_move();
    let (promotion, ep_rank) = if side == Color::White {
        (Rank::Eighth, Rank::Sixth)
    } else {
        (Rank::First, Rank::Third)
    };
    let pawn_extra = promotion.bitboard()
        | b.en_passant()
            .map(|file| file.bitboard() & ep_rank.bitboard())
            .unwrap_or(cozy_chess::BitBoard::EMPTY);
    (b.colors(!side), pawn_extra)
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
    move_lex_key_known(
        m,
        b.piece_on(m.from).expect("legal move"),
        b.colors(b.side_to_move()),
    )
}
#[inline]
fn move_lex_key_known(m: Move, moving: Piece, own: cozy_chess::BitBoard) -> u32 {
    let from = m.from;
    let mut to = m.to;
    if moving == Piece::King && own.has(to) {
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
    // An endgame theorem is a game-theoretic verdict, not a rule
    // declaring actual game termination or a change to material values.
    #[cfg(any(feature = "minor-fortress-experiment", feature = "kpk-draw-experiment"))]
    if crate::endgame::EndgameContext::new(b)
        .proved_draw()
        .is_some()
    {
        return Some(0);
    }
    None
}
// Nonpromotion quiet actions are fully identified by side, from, to.
// A dense 2×64×64 i32 table (32 KiB) avoids hashing on each move score.
struct QuietHistory {
    #[cfg(feature = "dense-history-experiment")]
    scores: Vec<i32>,
    #[cfg(not(feature = "dense-history-experiment"))]
    scores: HashMap<(Color, Move), i32>,
}
impl Default for QuietHistory {
    fn default() -> Self {
        Self {
            #[cfg(feature = "dense-history-experiment")]
            scores: vec![0; 2 * 64 * 64],
            #[cfg(not(feature = "dense-history-experiment"))]
            scores: HashMap::new(),
        }
    }
}
impl QuietHistory {
    #[cfg(any(test, feature = "dense-history-experiment"))]
    #[inline]
    fn index(c: Color, m: Move) -> usize {
        (c as usize * 64 + m.from as usize) * 64 + m.to as usize
    }
    #[inline]
    fn get(&self, c: Color, m: Move) -> i32 {
        debug_assert!(m.promotion.is_none());
        #[cfg(feature = "dense-history-experiment")]
        {
            self.scores[Self::index(c, m)]
        }
        #[cfg(not(feature = "dense-history-experiment"))]
        {
            *self.scores.get(&(c, m)).unwrap_or(&0)
        }
    }
    #[inline]
    fn add(&mut self, c: Color, m: Move, delta: i32) {
        debug_assert!(m.promotion.is_none());
        #[cfg(feature = "dense-history-experiment")]
        let h = &mut self.scores[Self::index(c, m)];
        #[cfg(not(feature = "dense-history-experiment"))]
        let h = self.scores.entry((c, m)).or_default();
        *h = (*h + delta).min(1000000);
    }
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
    lazy_preferred: bool,
    lmr: bool,
    aspiration: bool,
    null_pruning: bool,
    in_null_probe: bool,
    pub null_tries: u64,
    pub null_cutoffs: u64,
    futility: bool,
    pub futility_skipped: u64,
    reverse_futility: bool,
    pub reverse_futility_cutoffs: u64,
    pub candidates_generated: Cell<u64>,
    pub children_built: Cell<u64>,
    pub check_fallbacks: Cell<u64>,
    pub aspiration_tries: u64,
    pub aspiration_low: u64,
    pub aspiration_high: u64,
    pub lmr_double: u64,
    pub lmr_tried: u64,
    pub lmr_researched: u64,
    pub lazy_preferred_tried: u64,
    pub lazy_preferred_cutoffs: u64,
    pub nodes: u64,
    pub qnodes: u64,
    pub tt_hits: u64,
    pub tt_cutoffs: u64,
    pub tt_prior_hits: u64,
    pub tt_prior_cutoffs: u64,
    table: Option<Arc<Table>>,
    generation: u32,
    seed: Option<SearchResult>,
    #[cfg(not(feature = "fast-eval-cache-experiment"))]
    eval_cache: HashMap<[u64; 9], i32>,
    #[cfg(feature = "fast-eval-cache-experiment")]
    eval_memo: Vec<Option<EvalMemoEntry>>,
    pub picker_quiets_staged: u64,
    pub picker_quiets_unsorted: u64,
    pub eval_hits: u64,
    pub eval_misses: u64,
    pawn_cache: PawnCache,
    preferred: HashMap<u64, Move>,
    killers: Vec<[Option<Move>; 2]>,
    history: QuietHistory,
    root_proofs: HashMap<Move, bool>,
    pv_lines: [PvLine; MAX_PV + 1],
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
            lazy_preferred: true,
            lmr: cfg!(feature = "lmr-experiment"),
            aspiration: cfg!(feature = "aspiration-experiment"),
            null_pruning: cfg!(feature = "null-pruning"),
            in_null_probe: false,
            null_tries: 0,
            null_cutoffs: 0,
            futility: cfg!(feature = "futility-pruning"),
            futility_skipped: 0,
            reverse_futility: cfg!(feature = "reverse-futility-experiment"),
            reverse_futility_cutoffs: 0,
            candidates_generated: Cell::new(0),
            children_built: Cell::new(0),
            check_fallbacks: Cell::new(0),
            aspiration_tries: 0,
            aspiration_low: 0,
            aspiration_high: 0,
            lmr_double: 0,
            lmr_tried: 0,
            lmr_researched: 0,
            lazy_preferred_tried: 0,
            lazy_preferred_cutoffs: 0,
            nodes: 0,
            qnodes: 0,
            tt_hits: 0,
            tt_cutoffs: 0,
            tt_prior_hits: 0,
            tt_prior_cutoffs: 0,
            table: None,
            generation: 0,
            seed: None,
            #[cfg(not(feature = "fast-eval-cache-experiment"))]
            eval_cache: HashMap::new(),
            #[cfg(feature = "fast-eval-cache-experiment")]
            eval_memo: Vec::new(),
            picker_quiets_staged: 0,
            picker_quiets_unsorted: 0,
            eval_hits: 0,
            eval_misses: 0,
            pawn_cache: PawnCache::default(),
            preferred: HashMap::new(),
            killers: vec![[None; 2]; 64],
            history: QuietHistory::default(),
            root_proofs: HashMap::new(),
            pv_lines: [PvLine::default(); MAX_PV + 1],
        }
    }
    /// Total search workers, including the calling search thread.
    pub fn with_threads(mut self, threads: usize) -> Self {
        self.threads = threads.clamp(1, 64);
        self
    }
    /// Search-policy options do not change the static evaluation. Reset any
    /// shared TT when changing policy between games or analysis sessions.
    pub fn with_search_options(mut self, lmr: bool, aspiration: bool) -> Self {
        self.lmr = lmr;
        self.aspiration = aspiration;
        self
    }
    pub fn with_pruning_options(mut self, null_pruning: bool, futility: bool) -> Self {
        self.null_pruning = null_pruning;
        self.futility = futility;
        self
    }
    pub fn with_reverse_futility(mut self, enabled: bool) -> Self {
        self.reverse_futility = enabled;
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
            let child = self.materialize(&m, b);
            hist.push(child.as_ref().clone());
            let score = self.negamax(
                child.as_ref(),
                &mut hist,
                depth.saturating_sub(1),
                -MATE,
                MATE,
                1,
            );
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
    /// In a proven draw, the superior side still has practical reason to
    /// retain its material. The defender should choose a known safe move.
    /// Only tie-ordering among root candidates changes.
    fn fortress_root_order(&self, b: &Board, moves: Vec<Candidate>) -> Vec<Candidate> {
        #[cfg(any(feature = "minor-fortress-experiment", feature = "kpk-draw-experiment"))]
        {
            let ctx = crate::endgame::EndgameContext::new(b);
            if ctx.proved_draw().is_some() {
                let mut moves = moves;
                moves.sort_by_cached_key(|m| std::cmp::Reverse(ctx.practical_root_rank(m.mv)));
                return moves;
            }
        }
        #[cfg(not(any(feature = "minor-fortress-experiment", feature = "kpk-draw-experiment")))]
        let _ = b;
        moves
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
        #[cfg(feature = "profile-compact-memo")]
        let key = compact_eval_key(b);
        #[cfg(not(feature = "profile-compact-memo"))]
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
        #[cfg(feature = "fast-eval-cache-experiment")]
        let slot = {
            if self.eval_memo.is_empty() {
                self.eval_memo.resize(EVAL_MEMO_SIZE, None);
            }
            let slot = b.hash() as usize & (EVAL_MEMO_SIZE - 1);
            #[cfg(feature = "profile-compact-memo")]
            let hit = self.eval_memo[slot]
                .as_ref()
                .filter(|e| e.key == key)
                .map(|e| e.value);
            #[cfg(not(feature = "profile-compact-memo"))]
            let hit = self.eval_memo[slot]
                .filter(|e| e.key == key)
                .map(|e| e.value);
            if let Some(value) = hit {
                self.eval_hits += 1;
                return value;
            }
            slot
        };
        #[cfg(not(feature = "fast-eval-cache-experiment"))]
        if let Some(&v) = self.eval_cache.get(&key) {
            self.eval_hits += 1;
            return v;
        }
        self.eval_misses += 1;
        let v = if self.mode == Mode::Seirawan {
            self.pawn_cache.evaluate(b)
        } else {
            evaluate(b, self.mode)
        };
        // A Zobrist hash selects the slot; the full key validates the result.
        #[cfg(feature = "fast-eval-cache-experiment")]
        {
            self.eval_memo[slot] = Some(EvalMemoEntry { key, value: v });
        }
        #[cfg(not(feature = "fast-eval-cache-experiment"))]
        if self.eval_cache.len() < CACHE_LIMIT {
            self.eval_cache.insert(key, v);
        }
        v
    }
    #[inline]
    fn materialize<'a>(&self, candidate: &'a Candidate, parent: &Board) -> Cow<'a, Board> {
        #[cfg(feature = "staged-children-experiment")]
        self.children_built.set(self.children_built.get() + 1);
        candidate.board(parent)
    }
    fn ordered(
        &self,
        b: &Board,
        prefer: Option<Move>,
        ply: usize,
        tactical_only: bool,
    ) -> Vec<Candidate> {
        let mut v = self.candidate_list(b, prefer, ply, tactical_only, None);
        v.sort_unstable_by(|a, b| b.key.cmp(&a.key));
        v
    }
    fn candidate_list(
        &self,
        b: &Board,
        prefer: Option<Move>,
        ply: usize,
        tactical_only: bool,
        except: Option<Move>,
    ) -> Vec<Candidate> {
        let mut v = Vec::with_capacity(if tactical_only { 12 } else { 40 });
        let color = b.side_to_move();
        let checked = !b.checkers().is_empty();
        let killers = if self.cache {
            self.killers.get(ply).copied().unwrap_or([None; 2])
        } else {
            [None; 2]
        };
        #[cfg(feature = "masked-qsearch-experiment")]
        let masks = (tactical_only && !checked).then(|| tactical_masks(b));
        #[cfg(feature = "profile-grouped-moves")]
        let geometry = MoveGeometry::new(b);
        b.generate_moves(|ms| {
            #[cfg(feature = "masked-qsearch-experiment")]
            let ms = match masks {
                Some((enemy, pawn_extra)) => tactical_group(ms, enemy, pawn_extra),
                None => ms,
            };
            #[cfg(feature = "profile-grouped-moves")]
            let (moving, from_diag, from_orth) = (
                ms.piece,
                geometry.diag.has(ms.from),
                geometry.orth.has(ms.from),
            );
            for mv in ms {
                if except == Some(mv) {
                    continue;
                }
                #[cfg(feature = "profile-grouped-moves")]
                let victim = geometry.capture(b, mv, moving);
                #[cfg(not(feature = "profile-grouped-moves"))]
                let victim = capture_piece(b, mv);
                let capture = victim.is_some();
                let promotion = mv.promotion.is_some();
                if tactical_only && !checked && !capture && !promotion {
                    continue;
                }
                self.candidates_generated
                    .set(self.candidates_generated.get() + 1);
                #[cfg(not(feature = "staged-children-experiment"))]
                let (child, checking) = {
                    let mut child = b.clone();
                    child.play_unchecked(mv);
                    let checking = !child.checkers().is_empty();
                    self.children_built.set(self.children_built.get() + 1);
                    (child, checking)
                };
                #[cfg(feature = "staged-children-experiment")]
                let checking = {
                    #[cfg(feature = "profile-grouped-moves")]
                    let (checking, fallback) =
                        geometry.checking(b, mv, moving, from_diag, from_orth);
                    #[cfg(not(feature = "profile-grouped-moves"))]
                    let (checking, fallback) = check_without_child(b, mv);
                    if fallback {
                        self.check_fallbacks.set(self.check_fallbacks.get() + 1);
                        self.children_built.set(self.children_built.get() + 1);
                    }
                    checking
                };
                let tactical = checking || capture || promotion;
                let val = victim
                    .map(|p| {
                        #[cfg(not(feature = "profile-grouped-moves"))]
                        let moving = b.piece_on(mv.from).unwrap();
                        10 * VALUES[p as usize] - VALUES[moving as usize]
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
                    self.history.get(color, mv)
                } else {
                    0
                };
                #[cfg(feature = "profile-grouped-moves")]
                let lex = move_lex_key_known(mv, moving, geometry.own);
                #[cfg(not(feature = "profile-grouped-moves"))]
                let lex = move_lex_key(b, mv);
                v.push(Candidate {
                    mv,
                    #[cfg(not(feature = "staged-children-experiment"))]
                    child,
                    key: OrderKey::new(
                        prefer == Some(mv),
                        checking,
                        tactical,
                        val,
                        killer,
                        history,
                        lex,
                    ),
                    capture,
                });
            }
            false
        });
        v
    }
    fn remember_cutoff(&mut self, b: &Board, mv: Move, capture: bool, ply: usize, depth: usize) {
        if !self.cache || capture || mv.promotion.is_some() {
            return;
        }
        if let Some(ks) = self.killers.get_mut(ply) {
            if ks[0] != Some(mv) {
                ks[1] = ks[0];
                ks[0] = Some(mv);
            }
        }
        self.history
            .add(b.side_to_move(), mv, (depth * depth) as i32);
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
            let child = self.materialize(&m, b);
            hist.push(child.as_ref().clone());
            let score = self.qsearch(
                child.as_ref(),
                hist,
                -beta,
                -alpha,
                ply + 1,
                qply + 1,
                false,
            );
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
    fn set_pv(&mut self, ply: usize, mv: Move) {
        if ply < MAX_PV {
            let (parent, child) = self.pv_lines.split_at_mut(ply + 1);
            parent[ply].prepend(mv, &child[0]);
        }
    }
    fn root_pv(&self, mv: Move) -> PvLine {
        let mut pv = PvLine::default();
        pv.prepend(mv, &self.pv_lines[1]);
        pv
    }
    /// Exact TT cutoffs may have retained only the first move. Extend a
    /// short line using exact entries with matching history and remaining
    /// depth only. Missing/replaced entries leave an honestly short PV.
    fn complete_pv(&self, b: &Board, history: &[Board], r: &mut SearchResult) {
        let Some(mv) = r.mv else { return };
        if r.pv.iter().next() != Some(mv) {
            r.pv = PvLine::single(mv);
        }
        if r.pv.len >= r.depth.min(MAX_PV) {
            return;
        }
        let Some(table) = self.table.as_ref() else {
            return;
        };
        let mut path = history.to_vec();
        let mut board = b.clone();
        for m in r.pv.iter() {
            if !board.is_legal(m) {
                return;
            }
            board.play_unchecked(m);
            path.push(board.clone());
        }
        while r.pv.len < r.depth.min(MAX_PV) {
            let key = Key::new(&board, &path, self.mode, self.quiescence);
            let Some(entry) = table.probe(key) else {
                break;
            };
            if entry.key != key
                || entry.bound != Bound::Exact
                || entry.depth as usize != r.depth - r.pv.len
            {
                break;
            }
            let Some(m) = entry.mv.filter(|&m| board.is_legal(m)) else {
                break;
            };
            r.pv.push(m);
            board.play_unchecked(m);
            path.push(board.clone());
        }
    }

    fn null_eligible(&self, b: &Board, depth: usize, alpha: i32, beta: i32) -> bool {
        if !self.null_pruning
            || self.in_null_probe
            || depth < 4
            || alpha + 1 != beta
            || beta.abs() >= MATE - 1000
            || !b.checkers().is_empty()
            || b.halfmove_clock() as usize + depth + Q_HARD_PLIES + 1 >= 100
            || b.en_passant().is_some()
        {
            return false;
        }
        let own = b.colors(b.side_to_move());
        let pieces = own
            & (b.pieces(Piece::Knight)
                | b.pieces(Piece::Bishop)
                | b.pieces(Piece::Rook)
                | b.pieces(Piece::Queen));
        // Be deliberately conservative about zugzwang-prone endings.
        pieces.len() >= 2 && (own & b.pieces(Piece::Pawn)).len() >= 2
    }

    // Reverse futility (static null-move pruning): a shallow, non-PV
    // node far above beta may fail high without exploring every reply.
    // Material guard deliberately excludes thin endgames and zugzwang.
    fn reverse_futility_eligible(&self, b: &Board, depth: usize, alpha: i32, beta: i32) -> bool {
        if !self.reverse_futility
            || !self.null_pruning
            || !self.lmr
            || !self.quiescence
            || self.in_null_probe
            || !(1..=2).contains(&depth)
            || alpha + 1 != beta
            || beta.abs() >= MATE - 1000
            || !b.checkers().is_empty()
            || b.en_passant().is_some()
            || b.halfmove_clock() as usize + depth + Q_HARD_PLIES >= 100
        {
            return false;
        }
        let nonpawns = b.pieces(Piece::Knight)
            | b.pieces(Piece::Bishop)
            | b.pieces(Piece::Rook)
            | b.pieces(Piece::Queen);
        [Color::White, Color::Black].iter().all(|&color| {
            let own = b.colors(color);
            (own & nonpawns).len() >= 2 && (own & b.pieces(Piece::Pawn)).len() >= 2
        })
    }

    // A bounded adaptation of late-move reductions: the farther down a
    // move is ranked and the deeper the node, the more plausible a cheap
    // fail-low. Keep the original one-ply probe for shallow nodes.
    #[cfg(any(test, feature = "adaptive-lmr-experiment"))]
    fn adaptive_reduction(
        depth: usize,
        index: usize,
        history: i32,
        protect_history: bool,
    ) -> usize {
        let extra = depth >= 6 && index >= 8 && depth * (index + 1) >= 70;
        let promising = protect_history && history >= 4 * (depth * depth) as i32;
        1 + usize::from(extra && !promising)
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
        if ply <= MAX_PV {
            self.pv_lines[ply].len = 0;
        }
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
        // A fictitious pass is not part of the real game history; its
        // subtree must not read or poison real transposition bounds.
        let tt_key = if self.in_null_probe {
            None
        } else {
            self.table
                .as_ref()
                .map(|_| Key::new(b, hist, self.mode, self.quiescence))
        };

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
                if ply <= MAX_PV && entry.bound == Bound::Exact {
                    if let Some(mv) = entry.mv.filter(|&m| b.is_legal(m)) {
                        self.pv_lines[ply].push(mv);
                    }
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
        if self.reverse_futility_eligible(b, depth, alpha, beta)
            && self.static_score(b) >= beta + 180 * depth as i32
        {
            // A real terminal verdict supersedes any static margin. Do not
            // store a guessed PV or an exact transposition from this shortcut.
            if let Some(v) = terminal(b, hist, ply, b.generate_moves(|_| true)) {
                return Ok(v);
            }
            self.reverse_futility_cutoffs += 1;
            return Ok(beta);
        }
        if self.null_eligible(b, depth, alpha, beta) && self.static_score(b) >= beta + 12 {
            if let Some(v) = terminal(b, hist, ply, b.generate_moves(|_| true)) {
                return Ok(v);
            }
            if let Some(passed) = b.null_move() {
                self.null_tries += 1;
                self.in_null_probe = true;
                // History starts after the imaginary pass; never count that
                // pass as an actual repetition in the real game history.
                let mut fictitious = vec![passed.clone()];
                let probe =
                    self.negamax(&passed, &mut fictitious, depth - 3, -beta, -alpha, ply + 1);
                self.in_null_probe = false;
                let value = -probe?;
                if value >= beta && value.abs() < MATE - 1000 {
                    self.null_cutoffs += 1;
                    if let (Some(table), Some(key)) = (&self.table, tt_key) {
                        // Lower bound only, no fake move or fictitious PV.
                        table.store(Entry::new(
                            key,
                            depth,
                            Bound::Lower,
                            beta,
                            pref,
                            self.generation,
                            ply,
                        ));
                    }
                    return Ok(beta);
                }
            }
        }
        // At an interior null-window node, the legal TT/preferred move was
        // already first in the eager ordering. Search it directly: if it
        // proves a cutoff, no other children need to be built or sorted.
        // If it fails, search every other move with the ordinary priorities.
        // Repetition and 50-move rules are checked before the early probe.
        let early = pref.filter(|&mv| self.lazy_preferred && alpha + 1 == beta && b.is_legal(mv));
        let mut best = -MATE;
        let mut best_move = None;
        if let Some(mv) = early {
            if let Some(v) = terminal(b, hist, ply, true) {
                return Ok(v);
            }
            let capture = capture_piece(b, mv).is_some();
            let mut child = b.clone();
            child.play_unchecked(mv);
            self.lazy_preferred_tried += 1;
            hist.push(child.clone());
            let score = self.negamax(&child, hist, depth - 1, -beta, -alpha, ply + 1);
            hist.pop();
            best = -score?;
            best_move = Some(mv);
            alpha = alpha.max(best);
            if alpha >= beta {
                self.lazy_preferred_cutoffs += 1;
                self.remember_cutoff(b, mv, capture, ply, depth);
            }
        }
        let mut moves = if early.is_some() && alpha >= beta {
            MovePicker::new(Vec::new())
        } else {
            let moves = MovePicker::new(self.candidate_list(b, pref, ply, false, early));
            if early.is_none() {
                if let Some(v) = terminal(b, hist, ply, !moves.is_empty()) {
                    return Ok(v);
                }
            }
            moves
        };
        // Conservative frontier (120 cp) and pre-frontier (240 cp)
        // futility. At least one real move is always searched. No shortening
        // checking, capturing, promoting, preferred, killer or advanced pawn
        // moves; never in check, on a PV, or inside a fictitious null probe.
        let futile = self.futility
            && !self.in_null_probe
            && !moves.is_empty()
            && depth <= 2
            && original_alpha + 1 == beta
            && original_alpha.abs() < MATE - 1000
            && b.checkers().is_empty()
            && b.halfmove_clock() as usize + depth + Q_HARD_PLIES < 100
            && !(b.colors(b.side_to_move())
                & (b.pieces(Piece::Knight)
                    | b.pieces(Piece::Bishop)
                    | b.pieces(Piece::Rook)
                    | b.pieces(Piece::Queen)))
            .is_empty()
            && self.static_score(b) + 120 * depth as i32 <= original_alpha;
        let quiet_count = moves.unsorted_quiets();
        self.picker_quiets_staged += quiet_count as u64;
        for (ordinal, m) in moves.by_ref().enumerate() {
            let index = ordinal + usize::from(early.is_some());
            let advanced_pawn = b.piece_on(m.mv.from) == Some(Piece::Pawn)
                && match b.side_to_move() {
                    Color::White => m.mv.to.rank() >= Rank::Sixth,
                    Color::Black => m.mv.to.rank() <= Rank::Third,
                };
            if futile
                && index > 0
                && best_move.is_some()
                && !m.key.tactical()
                && !m.key.preferred()
                && m.key.killer() == 0
                && !advanced_pawn
            {
                self.futility_skipped += 1;
                // Fail-low only: a deliberately selective estimate, never
                // report a skipped move as an exact PV or lower bound.
                best = best.max(original_alpha);
                continue;
            }
            let child = self.materialize(&m, b);
            hist.push(child.as_ref().clone());
            // Principal variation search: later moves only need to prove
            // they can improve alpha. Re-search any promising non-cutoff
            // result at the original full window to retain exact minimax.
            // Experimental conservative LMR: only late, non-tactical moves
            // at null-window nodes, never while evading check or near mate.
            // A shallow fail-high is NOT trusted: prove it again at full depth.
            // A shallow fail-low is selective, so it may miss a deeper tactic.
            let reduce = self.lmr
                && !self.in_null_probe
                && depth >= 3
                && index >= 4
                && original_alpha + 1 == beta
                && alpha.abs() < MATE - 1000
                && b.checkers().is_empty()
                && !m.key.tactical()
                && !m.key.preferred()
                && m.key.killer() == 0;
            let score = if reduce {
                self.lmr_tried += 1;
                #[cfg(feature = "adaptive-lmr-experiment")]
                let reduction = Self::adaptive_reduction(
                    depth,
                    index,
                    m.key.history(),
                    cfg!(feature = "history-lmr-experiment"),
                );
                #[cfg(not(feature = "adaptive-lmr-experiment"))]
                let reduction = 1;
                self.lmr_double += u64::from(reduction == 2);
                match self.negamax(
                    child.as_ref(),
                    hist,
                    depth - 1 - reduction,
                    -beta,
                    -alpha,
                    ply + 1,
                ) {
                    Ok(v) if -v > alpha => {
                        self.lmr_researched += 1;
                        self.negamax(child.as_ref(), hist, depth - 1, -beta, -alpha, ply + 1)
                    }
                    result => result,
                }
            } else if self.pvs && index > 0 && alpha + 1 < beta {
                match self.negamax(child.as_ref(), hist, depth - 1, -alpha - 1, -alpha, ply + 1) {
                    Ok(v) if -v > alpha && -v < beta => {
                        self.negamax(child.as_ref(), hist, depth - 1, -beta, -alpha, ply + 1)
                    }
                    result => result,
                }
            } else {
                self.negamax(child.as_ref(), hist, depth - 1, -beta, -alpha, ply + 1)
            };
            hist.pop();
            let score = -score?;
            if best_move.is_none() || score > best {
                best = score;
                best_move = Some(m.mv);
                if original_alpha + 1 < beta {
                    self.set_pv(ply, m.mv);
                }
            }
            alpha = alpha.max(score);
            if alpha >= beta {
                self.remember_cutoff(b, m.mv, m.capture, ply, depth);
                break;
            }
        }
        self.picker_quiets_unsorted += moves.unsorted_quiets() as u64;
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
    /// Can the attacker force at least a draw using checks alone against
    /// every legal response? False means unknown, not a refutation. This
    /// uses the exact same terminal rules and entire path history as search.
    /// Attacker OR / defender AND; depth, node and clock limits can never
    /// produce a positive proof. A checkmated attacker is not a proof.
    fn check_only_proof(
        &mut self,
        b: &Board,
        hist: &mut Vec<Board>,
        attacker: Color,
        plies: usize,
        budget: &mut usize,
    ) -> bool {
        if *budget == 0 || self.tick().is_err() {
            return false;
        }
        *budget -= 1;
        let checked = !b.checkers().is_empty();
        let has_moves = b.generate_moves(|_| true);
        if let Some(score) = terminal(b, hist, 0, has_moves) {
            return score == 0 || (score < 0 && b.side_to_move() != attacker);
        }
        if plies == 0 {
            return false;
        }
        if b.side_to_move() == attacker {
            // Capture-checks first; all legal checks, including quiet checks
            // and discovered checks; no nonchecking attacker move is proof.
            for m in self.ordered(b, None, 0, false) {
                if !m.key.checking() {
                    continue;
                }
                let child = self.materialize(&m, b);
                hist.push(child.as_ref().clone());
                let yes = self.check_only_proof(child.as_ref(), hist, attacker, plies - 1, budget);
                hist.pop();
                if yes {
                    return true;
                }
                if *budget == 0 {
                    return false;
                }
            }
            false
        } else {
            // Every possible legal evasion must be proved, not just the
            // continuation the ordinary evaluator happened to prefer.
            if !checked {
                return false;
            }
            for m in self.ordered(b, None, 0, false) {
                let child = self.materialize(&m, b);
                hist.push(child.as_ref().clone());
                let yes = self.check_only_proof(child.as_ref(), hist, attacker, plies - 1, budget);
                hist.pop();
                if !yes {
                    return false;
                }
            }
            true
        }
    }
    fn root_bound_proven(&mut self, b: &Board, hist: &[Board], mv: Move) -> bool {
        if let Some(&proved) = self.root_proofs.get(&mv) {
            return proved;
        }
        let mut child = b.clone();
        child.play_unchecked(mv);
        let attacker = child.side_to_move();
        let mut path = hist.to_vec();
        path.push(child.clone());
        let mut budget = ROOT_PROOF_NODES;
        let proved =
            self.check_only_proof(&child, &mut path, attacker, ROOT_PROOF_PLIES, &mut budget);
        self.root_proofs.insert(mv, proved);
        proved
    }
    /// An independent proof is an upper bound only. Never use it as an
    /// alpha lower bound. Rescue by an ordinary root search for a positive
    /// alternative, excluding proven caps. If no positive alternative is
    /// completed, retain the original legal move, but report its upper bound.
    fn rescue_root(
        &mut self,
        b: &Board,
        history: &[Board],
        mut candidate: SearchResult,
        previous: SearchResult,
    ) -> SearchResult {
        let Some(chosen) = candidate.mv else {
            return candidate;
        };
        if !self.quiescence || candidate.depth < ROOT_PROOF_MIN_DEPTH || candidate.score <= 0 {
            return candidate;
        }
        let known = self.root_proofs.get(&chosen) == Some(&true);
        if !known
            && (candidate.score < ROOT_PROOF_MIN_SCORE
                || candidate.score > MATE - 1000
                || !self.root_bound_proven(b, history, chosen))
        {
            return candidate;
        }
        candidate.score = 0;
        candidate.upper_bound = true;
        let mut hist = history.to_vec();
        loop {
            let mut alpha = 0;
            let mut best = None;
            let mut best_pv = PvLine::default();
            for m in self.ordered(b, Some(chosen), 0, false) {
                if self.root_proofs.get(&m.mv) == Some(&true) {
                    continue;
                }
                let child = self.materialize(&m, b);
                hist.push(child.as_ref().clone());
                let score = self.negamax(
                    child.as_ref(),
                    &mut hist,
                    candidate.depth - 1,
                    -MATE,
                    -alpha,
                    1,
                );
                hist.pop();
                let Ok(score) = score else {
                    // Do not discard a previous completed positive alternative
                    // just because verification of the deeper one ran out of
                    // time. A completed failed rescue below is different.
                    if previous.depth > 0
                        && previous.score > 0
                        && !previous.upper_bound
                        && previous
                            .mv
                            .is_some_and(|m| m != chosen && self.root_proofs.get(&m) != Some(&true))
                    {
                        return previous;
                    }
                    return candidate;
                };
                let score = -score;
                if score > alpha {
                    alpha = score;
                    best = Some(m.mv);
                    best_pv = self.root_pv(m.mv);
                }
            }
            let Some(mv) = best else { return candidate };
            if alpha > MATE - 1000 || !self.root_bound_proven(b, history, mv) {
                return SearchResult {
                    mv: Some(mv),
                    score: alpha,
                    upper_bound: false,
                    pv: best_pv,
                    ..candidate
                };
            }
        }
    }

    fn aspiration_window(&mut self, previous: SearchResult, depth: usize) -> (i32, i32) {
        if self.aspiration
            && depth >= 4
            && previous.depth + 1 == depth
            && !previous.upper_bound
            && previous.score.abs() < MATE - 1000
        {
            self.aspiration_tries += 1;
            (
                previous.score - ASPIRATION_HALF_WIDTH,
                previous.score + ASPIRATION_HALF_WIDTH,
            )
        } else {
            (-MATE, MATE)
        }
    }
    fn aspiration_failed(&mut self, score: i32, alpha: i32, beta: i32) -> bool {
        if alpha == -MATE && beta == MATE {
            return false;
        }
        if score <= alpha {
            self.aspiration_low += 1;
            true
        } else if score >= beta {
            self.aspiration_high += 1;
            true
        } else {
            false
        }
    }
    fn root_serial_window(
        &mut self,
        moves: &[Candidate],
        hist: &mut Vec<Board>,
        depth: usize,
        mut alpha: i32,
        beta: i32,
    ) -> Result<(usize, i32, PvLine), Stopped> {
        let mut best = (0, -MATE, PvLine::default());
        for (index, m) in moves.iter().enumerate() {
            let child = self.materialize(&m, hist.last().expect("root history"));
            hist.push(child.as_ref().clone());
            let score = if self.pvs && index > 0 && alpha + 1 < beta {
                match self.negamax(child.as_ref(), hist, depth - 1, -alpha - 1, -alpha, 1) {
                    Ok(v) if -v > alpha && -v < beta => {
                        self.negamax(child.as_ref(), hist, depth - 1, -beta, -alpha, 1)
                    }
                    result => result,
                }
            } else {
                self.negamax(child.as_ref(), hist, depth - 1, -beta, -alpha, 1)
            };
            hist.pop();
            let score = -score?;
            if index == 0 || score > best.1 {
                best = (index, score, self.root_pv(m.mv));
            }
            alpha = alpha.max(score);
            if alpha >= beta {
                break;
            }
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
        beta: i32,
    ) -> Result<Vec<(usize, i32, PvLine)>, Stopped> {
        let mut hist = history.to_vec();
        let mut scores = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(m) = moves.get(i) else {
                return Ok(scores);
            };
            // Search one point below the shared best so a tied move is exact,
            // not merely an upper bound. Preserve root ordering on exact ties.
            let shared = alpha.load(Ordering::Relaxed);
            // A worker's fail-high already proves this aspiration attempt
            // failed; remaining jobs can be skipped, never accepted as exact.
            if shared >= beta {
                return Ok(scores);
            }
            let bound = (shared - 1).max(-MATE);
            let child = self.materialize(&m, hist.last().expect("root history"));
            hist.push(child.as_ref().clone());
            let score = self.negamax(child.as_ref(), &mut hist, depth - 1, -beta, -bound, 1);
            hist.pop();
            let score = -score?;
            alpha.fetch_max(score, Ordering::Relaxed);
            scores.push((i, score, self.root_pv(m.mv)));
        }
    }
    fn root_parallel_window(
        &mut self,
        workers: &mut [Self],
        moves: &[Candidate],
        hist: &mut Vec<Board>,
        depth: usize,
        lower: i32,
        beta: i32,
    ) -> Result<(usize, i32, PvLine), Stopped> {
        // Young brothers wait: establish a PV score or bound first.
        let child = self.materialize(&moves[0], hist.last().expect("root history"));
        hist.push(child.as_ref().clone());
        let first_score = self.negamax(child.as_ref(), hist, depth - 1, -beta, -lower, 1);
        hist.pop();
        let first_score = -first_score?;
        let first_pv = self.root_pv(moves[0].mv);
        if first_score >= beta {
            return Ok((0, first_score, first_pv));
        }
        let next = AtomicUsize::new(1);
        let alpha = AtomicI32::new(first_score.max(lower));
        let scores = thread::scope(|scope| {
            let mut jobs = Vec::new();
            for worker in workers {
                let (moves, hist, next, alpha) = (moves, &*hist, &next, &alpha);
                jobs.push(
                    scope.spawn(move || worker.root_jobs(moves, hist, depth, next, alpha, beta)),
                );
            }
            let own = self.root_jobs(moves, hist, depth, &next, &alpha, beta);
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
        let scores = scores?;
        let mut best = (0, first_score, first_pv);
        for (i, score, pv) in scores {
            if score > best.1 || (score == best.1 && i < best.0) {
                best = (i, score, pv);
            }
        }
        Ok(best)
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
        let first =
            self.fortress_root_order(b, self.ordered(b, self.root_hint(b, &hist), 0, false));
        if first.is_empty() {
            return SearchResult {
                mv: None,
                score: if b.checkers().is_empty() { 0 } else { -MATE },
                depth: 0,
                nodes: 0,
                qnodes: 0,
                upper_bound: false,
                pv: PvLine::default(),
            };
        }
        let mut result = SearchResult {
            mv: Some(first[0].mv),
            score: self.static_score(b),
            depth: 0,
            nodes: 0,
            qnodes: 0,
            upper_bound: false,
            pv: PvLine::single(first[0].mv),
        };
        if let Some(seed) = self.seed.filter(|r| {
            r.depth > 0 && r.depth <= self.max_depth && r.mv.is_some_and(|m| b.is_legal(m))
        }) {
            result = SearchResult {
                nodes: 0,
                qnodes: 0,
                ..seed
            };
            self.complete_pv(b, &hist, &mut result);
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
                worker.lazy_preferred = self.lazy_preferred;
                worker.lmr = self.lmr;
                worker.null_pruning = self.null_pruning;
                worker.futility = self.futility;
                worker.reverse_futility = self.reverse_futility;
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
            let moves = self.fortress_root_order(b, self.ordered(b, result.mv, 0, false));
            let (lower, beta) = self.aspiration_window(result, depth);
            let attempt =
                self.root_parallel_window(&mut workers, &moves, &mut hist, depth, lower, beta);
            let Ok(mut best) = attempt else {
                break;
            };
            if self.aspiration_failed(best.1, lower, beta) {
                let retry =
                    self.root_parallel_window(&mut workers, &moves, &mut hist, depth, -MATE, MATE);
                let Ok(full) = retry else {
                    break;
                };
                best = full;
            }
            let previous = result;
            result = SearchResult {
                mv: Some(moves[best.0].mv),
                score: best.1,
                depth,
                nodes: self.nodes + workers.iter().map(|w| w.nodes).sum::<u64>(),
                qnodes: self.qnodes + workers.iter().map(|w| w.qnodes).sum::<u64>(),
                upper_bound: false,
                pv: best.2,
            };
            result = self.rescue_root(b, &hist, result, previous);
            result.nodes = self.nodes + workers.iter().map(|w| w.nodes).sum::<u64>();
            result.qnodes = self.qnodes + workers.iter().map(|w| w.qnodes).sum::<u64>();
            if result.depth < depth {
                break;
            }
            self.complete_pv(b, &hist, &mut result);
            self.observe_iteration(result);
            info(result);
            if result.score.abs() > MATE - 1000 {
                break;
            }
        }
        self.nodes += workers.iter().map(|w| w.nodes).sum::<u64>();
        self.qnodes += workers.iter().map(|w| w.qnodes).sum::<u64>();
        self.tt_hits += workers.iter().map(|w| w.tt_hits).sum::<u64>();
        self.tt_cutoffs += workers.iter().map(|w| w.tt_cutoffs).sum::<u64>();
        self.tt_prior_hits += workers.iter().map(|w| w.tt_prior_hits).sum::<u64>();
        self.tt_prior_cutoffs += workers.iter().map(|w| w.tt_prior_cutoffs).sum::<u64>();
        self.lazy_preferred_tried += workers.iter().map(|w| w.lazy_preferred_tried).sum::<u64>();
        self.lazy_preferred_cutoffs += workers
            .iter()
            .map(|w| w.lazy_preferred_cutoffs)
            .sum::<u64>();
        self.lmr_double += workers.iter().map(|w| w.lmr_double).sum::<u64>();
        self.lmr_tried += workers.iter().map(|w| w.lmr_tried).sum::<u64>();
        self.lmr_researched += workers.iter().map(|w| w.lmr_researched).sum::<u64>();
        self.null_tries += workers.iter().map(|w| w.null_tries).sum::<u64>();
        self.null_cutoffs += workers.iter().map(|w| w.null_cutoffs).sum::<u64>();
        self.futility_skipped += workers.iter().map(|w| w.futility_skipped).sum::<u64>();
        self.reverse_futility_cutoffs += workers
            .iter()
            .map(|w| w.reverse_futility_cutoffs)
            .sum::<u64>();
        self.picker_quiets_staged += workers.iter().map(|w| w.picker_quiets_staged).sum::<u64>();
        self.picker_quiets_unsorted += workers
            .iter()
            .map(|w| w.picker_quiets_unsorted)
            .sum::<u64>();
        self.eval_hits += workers.iter().map(|w| w.eval_hits).sum::<u64>();
        self.eval_misses += workers.iter().map(|w| w.eval_misses).sum::<u64>();
        self.candidates_generated.set(
            self.candidates_generated.get()
                + workers
                    .iter()
                    .map(|w| w.candidates_generated.get())
                    .sum::<u64>(),
        );
        self.children_built.set(
            self.children_built.get() + workers.iter().map(|w| w.children_built.get()).sum::<u64>(),
        );
        self.check_fallbacks.set(
            self.check_fallbacks.get()
                + workers.iter().map(|w| w.check_fallbacks.get()).sum::<u64>(),
        );

        result.nodes = self.nodes;
        result.qnodes = self.qnodes;
        result
    }
    /// Analysis-only full-window root sweep. Rankings are returned only
    /// after every permitted candidate has completed the same depth.
    /// Scores remain selective-search estimates, not game-theoretic values.
    /// This path is serial; normal single-PV search remains unchanged.
    pub fn run_analysis<F: FnMut(&[SearchResult])>(
        &mut self,
        b: &Board,
        history: &[Board],
        allowed: &[Move],
        count: usize,
        mut info: F,
    ) -> SearchResult {
        self.root_proofs.clear();
        let mut hist = history.to_vec();
        if hist.last() != Some(b) {
            hist.push(b.clone());
        }
        let mut ordered = self.ordered(b, self.root_hint(b, &hist), 0, false);
        ordered.retain(|m| allowed.contains(&m.mv));
        let Some(first) = ordered.first() else {
            return SearchResult {
                mv: None,
                score: if !b.checkers().is_empty() && legal_moves(b).is_empty() {
                    -MATE
                } else {
                    0
                },
                depth: 0,
                nodes: 0,
                qnodes: 0,
                upper_bound: false,
                pv: PvLine::default(),
            };
        };
        let mut result = SearchResult {
            mv: Some(first.mv),
            score: self.static_score(b),
            depth: 0,
            nodes: 0,
            qnodes: 0,
            upper_bound: false,
            pv: PvLine::single(first.mv),
        };
        'iterations: for depth in 1..=self.max_depth {
            let mut lines = Vec::with_capacity(ordered.len());
            for candidate in &ordered {
                let child = self.materialize(candidate, b);
                hist.push(child.as_ref().clone());
                let score = self.negamax(child.as_ref(), &mut hist, depth - 1, -MATE, MATE, 1);
                hist.pop();
                let Ok(score) = score else { break 'iterations };
                let mut line = SearchResult {
                    mv: Some(candidate.mv),
                    score: -score,
                    depth,
                    nodes: self.nodes,
                    qnodes: self.qnodes,
                    upper_bound: false,
                    pv: self.root_pv(candidate.mv),
                };
                if self.quiescence
                    && depth >= ROOT_PROOF_MIN_DEPTH
                    && line.score > 0
                    && (self.root_proofs.get(&candidate.mv) == Some(&true)
                        || (line.score >= ROOT_PROOF_MIN_SCORE
                            && line.score < MATE - 1000
                            && self.root_bound_proven(b, &hist, candidate.mv)))
                {
                    line.score = 0;
                    line.upper_bound = true;
                }
                self.complete_pv(b, &hist, &mut line);
                lines.push(line);
            }
            lines.sort_by(|a, b| {
                b.score
                    .cmp(&a.score)
                    .then_with(|| a.upper_bound.cmp(&b.upper_bound))
            });
            for line in &mut lines {
                line.nodes = self.nodes;
                line.qnodes = self.qnodes;
            }
            result = lines[0];
            info(&lines[..count.max(1).min(lines.len())]);
            // Best-first ordering for next iteration, retaining every root.
            ordered.sort_by_key(|m| lines.iter().position(|r| r.mv == Some(m.mv)).unwrap());
        }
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
        self.root_proofs.clear();
        if self.threads > 1 {
            return self.run_parallel(b, history, info);
        }
        let mut hist = history.to_vec();
        if hist.last() != Some(b) {
            hist.push(b.clone());
        }
        let first =
            self.fortress_root_order(b, self.ordered(b, self.root_hint(b, &hist), 0, false));
        if first.is_empty() {
            return SearchResult {
                mv: None,
                score: if b.checkers().is_empty() { 0 } else { -MATE },
                depth: 0,
                nodes: 0,
                qnodes: 0,
                upper_bound: false,
                pv: PvLine::default(),
            };
        }
        let mut result = SearchResult {
            mv: Some(first[0].mv),
            score: self.static_score(b),
            depth: 0,
            nodes: 0,
            qnodes: 0,
            upper_bound: false,
            pv: PvLine::single(first[0].mv),
        };
        if let Some(seed) = self.seed.filter(|r| {
            r.depth > 0 && r.depth <= self.max_depth && r.mv.is_some_and(|m| b.is_legal(m))
        }) {
            result = SearchResult {
                nodes: 0,
                qnodes: 0,
                ..seed
            };
            self.complete_pv(b, &hist, &mut result);
            self.observe_iteration(result);
            info(result);
        }
        let start_depth = result.depth + 1;
        for depth in start_depth..=self.max_depth {
            let moves = self.fortress_root_order(b, self.ordered(b, result.mv, 0, false));
            let (lower, beta) = self.aspiration_window(result, depth);
            let attempt = self.root_serial_window(&moves, &mut hist, depth, lower, beta);
            let Ok(mut best) = attempt else {
                break;
            };
            if self.aspiration_failed(best.1, lower, beta) {
                let retry = self.root_serial_window(&moves, &mut hist, depth, -MATE, MATE);
                let Ok(full) = retry else {
                    break;
                };
                best = full;
            }
            let previous = result;
            result = SearchResult {
                mv: Some(moves[best.0].mv),
                score: best.1,
                depth,
                nodes: self.nodes,
                qnodes: self.qnodes,
                upper_bound: false,
                pv: best.2,
            };
            result = self.rescue_root(b, &hist, result, previous);
            result.nodes = self.nodes;
            result.qnodes = self.qnodes;
            if result.depth < depth {
                break;
            }
            self.complete_pv(b, &hist, &mut result);
            self.observe_iteration(result);
            info(result);
            if result.score.abs() > MATE - 1000 {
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
    #[cfg(feature = "kbn-corner-experiment")]
    #[test]
    fn bishop_knight_corner_does_not_override_terminal_rules() {
        use super::*;
        for (fen, expected) in [
            ("k7/8/K1N5/8/8/B7/8/8 b - - 0 1", 0),       // stalemate
            ("7k/8/5BKN/8/8/8/8/8 b - - 100 50", -MATE), // checkmate before 50-move
            ("4k3/8/8/8/4K3/5N2/8/2B5 w - - 100 51", 0), // 50-move
        ] {
            let b: Board = fen.parse().unwrap();
            assert_eq!(
                terminal(&b, &[], 0, b.generate_moves(|_| true)),
                Some(expected)
            );
        }
        let mut b: Board = "8/4Bk2/4N3/8/5K2/8/8/8 b - - 0 1".parse().unwrap();
        let cap = cozy_chess::util::parse_uci_move(&b, "f7e7").unwrap();
        b.play(cap);
        assert!(insufficient(&b));
        assert_eq!(terminal(&b, &[], 1, b.generate_moves(|_| true)), Some(0));
    }
    #[test]
    fn analysis_sweep_limited_moves_and_legal_ranked_pvs() {
        use super::*;
        let board = Board::default();
        let moves: Vec<_> = ["e2e4", "d2d4", "g1f3"]
            .iter()
            .map(|m| cozy_chess::util::parse_uci_move(&board, m).unwrap())
            .collect();
        let mut s = Search::new(
            Mode::Seirawan,
            3,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        let mut depth = 0;
        let result = s.run_analysis(&board, &[board.clone()], &moves, 2, |lines| {
            depth += 1;
            assert_eq!(lines.len(), 2);
            assert!(lines[0].score >= lines[1].score);
            assert_ne!(lines[0].mv, lines[1].mv);
            for line in lines {
                assert_eq!(line.depth, depth);
                assert!(moves.contains(&line.mv.unwrap()));
                assert_eq!(line.pv.iter().next(), line.mv);
                let mut b = board.clone();
                for m in line.pv.iter() {
                    assert!(b.is_legal(m));
                    b.play_unchecked(m);
                }
            }
        });
        assert_eq!(result.depth, 3);
        assert_eq!(depth, 3);
    }
    #[test]
    fn masked_tactical_groups_match_reference() {
        fn check(b: &Board) {
            let checked = !b.checkers().is_empty();
            let (enemy, pawn_extra) = tactical_masks(b);
            let expected = legal_moves(b)
                .into_iter()
                .filter(|m| checked || capture_piece(b, *m).is_some() || m.promotion.is_some())
                .collect::<Vec<_>>();
            let mut got = Vec::new();
            b.generate_moves(|ms| {
                got.extend(if checked {
                    ms
                } else {
                    tactical_group(ms, enemy, pawn_extra)
                });
                false
            });
            assert_eq!(got, expected, "{b}");
        }
        for fen in [
            "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1",
            "4k3/8/8/8/3pP3/8/8/4K3 b - e3 0 1",
            "1r2k3/P7/8/8/8/8/7p/4K1R1 w - - 0 1",
            "1r2k3/P7/8/8/8/8/7p/4K1R1 b - - 0 1",
            "4k3/8/8/8/8/8/4r3/4K3 w - - 0 1",
            "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
        ] {
            check(&fen.parse().unwrap());
        }
        let mut b = Board::default();
        let mut rng = 0x49af0652d7u64;
        for n in 0..5000 {
            check(&b);
            let legal = legal_moves(&b);
            if legal.is_empty() || n % 100 == 99 {
                b = Board::default();
            } else {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                b.play_unchecked(legal[rng as usize % legal.len()]);
            }
        }
    }

    #[test]
    fn reverse_futility_guards_terminal_and_thin_positions() {
        let b = Board::default();
        let mut s = Search::new(
            Mode::Material,
            4,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        s.reverse_futility = true;
        s.null_pruning = true;
        s.lmr = true;
        assert!(s.reverse_futility_eligible(&b, 2, -401, -400));
        assert!(!s.reverse_futility_eligible(&b, 3, -401, -400));
        assert!(!s.reverse_futility_eligible(&b, 2, -402, -400));
        assert!(!s.reverse_futility_eligible(&b, 1, MATE - 2, MATE - 1));
        let thin: Board = "4k3/8/4p3/3pP3/3P4/2K5/8/8 w - - 0 1".parse().unwrap();
        assert!(!s.reverse_futility_eligible(&thin, 1, -401, -400));
        let checked: Board = "4r1k1/8/8/8/4K3/8/3N4/8 w - - 0 1".parse().unwrap();
        assert!(!s.reverse_futility_eligible(&checked, 1, -401, -400));
        s.in_null_probe = true;
        assert!(!s.reverse_futility_eligible(&b, 1, -401, -400));
        s.in_null_probe = false;
        {
            let mut hist = vec![b.clone()];
            assert_eq!(s.negamax(&b, &mut hist, 2, -401, -400, 1).unwrap(), -400);
            assert_eq!(s.reverse_futility_cutoffs, 1);
            assert_eq!(hist, vec![b.clone()]);
            assert_eq!(s.pv_lines[1].len(), 0);
            let repeated_board: Board = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 8 5"
                .parse()
                .unwrap();
            let mut hist = vec![repeated_board.clone(); 5];
            assert_eq!(
                s.negamax(&repeated_board, &mut hist, 2, -401, -400, 1)
                    .unwrap(),
                0
            );
            assert_eq!(s.reverse_futility_cutoffs, 1);
        }
    }

    #[test]
    fn adaptive_lmr_is_bounded_and_protects_successful_quiets() {
        for depth in 3..=24 {
            for index in 4..128 {
                let r = Search::adaptive_reduction(depth, index, 0, false);
                assert!((1..=2).contains(&r) && r < depth - 1);
                if depth < 6 || index < 8 || depth * (index + 1) < 70 {
                    assert_eq!(r, 1)
                }
                assert_eq!(
                    Search::adaptive_reduction(depth, index, 4 * (depth * depth) as i32, true),
                    1
                );
            }
        }
        assert_eq!(Search::adaptive_reduction(6, 11, 0, false), 2);
        assert_eq!(Search::adaptive_reduction(7, 9, 0, false), 2);
    }

    #[test]
    fn quiet_history_indexes_distinct_moves_and_saturates() {
        let mut visited = vec![false; 8192];
        let mut hist = QuietHistory::default();
        let mut map = HashMap::new();
        for c in [Color::White, Color::Black] {
            for from in cozy_chess::Square::ALL {
                for to in cozy_chess::Square::ALL {
                    let m = Move {
                        from,
                        to,
                        promotion: None,
                    };
                    let idx = QuietHistory::index(c, m);
                    assert!(!visited[idx]);
                    visited[idx] = true;
                    let v = idx as i32 * 123;
                    hist.add(c, m, v);
                    map.insert((c, m), v.min(1000000));
                }
            }
        }
        assert!(visited.into_iter().all(|x| x));
        for ((c, m), v) in map {
            assert_eq!(hist.get(c, m), v);
            hist.add(c, m, 1000000);
            assert_eq!(hist.get(c, m), 1000000);
        }
    }

    #[test]
    fn staged_picker_matches_eager_order_and_can_skip_sort() {
        let mut search = Search::new(
            Mode::Seirawan,
            4,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        let mut b = Board::default();
        let mut rng = 0x8455678u64;
        for n in 0..2000 {
            let legal = legal_moves(&b);
            if legal.is_empty() || n % 120 == 0 {
                b = Board::default();
                continue;
            }
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let prefer = legal[rng as usize % legal.len()];
            if prefer.promotion.is_none() {
                search.history.add(b.side_to_move(), prefer, n as i32 + 5);
            }
            search.killers[0][0] = Some(prefer);
            for (preferred, except) in [
                (Some(prefer), None),
                (None, None),
                (Some(prefer), Some(prefer)),
            ] {
                let mut eager = search.candidate_list(&b, preferred, 0, false, except);
                eager.sort_unstable_by(|a, b| b.key.cmp(&a.key));
                let staged =
                    MovePicker::staged(search.candidate_list(&b, preferred, 0, false, except));
                assert_eq!(
                    eager.iter().map(|m| (m.mv, m.key)).collect::<Vec<_>>(),
                    staged.map(|m| (m.mv, m.key)).collect::<Vec<_>>(),
                    "{b}"
                );
            }
            b.play_unchecked(prefer);
        }
        let b = Board::default();
        let mut staged = MovePicker::staged(search.candidate_list(&b, None, 0, false, None));
        assert_eq!(staged.unsorted_quiets(), 20);
        assert!(staged.next().is_some());
        assert_eq!(staged.unsorted_quiets(), 0);
    }

    #[cfg(feature = "fast-eval-cache-experiment")]
    #[test]
    fn evaluation_memo_checks_complete_key_on_collision() {
        let mut s = Search::new(
            Mode::Seirawan,
            4,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        let mut b = Board::default();
        for i in 0..500 {
            let moves = legal_moves(&b);
            if moves.is_empty() {
                b = Board::default();
                continue;
            }
            b.play_unchecked(moves[(i * 37 + 11) % moves.len()]);
            assert_eq!(s.static_score(&b), evaluate(&b, Mode::Seirawan));
        }
        let slot = b.hash() as usize & (EVAL_MEMO_SIZE - 1);
        s.eval_memo[slot] = Some(EvalMemoEntry {
            key: [0; EVAL_KEY_WORDS],
            value: 987654,
        });
        assert_eq!(s.static_score(&b), evaluate(&b, Mode::Seirawan));
        let hits = s.eval_hits;
        assert_eq!(s.static_score(&b), evaluate(&b, Mode::Seirawan));
        assert_eq!(s.eval_hits, hits + 1);
    }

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
    #[cfg(feature = "minor-fortress-experiment")]
    #[test]
    fn minor_fortress_draw_verdict_keeps_legal_root_moves() {
        for fen in [
            "7k/8/7P/4K3/8/8/8/3B4 w - - 0 1",
            "7k/8/7P/4K3/8/8/8/3B4 b - - 0 1",
            "3b4/8/8/8/4k3/7p/8/7K b - - 0 1",
        ] {
            let b: Board = fen.parse().unwrap();
            assert!(crate::endgame::EndgameContext::new(&b)
                .proved_draw()
                .is_some());
            assert_eq!(
                terminal(&b, &[b.clone()], 0, b.generate_moves(|_| true)),
                Some(0)
            );
            let result = Search::new(
                Mode::Seirawan,
                3,
                None,
                None,
                Arc::new(AtomicBool::new(false)),
                true,
                true,
            )
            .run(&b, &[], |_| {});
            assert!(result.mv.is_some_and(|m| b.is_legal(m)), "{fen}");
            assert_eq!(result.score, 0, "{fen}");
        }
    }
    #[cfg(feature = "minor-fortress-experiment")]
    #[test]
    fn minor_fortress_root_does_not_give_away_pawn_on_equal_draw() {
        let b: Board = "8/Pk6/3B4/8/8/8/2K5/8 w - - 0 1".parse().unwrap();
        let result = Search::new(
            Mode::Seirawan,
            4,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        )
        .run(&b, &[], |_| {});
        assert_eq!(result.score, 0);
        assert!(result
            .mv
            .is_some_and(|m| b.is_legal(m) && m.promotion.is_none()));
    }

    #[cfg(feature = "profile-compact-memo")]
    #[test]
    fn compact_eval_key_retains_all_piece_color_and_turn_bits() {
        let mut b = Board::default();
        for i in 0..5000 {
            let k = compact_eval_key(&b);
            for (code, piece) in [
                Piece::Pawn,
                Piece::Knight,
                Piece::Bishop,
                Piece::Rook,
                Piece::Queen,
                Piece::King,
            ]
            .into_iter()
            .enumerate()
            {
                let code = code + 1;
                let mut reconstructed = u64::MAX;
                for (j, &plane) in k[..3].iter().enumerate() {
                    reconstructed &= if code & (1 << j) != 0 { plane } else { !plane };
                }
                assert_eq!(reconstructed, b.pieces(piece).0);
            }
            assert_eq!(k[3], b.colors(Color::White).0);
            assert_eq!(k[4], b.side_to_move() as u64);
            let moves = legal_moves(&b);
            if moves.is_empty() {
                b = Board::default();
            } else {
                b.play_unchecked(moves[(i * 37 + 11) % moves.len()]);
            }
        }
    }
    #[cfg(feature = "profile-packed-order")]
    #[test]
    fn packed_key_matches_lexical_tuple_order_and_decodes() {
        let mut seed = 1234567u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut ref_keys = Vec::new();
        for _ in 0..20000 {
            let r = next();
            let v = (
                r & 1 != 0,
                r & 2 != 0,
                r & 4 != 0,
                (next() % 9801) as i32,
                (next() % 3) as i32,
                (next() % 1000001) as i32,
                (next() % (1 << 19)) as u32,
            );
            let k = OrderKey::new(v.0, v.1, v.2, v.3, v.4, v.5, v.6);
            assert_eq!(
                (
                    k.preferred(),
                    k.checking(),
                    k.tactical(),
                    k.killer(),
                    k.history()
                ),
                (v.0, v.1, v.2, v.4, v.5)
            );
            ref_keys.push((v, k));
        }
        let mut packed = ref_keys.clone();
        ref_keys.sort_unstable_by_key(|x| x.0);
        packed.sort_unstable_by_key(|x| x.1);
        assert!(ref_keys.iter().zip(packed.iter()).all(|(a, b)| a.0 == b.0));
    }
    #[test]
    fn direct_check_classifier_matches_make_move_on_legal_moves() {
        let start_positions = [
            Board::default(),
            "r3k2r/ppp2ppp/1bn1bn2/3qp3/3P4/2N1BN2/PPP1BPPP/R2QK2R w KQkq - 0 1"
                .parse()
                .unwrap(),
            "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2".parse().unwrap(),
            "r3k2r/6P1/8/8/8/8/8/R3K2R w KQkq - 0 1".parse().unwrap(),
            "4k3/8/8/8/4N3/8/8/4R1K1 w - - 0 1".parse().unwrap(),
        ];
        let mut examined = 0;
        let mut special = 0;
        for (seed, mut b) in start_positions.into_iter().enumerate() {
            for i in 0..160 {
                let moves = legal_moves(&b);
                for &m in &moves {
                    let mut child = b.clone();
                    child.play_unchecked(m);
                    let (check, fallback) = check_without_child(&b, m);
                    #[cfg(feature = "profile-grouped-moves")]
                    {
                        let g = MoveGeometry::new(&b);
                        let p = b.piece_on(m.from).unwrap();
                        assert_eq!(
                            g.checking(&b, m, p, g.diag.has(m.from), g.orth.has(m.from)),
                            (check, fallback),
                            "{b} {m}"
                        );
                        assert_eq!(g.capture(&b, m, p), capture_piece(&b, m), "{b} {m}");
                        assert_eq!(
                            move_lex_key_known(m, p, g.own),
                            move_lex_key(&b, m),
                            "{b} {m}"
                        );
                    }
                    assert_eq!(check, !child.checkers().is_empty(), "{b} {m}");
                    examined += 1;
                    special += usize::from(fallback);
                }
                if moves.is_empty() {
                    b = Board::default();
                    continue;
                }
                b.play_unchecked(moves[(i * 37 + seed * 17 + 11) % moves.len()]);
            }
        }
        assert!(examined > 10000 && special > 0);
    }
    #[test]
    fn futility_skips_only_late_quiets_outside_check() {
        let b = Board::default();
        let make = || {
            let mut s = Search::new(
                Mode::Material,
                1,
                None,
                None,
                Arc::new(AtomicBool::new(false)),
                true,
                true,
            );
            s.futility = true;
            s.null_pruning = false;
            s.lmr = false;
            s
        };
        let mut s = make();
        let r = s.negamax(&b, &mut vec![b.clone()], 1, 250, 251, 1).unwrap();
        assert!(r < 251 && s.futility_skipped > 0 && s.nodes >= 2);
        let checked: Board = "4r1k1/8/8/8/4K3/8/3N4/8 w - - 0 1".parse().unwrap();
        let mut s = make();
        let _ = s
            .negamax(&checked, &mut vec![checked.clone()], 1, 999, 1000, 1)
            .unwrap();
        assert_eq!(s.futility_skipped, 0);
    }
    #[test]
    fn null_probe_is_selective_and_avoids_zugzwang_and_fake_history() {
        let b = Board::default();
        let mut s = Search::new(
            Mode::Material,
            4,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        )
        .with_table(Some(Arc::new(Table::new(1))));
        s.null_pruning = true;
        let mut hist = vec![b.clone()];
        let value = s.negamax(&b, &mut hist, 4, -201, -200, 1).unwrap();
        assert_eq!(value, -200);
        assert_eq!(s.null_tries, 1);
        assert_eq!(s.null_cutoffs, 1);
        assert_eq!(hist, vec![b.clone()]);
        assert!(!s.in_null_probe);
        assert_eq!(s.pv_lines[1].len(), 0);
        let pawn: Board = "4k3/8/4p3/3pP3/3P4/2K5/8/8 w - - 0 1".parse().unwrap();
        assert!(!s.null_eligible(&pawn, 4, -201, -200));
        let check: Board = "4r1k1/8/8/8/4K3/8/8/8 w - - 0 1".parse().unwrap();
        assert!(!s.null_eligible(&check, 4, -201, -200));
        assert!(!s.null_eligible(&b, 4, MATE - 2, MATE - 1));
    }
    #[test]
    fn aspiration_recovers_high_low_and_preserves_previous_on_stop() {
        let b = Board::default();
        let mv = legal_moves(&b)[0];
        for threads in [1, 3] {
            for center in [-5000, 0, 5000] {
                let seed = SearchResult {
                    mv: Some(mv),
                    score: center,
                    depth: 3,
                    nodes: 0,
                    qnodes: 0,
                    upper_bound: false,
                    pv: PvLine::single(mv),
                };
                let make = |aspiration| {
                    let mut s = Search::new(
                        Mode::Material,
                        4,
                        None,
                        None,
                        Arc::new(AtomicBool::new(false)),
                        true,
                        true,
                    )
                    .with_threads(threads)
                    .with_seed(Some(seed));
                    s.aspiration = aspiration;
                    s.lmr = false;
                    s.null_pruning = false;
                    s.futility = false;
                    s
                };
                let mut a = make(true);
                let mut c = make(false);
                let actual = a.run(&b, &[], |_| {});
                let expected = c.run(&b, &[], |_| {});
                assert_eq!(
                    (actual.score, actual.depth),
                    (expected.score, expected.depth)
                );
                assert_eq!(a.aspiration_tries, 1);
                assert_eq!(a.aspiration_low, u64::from(center > 0));
                assert_eq!(a.aspiration_high, u64::from(center < 0));
                let mut stopped = make(true);
                stopped.node_limit = Some(1);
                let last = stopped.run(&b, &[], |_| {});
                assert_eq!((last.depth, last.score), (seed.depth, seed.score));
            }
        }
    }
    #[test]
    fn lmr_reduces_late_quiets_but_preserves_forced_evasions() {
        let b = Board::default();
        let mut s = Search::new(
            Mode::Material,
            3,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        s.lmr = true;
        // All opening moves fail below this deliberately high bound; LMR is exercised.
        let score = s
            .negamax(&b, &mut vec![b.clone()], 3, 999, 1000, 1)
            .unwrap();
        assert!(score < 1000);
        assert!(s.lmr_tried > 0);
        // Under a mate bound, LMR is disabled throughout this shallow search.
        let mut mate = Search::new(
            Mode::Material,
            3,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        mate.lmr = true;
        let _ = mate
            .negamax(&b, &mut vec![b.clone()], 3, MATE - 2, MATE - 1, 1)
            .unwrap();
        assert_eq!(mate.lmr_tried, 0);
        let checked: Board = "4r1k1/8/8/8/4K3/8/8/8 w - - 0 1".parse().unwrap();
        assert!(!checked.checkers().is_empty());
        assert!(legal_moves(&checked).len() > 4);
        let mut evasion = Search::new(
            Mode::Material,
            3,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        evasion.lmr = true;
        let _ = evasion
            .negamax(&checked, &mut vec![checked.clone()], 3, 999, 1000, 1)
            .unwrap();
        assert_eq!(evasion.lmr_tried, 0);
    }
    #[test]
    fn lazy_preferred_uses_cutoff_and_searches_remainder() {
        let b = Board::default();
        let pref = legal_moves(&b)[0];
        for beta in [-200, 200] {
            let mut a = Search::new(
                Mode::Material,
                2,
                None,
                None,
                Arc::new(AtomicBool::new(false)),
                true,
                true,
            );
            let mut c = Search::new(
                Mode::Material,
                2,
                None,
                None,
                Arc::new(AtomicBool::new(false)),
                true,
                true,
            );
            c.lazy_preferred = false;
            a.preferred.insert(b.hash(), pref);
            c.preferred.insert(b.hash(), pref);
            let x = a
                .negamax(&b, &mut vec![b.clone()], 2, beta - 1, beta, 1)
                .unwrap();
            let y = c
                .negamax(&b, &mut vec![b.clone()], 2, beta - 1, beta, 1)
                .unwrap();
            assert_eq!(x, y);
            assert!(a.lazy_preferred_tried >= 1);
            if beta < 0 {
                assert!(a.lazy_preferred_cutoffs >= 1);
            } else {
                assert_eq!(a.lazy_preferred_cutoffs, 0);
            }
        }
    }
    #[test]
    fn lazy_preferred_agrees_with_eager_exact_search() {
        let b: Board = "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 2 4"
            .parse()
            .unwrap();
        let mut a = Search::new(
            Mode::Seirawan,
            5,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        let mut c = Search::new(
            Mode::Seirawan,
            5,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        c.lazy_preferred = false;
        let a = a.run(&b, &[b.clone()], |_| {});
        let c = c.run(&b, &[b.clone()], |_| {});
        assert_eq!(
            (a.depth, a.score, a.upper_bound),
            (c.depth, c.score, c.upper_bound)
        );
    }
    #[test]
    fn check_only_proof_perpetual_and_limits() {
        let b: Board = "3r2k1/5r2/p1N1pq2/P5pp/1PP1R3/R2P2P1/5P1P/2Q3K1 w - - 3 62"
            .parse()
            .unwrap();
        let capture = cozy_chess::util::parse_uci_move(&b, "c6d8").unwrap();
        let mut s = Search::new(
            Mode::Seirawan,
            5,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        assert!(s.root_bound_proven(&b, &[b.clone()], capture));
        assert!(s.nodes <= ROOT_PROOF_NODES as u64);
        let mut child = b.clone();
        child.play_unchecked(capture);
        let mut history = vec![b.clone(), child.clone()];
        let mut budget = 1;
        assert!(!s.check_only_proof(
            &child,
            &mut history,
            Color::Black,
            ROOT_PROOF_PLIES,
            &mut budget
        ));
        assert_eq!(history, vec![b.clone(), child.clone()]);
        let mut budget = ROOT_PROOF_NODES;
        assert!(!s.check_only_proof(&child, &mut history, Color::Black, 0, &mut budget));
        // A positive proof must not be manufactured when the clock expired.
        s.stop.store(true, Ordering::Relaxed);
        assert!(!s.check_only_proof(
            &child,
            &mut history,
            Color::Black,
            ROOT_PROOF_PLIES,
            &mut budget
        ));
    }
    #[test]
    fn check_only_proof_all_evasions_and_draw_history() {
        let b: Board = "7k/8/8/8/8/8/4Q3/4K3 w - - 0 1".parse().unwrap();
        // A check is not by itself a proof: after a harmless checking line
        // the checked king can flee; a proof needs every legal defense.
        let mut s = Search::new(
            Mode::Seirawan,
            3,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        let mut path = vec![b.clone()];
        let mut budget = 128;
        assert!(!s.check_only_proof(&b, &mut path, Color::White, 1, &mut budget));
        // Exact threefold repetition is a proof of at least draw, but
        // merely seeing the same position twice is not.
        let mut root = Board::default();
        let mut hist = vec![root.clone()];
        for mv in ["g1f3", "g8f6", "f3g1", "f6g8"].repeat(1) {
            root.play_unchecked(cozy_chess::util::parse_uci_move(&root, mv).unwrap());
            hist.push(root.clone());
        }
        let mut budget = 64;
        assert!(!s.check_only_proof(&root, &mut hist, Color::White, 0, &mut budget));
        for mv in ["g1f3", "g8f6", "f3g1", "f6g8"] {
            root.play_unchecked(cozy_chess::util::parse_uci_move(&root, mv).unwrap());
            hist.push(root.clone());
        }
        assert!(s.check_only_proof(&root, &mut hist, Color::White, 0, &mut budget));
        let mut no_history = vec![root.clone()];
        assert!(!s.check_only_proof(&root, &mut no_history, Color::White, 0, &mut budget));
    }
    #[test]
    fn interrupted_rescue_reports_bound_or_keeps_prior_completed_alternative() {
        let b: Board = "3r2k1/5r2/p1N1pq2/P5pp/1PP1R3/R2P2P1/5P1P/2Q3K1 w - - 3 62"
            .parse()
            .unwrap();
        let bad = cozy_chess::util::parse_uci_move(&b, "c6d8").unwrap();
        let safe = cozy_chess::util::parse_uci_move(&b, "c1e3").unwrap();
        let mut s = Search::new(
            Mode::Seirawan,
            5,
            None,
            None,
            Arc::new(AtomicBool::new(true)),
            true,
            true,
        );
        s.root_proofs.insert(bad, true);
        let candidate = SearchResult {
            mv: Some(bad),
            score: 10,
            depth: 5,
            nodes: 0,
            qnodes: 0,
            upper_bound: false,
            pv: PvLine::single(bad),
        };
        let fallback = SearchResult {
            mv: Some(safe),
            score: 50,
            depth: 4,
            pv: PvLine::single(safe),
            ..candidate
        };
        let r = s.rescue_root(&b, &[b.clone()], candidate, fallback);
        assert_eq!(r.mv, Some(safe));
        assert_eq!(r.depth, 4);
        assert!(!r.upper_bound);
        let no_previous = SearchResult {
            depth: 0,
            score: 0,
            ..candidate
        };
        let r = s.rescue_root(&b, &[b.clone()], candidate, no_previous);
        assert_eq!(r.mv, Some(bad));
        assert_eq!(r.score, 0);
        assert!(r.upper_bound);
    }

    #[test]
    fn root_proof_rescues_historical_perpetual() {
        let b: Board = "3r2k1/5r2/p1N1pq2/P5pp/1PP1R3/R2P2P1/5P1P/2Q3K1 w - - 3 62"
            .parse()
            .unwrap();
        for threads in [1, 3] {
            let mut s = Search::new(
                Mode::Seirawan,
                5,
                None,
                None,
                Arc::new(AtomicBool::new(false)),
                true,
                true,
            )
            .with_threads(threads)
            .with_table(Some(Arc::new(Table::new(16))));
            let result = s.run(&b, &[b.clone()], |_| {});
            assert!(result.mv.is_some_and(|m| b.is_legal(m)));
            assert_ne!(uci_move(&b, result.mv.unwrap()), "c6d8");
            assert!(result.score > 0 && !result.upper_bound);
            assert!(s
                .root_proofs
                .iter()
                .any(|(&m, &proved)| proved && uci_move(&b, m) == "c6d8"));
        }
    }
    #[test]
    fn principal_variations_are_legal_and_full_on_quiet_root() {
        let b = Board::default();
        for threads in [1, 3] {
            for hash in [0, 16] {
                let table = (hash != 0).then(|| Arc::new(Table::new(hash)));
                let mut s = Search::new(
                    Mode::Seirawan,
                    4,
                    None,
                    None,
                    Arc::new(AtomicBool::new(false)),
                    true,
                    true,
                )
                .with_threads(threads)
                .with_table(table);
                let r = s.run(&b, &[b.clone()], |r| {
                    let mut next = b.clone();
                    assert_eq!(r.pv.iter().next(), r.mv);
                    for m in r.pv.iter() {
                        assert!(next.is_legal(m), "invalid PV at depth {}", r.depth);
                        next.play_unchecked(m);
                    }
                    assert_eq!(
                        r.pv.len(),
                        r.depth,
                        "incomplete opening PV at depth {}",
                        r.depth
                    );
                });
                assert_eq!(r.pv.len(), 4);
            }
        }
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
