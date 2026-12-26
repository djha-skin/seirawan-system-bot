//! Speculate only on legal opponent replies. A completed search result is
//! transferable only when the entire supplied game history and board match.
use crate::{
    eval::Mode,
    search::{legal_moves, Search, SearchResult},
    tt::{Key, Table},
};
use cozy_chess::{Board, Move};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

#[derive(Clone)]
pub struct BranchResult {
    pub history: Vec<Board>,
    pub result: SearchResult,
}
impl BranchResult {
    pub fn matches(&self, board: &Board, history: &[Board]) -> bool {
        self.history.last() == Some(board) && self.history == history
    }
}
pub struct PonderJob {
    pub command: String,
    pub predicted: Board,
    pub history: Vec<Board>,
    cancel: Arc<AtomicBool>,
    worker: JoinHandle<Vec<BranchResult>>,
}
impl PonderJob {
    pub fn start(
        command: String,
        predicted: Board,
        history: Vec<Board>,
        mode: Mode,
        depth: usize,
        threads: usize,
        q: bool,
        search_options: (bool, bool),
        pruning_options: (bool, bool, bool),
        table: Option<Arc<Table>>,
    ) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        let p = predicted.clone();
        let h = history.clone();
        let worker = thread::spawn(move || {
            let mut branches = vec![h.clone()];
            // Python-chess sends the move sequence including predicted reply.
            // If a GUI supplied only a FEN, we cannot reconstruct alternatives.
            if h.len() >= 2 && threads > 1 {
                let parent = &h[h.len() - 2];
                if let Some(primary) = legal_moves(parent).into_iter().find(|&m| {
                    let mut child = parent.clone();
                    child.play_unchecked(m);
                    child == p
                }) {
                    let mut rank = Search::new(
                        mode,
                        2,
                        None,
                        Some(Duration::from_millis(100)),
                        Arc::clone(&stop),
                        q,
                        true,
                    )
                    .with_search_options(search_options.0, search_options.1)
                    .with_pruning_options(pruning_options.0, pruning_options.1)
                    .with_reverse_futility(pruning_options.2)
                    .with_table(table.clone());
                    for reply in rank.rank_replies(parent, &h[..h.len() - 1], 2) {
                        if reply == primary {
                            continue;
                        }
                        let mut alternative = h[..h.len() - 1].to_vec();
                        let mut child = parent.clone();
                        child.play_unchecked(reply);
                        alternative.push(child);
                        branches.push(alternative);
                        if branches.len() >= threads {
                            break;
                        }
                    }
                }
            }
            let count = branches.len();
            // Coordinator waits; total executing search workers <= Threads.
            let replies: Vec<_> = branches
                .iter()
                .filter_map(|h| {
                    if h.len() < 2 {
                        return None;
                    }
                    let parent = &h[h.len() - 2];
                    let target = h.last()?;
                    legal_moves(parent)
                        .into_iter()
                        .find(|&m| {
                            let mut next = parent.clone();
                            next.play_unchecked(m);
                            &next == target
                        })
                        .map(|m| crate::search::uci_move(parent, m))
                })
                .collect();
            println!(
                "info string ponder branches {} workers {} replies {}",
                count,
                threads,
                replies.join(" ")
            );
            use std::io::Write;
            let _ = std::io::stdout().flush();
            thread::scope(|scope| {
                let mut jobs = Vec::new();
                for (i, history) in branches.into_iter().enumerate() {
                    let table = table.clone();
                    let stop = Arc::clone(&stop);
                    let allotment = threads / count + usize::from(i < threads % count);
                    jobs.push(scope.spawn(move || {
                        let b = history.last().expect("ponder board");
                        let mut search = Search::new(mode, depth, None, None, stop, q, true)
                            .with_threads(allotment)
                            .with_search_options(search_options.0, search_options.1)
                            .with_pruning_options(pruning_options.0, pruning_options.1)
                            .with_reverse_futility(pruning_options.2)
                            .with_table(table);
                        let result = search.run(b, &history, |_| {});
                        BranchResult { history, result }
                    }));
                }
                jobs.into_iter().filter_map(|job| job.join().ok()).collect()
            })
        });
        Self {
            command,
            predicted,
            history,
            cancel,
            worker,
        }
    }
    pub fn finish(self) -> Vec<BranchResult> {
        self.cancel.store(true, Ordering::Relaxed);
        self.worker.join().unwrap_or_default()
    }
}

/// The primary prediction is the TT principal reply when legal. A static
/// fallback is cheap and prevents ending the pondering opportunity for book
/// moves, shallow results or a disabled transposition table.
pub fn predicted_reply(
    board: &Board,
    history: &[Board],
    mv: Move,
    mode: Mode,
    q: bool,
    table: Option<&Table>,
) -> Option<Move> {
    let mut next = board.clone();
    next.play_unchecked(mv);
    let mut nh = history.to_vec();
    if nh.last() != Some(board) {
        nh.push(board.clone());
    }
    nh.push(next.clone());
    if let Some(reply) = table
        .and_then(|t| t.probe(Key::new(&next, &nh, mode, q)))
        .and_then(|e| e.mv)
    {
        if next.is_legal(reply) {
            return Some(reply);
        }
    }
    legal_moves(&next).into_iter().max_by_key(|&reply| {
        let mut child = next.clone();
        child.play_unchecked(reply);
        -crate::eval::evaluate(&child, mode)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cozy_chess::util::parse_uci_move;
    fn push(h: &mut Vec<Board>, m: &str) {
        let mut b = h.last().unwrap().clone();
        b.play_unchecked(parse_uci_move(&b, m).unwrap());
        h.push(b);
    }
    #[test]
    fn seeds_require_full_matching_history() {
        let mut h = vec![Board::default()];
        for m in ["g1f3", "g8f6", "f3g1", "f6g8"] {
            push(&mut h, m);
        }
        let b = h.last().unwrap().clone();
        let mut s = Search::new(
            Mode::Seirawan,
            2,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        let r = s.run(&b, &h, |_| {});
        let seed = BranchResult {
            history: h.clone(),
            result: r,
        };
        assert!(seed.matches(&b, &h));
        assert!(!seed.matches(&b, &[b.clone()]));
        let mut sibling = h[..h.len() - 1].to_vec();
        push(&mut sibling, "f6h5");
        assert!(!seed.matches(sibling.last().unwrap(), &sibling));
        let mut resumed = Search::new(
            Mode::Seirawan,
            3,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        )
        .with_seed(Some(r));
        let mut fresh = Search::new(
            Mode::Seirawan,
            3,
            None,
            None,
            Arc::new(AtomicBool::new(false)),
            true,
            true,
        );
        let mut depths = Vec::new();
        let rr = resumed.run(&b, &h, |r| {
            if depths.is_empty() {
                assert_eq!(r.nodes, 0);
            }
            depths.push(r.depth);
        });
        let rf = fresh.run(&b, &h, |_| {});
        assert_eq!(rr.score, rf.score);
        assert_eq!(depths, [2, 3]);
        // Saved iterations are skipped, but changed move ordering and a cold
        // local heuristic cache can still make a deeper iteration more costly.
        assert_eq!(rr.depth, rf.depth);
    }
    #[test]
    fn speculative_positions_are_legal_and_distinct() {
        let mut h = vec![Board::default()];
        for m in ["e2e4", "e7e5"] {
            push(&mut h, m);
        }
        let predicted = h.last().unwrap().clone();
        let table = Some(Arc::new(Table::new(1)));
        let j = PonderJob::start(
            "go wtime 300000 btime 300000".into(),
            predicted.clone(),
            h.clone(),
            Mode::Seirawan,
            1,
            3,
            true,
            (true, true),
            (true, false, false),
            table,
        );
        let results = j.worker.join().unwrap();
        assert_eq!(results.len(), 3);
        assert!(results[0].matches(&predicted, &h));
        let mut hashes = std::collections::HashSet::new();
        for r in results {
            let b = r.history.last().unwrap();
            assert!(hashes.insert(b.hash()));
            assert_eq!(r.history[..h.len() - 1], h[..h.len() - 1]);
            assert!(r.result.mv.is_some_and(|m| b.is_legal(m)));
        }
    }
}
