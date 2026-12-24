//! Deliberately small local opening repertoire. No network lookup during play.
use cozy_chess::{util::parse_uci_move, Board, Move};
use std::collections::HashMap;

pub const MAX_BOOK_PLIES: usize = 12;
const LINES: &str = include_str!("openings.tsv");

struct Choice {
    board: Board,
    mv: Move,
    name: &'static str,
}

pub struct Book {
    choices: HashMap<(u64, u16), Choice>,
}

impl Book {
    pub fn new() -> Self {
        let mut choices = HashMap::new();
        for line in LINES
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            let (name, moves) = line.split_once('\t').expect("opening row");
            let mut board = Board::default();
            for (i, uci) in moves.split_whitespace().enumerate() {
                assert!(i < MAX_BOOK_PLIES);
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
