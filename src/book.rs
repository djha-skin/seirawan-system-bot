//! Deliberately small local opening repertoire. No network lookup during play.
use cozy_chess::{util::parse_uci_move, Board, Move};
use std::collections::HashMap;

const LEGACY_MAX_BOOK_PLIES: usize = 12;
pub const MAX_BOOK_PLIES: usize = 16;
const LINES: &str = include_str!("openings.tsv");
const EXTRA: &str = include_str!("openings-expanded.tsv");

struct Choice {
    board: Board,
    mv: Move,
    name: &'static str,
}

pub struct Book {
    choices: HashMap<(u64, u16), Choice>,
}

impl Book {
    fn legacy() -> Self {
        let mut choices = HashMap::new();
        for line in LINES
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            let (name, moves) = line.split_once('\t').expect("opening row");
            let mut board = Board::default();
            for (i, uci) in moves.split_whitespace().enumerate() {
                assert!(i < LEGACY_MAX_BOOK_PLIES);
                let mv = parse_uci_move(&board, uci).expect("opening notation");
                assert!(board.is_legal(mv), "invalid opening {name}: {uci}");
                choices
                    .entry((board.hash(), board.fullmove_number()))
                    .or_insert_with(|| Choice {
                        board: board.clone(),
                        mv,
                        name,
                    });
                board.play_unchecked(mv);
            }
        }
        Self { choices }
    }

    pub fn new() -> Self {
        let mut book = Self::legacy();
        // The prefix supplies a legal board and fullmove number, not new
        // book choices. Only the explicitly screened final move is added.
        for line in EXTRA.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
            let (name, path) = line.split_once('\t').expect("expanded opening row");
            let mut board = Board::default();
            let mut moves = path.split_whitespace().peekable();
            for i in 0.. {
                let notation = moves.next().expect("nonempty expanded path");
                assert!(i < MAX_BOOK_PLIES);
                let mv = parse_uci_move(&board, notation).expect("expanded opening notation");
                assert!(board.is_legal(mv), "invalid expanded opening {name}: {notation}");
                if moves.peek().is_none() {
                    book.choices.entry((board.hash(), board.fullmove_number())).or_insert_with(|| Choice { board, mv, name });
                    break;
                }
                board.play_unchecked(mv);
            }
        }
        book
    }

    pub fn lookup(&self, board: &Board) -> Option<(Move, &'static str)> {
        let choice = self.choices.get(&(board.hash(), board.fullmove_number()))?;
        (choice.board.same_position(board) && board.is_legal(choice.mv))
            .then_some((choice.mv, choice.name))
    }
}

/// A game uses the opening clock only until its first actual search.
/// Anchor once at the real remaining clock, including increments saved in book.
#[derive(Default)]
pub struct DeferredClock {
    anchor: Option<(u16, Option<u64>)>,
}

impl DeferredClock {
    pub fn started(&self) -> bool {
        self.anchor.is_some()
    }

    pub fn start_or_continue(
        &mut self,
        move_number: u16,
        remaining: Option<u64>,
        fallback: Option<u64>,
    ) -> (Option<u64>, u16) {
        let (start, base) = *self
            .anchor
            .get_or_insert((move_number, remaining.or(fallback)));
        (base, move_number.saturating_sub(start).saturating_add(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repertoire_has_legal_classical_moves_and_ends() {
        let book = Book::new();
        assert!(book.choices.len() > 70);
        let mut board = Board::default();
        let mut count = 0;
        while let Some((mv, _)) = book.lookup(&board) {
            assert!(board.is_legal(mv));
            board.play_unchecked(mv);
            count += 1;
            assert!(count <= MAX_BOOK_PLIES);
        }
        assert!(count >= 8);
        let mut b = Board::default();
        b.play_unchecked(parse_uci_move(&b, "a2a3").unwrap());
        assert!(book.lookup(&b).is_none());
    }

    #[test]
    fn expanded_book_preserves_legacy_and_exact_paths() {
        let legacy = Book::legacy();
        let book = Book::new();
        for c in legacy.choices.values() {
            assert_eq!(book.lookup(&c.board), Some((c.mv, c.name)));
        }
        let mut added = 0;
        for line in EXTRA.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
            let (name, path) = line.split_once('\t').unwrap();
            let moves: Vec<_> = path.split_whitespace().collect();
            let mut board = Board::default();
            for mv in &moves[..moves.len() - 1] {
                let mv = parse_uci_move(&board, mv).unwrap();
                assert!(board.is_legal(mv));
                board.play_unchecked(mv);
            }
            let mv = parse_uci_move(&board, moves.last().unwrap()).unwrap();
            assert!(board.is_legal(mv));
            assert!(legacy.lookup(&board).is_none());
            assert_eq!(book.lookup(&board), Some((mv, name)));
            added += 1;
        }
        assert_eq!(book.choices.len(), legacy.choices.len() + added);
    }

    #[test]
    fn anchor_uses_actual_clock_once_and_resets_per_game() {
        let mut clock = DeferredClock::default();
        assert!(!clock.started());
        assert_eq!(
            clock.start_or_continue(7, Some(315000), Some(300000)),
            (Some(315000), 1)
        );
        assert_eq!(
            clock.start_or_continue(8, Some(304000), Some(300000)),
            (Some(315000), 2)
        );
        assert_eq!(
            clock.start_or_continue(26, Some(100000), Some(300000)),
            (Some(315000), 20)
        );
        clock = DeferredClock::default();
        assert_eq!(
            clock.start_or_continue(1, None, Some(300000)),
            (Some(300000), 1)
        );
    }
}
