//! Fixed-size, sharded transposition table. No lock is held during recursion.
use crate::{eval::Mode, search::MATE};
use cozy_chess::{Board, Move};
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Mutex,
};

const SHARDS: usize = 64;
#[cfg(feature = "tt-cluster-experiment")]
const WAYS: usize = 4;
#[cfg(not(feature = "tt-cluster-experiment"))]
const WAYS: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    Exact,
    Lower,
    Upper,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    position: u64,
    history: u64,
    halfmove: u8,
    mode: Mode,
    quiescence: bool,
}

fn mix(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58476d1ce4e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

impl Key {
    pub fn new(board: &Board, history: &[Board], mode: Mode, quiescence: bool) -> Self {
        let halfmove = board.halfmove_clock();
        // Repetition depends on the multiset of positions since the last
        // irreversible move (side to move is in the hash). Counting duplicate
        // positions by addition, not XOR, distinguishes repeat occurrences.
        // Exact FEN/EP hashes are conservative for legally equivalent EP states.
        let mut context = 0u64;
        if halfmove != 0 {
            for p in history.iter().rev().take(halfmove as usize + 1) {
                context = context.wrapping_add(mix(p.hash()));
            }
        }
        Self {
            position: board.hash(),
            history: context,
            halfmove,
            mode,
            quiescence,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub key: Key,
    pub depth: u8,
    pub bound: Bound,
    score: i32,
    pub mv: Option<Move>,
    pub generation: u32,
}

impl Entry {
    pub fn new(
        key: Key,
        depth: usize,
        bound: Bound,
        value: i32,
        mv: Option<Move>,
        generation: u32,
        ply: usize,
    ) -> Self {
        // Mate scores encode distance from the current root. Normalize them
        // to distance from the cached node so reuse at another ply is correct.
        let score = if value > MATE - 1000 {
            value + ply as i32
        } else if value < -MATE + 1000 {
            value - ply as i32
        } else {
            value
        };
        Self {
            key,
            depth: depth as u8,
            bound,
            score,
            mv,
            generation,
        }
    }

    pub fn score(self, ply: usize) -> i32 {
        if self.score > MATE - 1000 {
            self.score - ply as i32
        } else if self.score < -MATE + 1000 {
            self.score + ply as i32
        } else {
            self.score
        }
    }

    pub fn cutoff(self, key: Key, depth: usize, alpha: i32, beta: i32, ply: usize) -> Option<i32> {
        // Match the requested remaining depth exactly to preserve the
        // depth-limited reference score even when a deeper entry exists.
        if self.key != key || self.depth as usize != depth {
            return None;
        }
        let score = self.score(ply);
        match self.bound {
            Bound::Exact => Some(score),
            Bound::Lower if score >= beta => Some(score),
            Bound::Upper if score <= alpha => Some(score),
            _ => None,
        }
    }
}

pub struct Table {
    shards: Vec<Mutex<Vec<Option<Entry>>>>,
    per_shard: usize,
    generation: AtomicU32,
}

impl Table {
    pub fn new(mib: usize) -> Self {
        let per_shard = ((mib.max(1) * 1024 * 1024)
            / (SHARDS * WAYS * std::mem::size_of::<Option<Entry>>()))
        .max(1);
        let shards = (0..SHARDS)
            .map(|_| Mutex::new(vec![None; per_shard * WAYS]))
            .collect();
        Self {
            shards,
            per_shard,
            generation: AtomicU32::new(0),
        }
    }

    pub fn next_generation(&self) -> u32 {
        self.generation
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1)
    }

    fn index(&self, position: u64) -> (usize, usize) {
        let hash = mix(position);
        (
            (hash as usize) % SHARDS,
            (((hash >> 6) as usize) % self.per_shard) * WAYS,
        )
    }

    pub fn probe(&self, key: Key) -> Option<Entry> {
        self.probe_impl(key, None)
    }
    pub fn probe_for_depth(&self, key: Key, depth: usize) -> Option<Entry> {
        self.probe_impl(key, Some(depth))
    }
    fn probe_impl(&self, key: Key, depth: Option<usize>) -> Option<Entry> {
        let (shard, slot) = self.index(key.position);
        let shard = self.shards[shard].lock().unwrap();
        // Even if draw history differs, a move from the same board is
        // useful for ordering. Cutoff separately requires the complete key.
        let compatible = |e: &Entry| {
            e.key.position == key.position
                && e.key.mode == key.mode
                && e.key.quiescence == key.quiescence
        };
        #[cfg(not(feature = "tt-cluster-experiment"))]
        {
            let _ = depth;
            shard[slot].filter(compatible)
        }
        #[cfg(feature = "tt-cluster-experiment")]
        {
            shard[slot..slot + WAYS]
                .iter()
                .flatten()
                .copied()
                .filter(compatible)
                .max_by_key(|e| {
                    (
                        // An exact context+requested depth is eligible for a cutoff.
                        e.key == key && depth == Some(e.depth as usize),
                        e.key == key,
                        e.depth,
                        e.bound == Bound::Exact,
                        e.generation,
                    )
                })
        }
    }

    pub fn store(&self, entry: Entry) {
        let (shard, slot) = self.index(entry.key.position);
        let mut shard = self.shards[shard].lock().unwrap();
        #[cfg(not(feature = "tt-cluster-experiment"))]
        {
            let replace = match shard[slot] {
                None => true,
                Some(old) => {
                    (old.key != entry.key && old.generation != entry.generation)
                        || entry.depth > old.depth
                        || (entry.depth == old.depth
                            && (entry.bound == Bound::Exact || old.bound != Bound::Exact))
                }
            };
            if replace {
                shard[slot] = Some(entry);
            }
        }
        #[cfg(feature = "tt-cluster-experiment")]
        {
            let bucket = &mut shard[slot..slot + WAYS];
            // Preserve separate depths and complete history keys. For same
            // key+depth never let a one-sided bound displace an exact score.
            if let Some(i) = bucket
                .iter()
                .position(|x| x.is_some_and(|e| e.key == entry.key && e.depth == entry.depth))
            {
                if bucket[i].unwrap().bound != Bound::Exact || entry.bound == Bound::Exact {
                    bucket[i] = Some(entry);
                }
                return;
            }
            if let Some(i) = bucket.iter().position(Option::is_none) {
                bucket[i] = Some(entry);
                return;
            }
            let now = self.generation.load(Ordering::Relaxed);
            let utility = |e: Entry| {
                let elapsed = now.wrapping_sub(e.generation);
                let age = if elapsed > u32::MAX / 2 {
                    0
                } else {
                    elapsed.min(64) as i32
                };
                // Depth is a proxy for work avoided, exact bounds are more
                // broadly reusable, and stale entries gradually lose value.
                let age_weight = if cfg!(feature = "tt-recent-experiment") {
                    8
                } else {
                    4
                };
                4 * e.depth as i32 + 2 * i32::from(e.bound == Bound::Exact) - age_weight * age
            };
            let (victim, value) = bucket
                .iter()
                .enumerate()
                .map(|(i, e)| (i, utility(e.unwrap())))
                .min_by_key(|(_, v)| *v)
                .unwrap();
            // Recent policy always admits the new result, while protected
            // policy refuses shallow entries if even the weakest is stronger.
            if cfg!(feature = "tt-recent-experiment") || utility(entry) >= value {
                bucket[victim] = Some(entry);
            }
        }
    }

    pub fn clear(&self) {
        for shard in &self.shards {
            shard.lock().unwrap().fill(None);
        }
        self.generation.store(0, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "tt-cluster-experiment")]
    #[test]
    fn bucket_retains_depths_and_contexts_under_fixed_memory() {
        let t = Table::new(1);
        assert!(
            t.shards.len() * t.per_shard * WAYS * std::mem::size_of::<Option<Entry>>()
                <= 1024 * 1024
        );
        let b = Board::default();
        let key = Key::new(&b, &[b.clone()], Mode::Five, true);
        let gen = t.next_generation();
        let other = Key { history: 7, ..key };
        for (k, depth, value) in [(key, 2, 20), (key, 4, 40), (key, 6, 60), (other, 4, 90)] {
            t.store(Entry::new(k, depth, Bound::Exact, value, None, gen, 0));
        }
        for (k, depth, value) in [(key, 2, 20), (key, 4, 40), (key, 6, 60), (other, 4, 90)] {
            assert_eq!(
                t.probe_for_depth(k, depth)
                    .unwrap()
                    .cutoff(k, depth, -MATE, MATE, 0),
                Some(value)
            );
        }
        t.store(Entry::new(key, 4, Bound::Lower, 99, None, gen, 0));
        assert_eq!(
            t.probe_for_depth(key, 4)
                .unwrap()
                .cutoff(key, 4, -MATE, MATE, 0),
            Some(40)
        );
        let other_context = Key { history: 17, ..key };
        assert!(t
            .probe_for_depth(other_context, 4)
            .unwrap()
            .cutoff(other_context, 4, -MATE, MATE, 0)
            .is_none());
        // Same bucket, different position; never return collision as a hit.
        let start = t.index(key.position);
        let mut collision = Key {
            position: key.position.wrapping_add(1),
            ..key
        };
        while t.index(collision.position) != start {
            collision.position = collision.position.wrapping_add(1);
        }
        assert!(t.probe(collision).is_none());
        t.store(Entry::new(collision, 1, Bound::Lower, 10, None, gen, 0));
        if cfg!(feature = "tt-recent-experiment") {
            assert!(t.probe(collision).is_some());
        } else {
            assert!(t.probe(collision).is_none());
        }
        let gen = (0..10).map(|_| t.next_generation()).last().unwrap();
        t.store(Entry::new(collision, 1, Bound::Exact, 10, None, gen, 0));
        assert_eq!(
            t.probe_for_depth(collision, 1)
                .unwrap()
                .cutoff(collision, 1, -MATE, MATE, 0),
            Some(10)
        );
    }

    use super::*;
    #[test]
    fn score_bounds_and_mate_distance() {
        let b = Board::default();
        let k = Key::new(&b, &[b.clone()], Mode::Five, true);
        let e = Entry::new(k, 3, Bound::Exact, MATE - 9, None, 1, 4);
        assert_eq!(e.cutoff(k, 3, -MATE, MATE, 2), Some(MATE - 7));
        assert_eq!(e.cutoff(k, 2, -MATE, MATE, 2), None);
        let e = Entry::new(k, 3, Bound::Lower, 20, None, 1, 0);
        assert_eq!(e.cutoff(k, 3, -30, 20, 0), Some(20));
        assert_eq!(e.cutoff(k, 3, -30, 21, 0), None);
        let e = Entry::new(k, 3, Bound::Upper, -20, None, 1, 0);
        assert_eq!(e.cutoff(k, 3, -20, 30, 0), Some(-20));
        assert_eq!(e.cutoff(k, 3, -21, 30, 0), None);
        let e = Entry::new(k, 3, Bound::Exact, -MATE + 9, None, 1, 4);
        assert_eq!(e.cutoff(k, 3, -MATE, MATE, 2), Some(-MATE + 7));
    }
    #[test]
    fn repetition_and_halfmove_context_are_not_interchangeable() {
        let mut b = Board::default();
        let mut history = vec![b.clone()];
        for m in ["g1f3", "g8f6", "f3g1", "f6g8"].repeat(2) {
            b.play_unchecked(cozy_chess::util::parse_uci_move(&b, m).unwrap());
            history.push(b.clone());
        }
        let k = Key::new(&b, &history, Mode::Five, true);
        let short = Key::new(&b, &[b.clone()], Mode::Five, true);
        let initial = Key::new(&Board::default(), &[Board::default()], Mode::Five, true);
        assert_ne!(k, short);
        assert_ne!(k, initial);
        let t = Table::new(1);
        t.store(Entry::new(k, 4, Bound::Exact, 0, None, 1, 0));
        assert!(t.probe(short).is_some());
        assert_eq!(
            t.probe(short).unwrap().cutoff(short, 4, -MATE, MATE, 0),
            None
        );
        t.clear();
        assert!(t.probe(k).is_none());
    }
}
