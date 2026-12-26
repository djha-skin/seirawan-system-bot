//! Small reusable geometry context for source-backed endgame predicates.
//! Construction is cheap: no search, no tablebase, and no redundant attack
//! map. Evaluation-specific reach maps should remain borrowed from PositionInfo.
use cozy_chess::{Board, Color, File, Move, Piece, Square};

/// Named source-backed, sufficient draw proof. No claim about positions not
/// satisfying the predicate; ordinary search still applies there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndgameRule {
    WrongBishopRookPawnCorner,
    #[cfg(feature = "kpk-draw-experiment")]
    KpkRookPawnCorner,
}
impl EndgameRule {
    pub fn trace(self) -> &'static str {
        match self {
            Self::WrongBishopRookPawnCorner =>
                "wrong-colored bishop, one rook-pawn file, defending king has promotion-corner access (Seirawan, Endings 1)",
            #[cfg(feature = "kpk-draw-experiment")]
            Self::KpkRookPawnCorner => "sole rook pawn, defending king has promotion-corner access (Seirawan, Winning Chess Endings, example 14)",
        }
    }
}
pub struct EndgameContext<'a> {
    board: &'a Board,
}
impl<'a> EndgameContext<'a> {
    pub fn new(board: &'a Board) -> Self {
        Self { board }
    }
    /// Promotion square on a given file, for either side.
    pub fn promotion_square(color: Color, file: File) -> Square {
        Square::index_const(file as usize + if color == Color::White { 56 } else { 0 })
    }
    /// Optimistic king steps; obstacles, attacks and turn order require
    /// further restrictions when reasoning about an actual route.
    pub fn king_distance(&self, side: Color, target: Square) -> i32 {
        let king = self.board.king(side);
        (king.file() as i32 - target.file() as i32)
            .abs()
            .max((king.rank() as i32 - target.rank() as i32).abs())
    }
    pub fn same_square_color(a: Square, b: Square) -> bool {
        ((a.file() as usize + a.rank() as usize) & 1)
            == ((b.file() as usize + b.rank() as usize) & 1)
    }
    /// K+B+N vs K only: guide the defending king toward a corner the
    /// bishop attacks in the mating pattern. This is an optimistic distance
    /// gradient, not a win proof, forced route, or sequence of moves.
    /// Seirawan, Winning Chess Endings, ch. 1 Basic Mates.
    #[cfg(feature = "kbn-corner-experiment")]
    pub(crate) fn bishop_knight_corner(&self, side: Color) -> i32 {
        let b = self.board;
        if b.occupied().len() != 4
            || b.colored_pieces(side, Piece::Bishop).len() != 1
            || b.colored_pieces(side, Piece::Knight).len() != 1
        {
            return 0;
        }
        let bishop = b.colored_pieces(side, Piece::Bishop).into_iter().next().unwrap();
        let steps = [Square::A1, Square::A8, Square::H1, Square::H8]
            .into_iter()
            .filter(|&corner| Self::same_square_color(bishop, corner))
            .map(|corner| self.king_distance(!side, corner))
            .min()
            .unwrap();
        // Each closer king step is worth one fifth of a pawn. Existing
        // search handles stalemate, repetition, capture and 50-move rules.
        20 * (7 - steps)
    }
    /// Two opposite-colored bishops and king vs a bare king: make
    /// coordinated progress to any corner, with the attacking king close
    /// enough to help. Seirawan curriculum pp.81–83, diagrams 77–79.
    /// A positional gradient only; ordinary search handles legal moves,
    /// captures, repetition, stalemate and the fifty-move rule.
    #[cfg(feature = "kbb-corner-experiment")]
    pub(crate) fn two_bishops_corner(&self, side: Color) -> i32 {
        let b = self.board;
        let bishops = b.colored_pieces(side, Piece::Bishop);
        if b.occupied().len() != 4 || bishops.len() != 2 {
            return 0;
        }
        let mut bs = bishops.into_iter();
        if Self::same_square_color(bs.next().unwrap(), bs.next().unwrap()) {
            return 0;
        }
        let corner = [Square::A1, Square::A8, Square::H1, Square::H8]
            .into_iter().map(|s| self.king_distance(!side, s)).min().unwrap();
        let king_gap = self.king_distance(side, b.king(!side));
        // Reuse the KBNK corner scale and existing active-king scale
        // rather than fit to the three repeated positions.
        20 * (7 - corner) + 10 * (7 - king_gap)
    }
    /// Practical root ordering for equal theoretical draws only. Preserve
    /// material instead of immediately giving away the advanced pawn; as
    /// defender, prefer a proven safe child. This changes ordering, never
    /// the numerical score or an unknown position's ranking.
    pub(crate) fn practical_root_rank(&self, mv: Move) -> u8 {
        let b = self.board;
        let pawn = b.pieces(Piece::Pawn).into_iter().next().unwrap();
        let attacker = b.color_on(pawn).unwrap();
        let mut child = b.clone();
        child.play_unchecked(mv);
        if b.side_to_move() == attacker {
            if mv.promotion.is_some() {
                return 0;
            }
            let has_moves = child.generate_moves(|_| true);
            let can_capture = child.generate_moves(|group| {
                group.into_iter().any(|r| child.colors(attacker).has(r.to))
            });
            if can_capture {
                1
            } else if !has_moves {
                2
            } else {
                3
            }
        } else if crate::eval::insufficient(&child) {
            2
        } else if EndgameContext::new(&child).proved_draw().is_some() {
            1
        } else {
            0
        }
    }
    /// Seirawan describes the wrong-bishop rook-pawn draw in his authored
    /// essay "Seirawan Chess Endings 1" (orthodox-chess comparison):
    /// https://www.seirawanchess.com/articles.html
    ///
    /// Sufficient, deliberately narrow condition: one side has one bishop
    /// and pawns on only one rook file; other side has only its king.
    /// The bishop cannot attack the promotion corner. In that corner or
    /// one king step away, the defender prevents the attacking king from
    /// occupying any square which attacks the corner (all adjacent
    /// neighbors are mutually adjacent). It can return to the corner or
    /// capture an unsupported promoted piece there. If all escape moves
    /// disappear while in the corner, stalemate. No lookup table is used.
    pub fn proved_draw(&self) -> Option<EndgameRule> {
        let b = self.board;
        let pawns = b.pieces(Piece::Pawn);
        let bishops = b.pieces(Piece::Bishop);
        // Exact K+P vs K only. In Example 14 the attacking king cannot
        // cover the rook-pawn promotion corner. A defender within one king
        // step can occupy it; all corner-neighbor squares touch one another,
        // so the attacking king cannot prevent access. A front blockade
        // on other files is deliberately not an automatic draw.
        #[cfg(feature = "kpk-draw-experiment")]
        if pawns.len() == 1 && b.occupied() == pawns | b.pieces(Piece::King) {
            let pawn = pawns.into_iter().next().unwrap();
            let side = b.color_on(pawn).unwrap();
            let corner = Self::promotion_square(side, pawn.file());
            if (pawn.file() == File::A || pawn.file() == File::H)
                && self.king_distance(!side, corner) <= 1
                && !cozy_chess::get_king_moves(b.king(side)).has(b.king(!side))
            {
                return Some(EndgameRule::KpkRookPawnCorner);
            }
        }
        #[cfg(not(feature = "minor-fortress-experiment"))]
        {
            let _ = bishops;
            return None;
        }
        #[cfg(feature = "minor-fortress-experiment")]
        {
            if pawns.is_empty()
                || bishops.len() != 1
                || b.occupied() != pawns | bishops | b.pieces(Piece::King)
            {
                return None;
            }
            let bishop = bishops.into_iter().next().unwrap();
            let side = b.color_on(bishop).unwrap();
            if pawns != b.colored_pieces(side, Piece::Pawn) {
                return None;
            }
            let file = if pawns.0 & !0x0101010101010101 == 0 {
                File::A
            } else if pawns.0 & !0x8080808080808080 == 0 {
                File::H
            } else {
                return None;
            };
            let corner = Self::promotion_square(side, file);
            if Self::same_square_color(bishop, corner) || self.king_distance(!side, corner) > 1 {
                return None;
            }
            Some(EndgameRule::WrongBishopRookPawnCorner)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "kbn-corner-experiment")]
    #[test]
    fn bishop_knight_corner_matches_bishop_color_and_material_scope() {
        let dark_wrong: Board = "k7/8/2K5/3N4/8/8/8/2B5 w - - 0 1".parse().unwrap();
        let dark_near: Board = "1k6/8/3K4/4N3/8/8/8/2B5 w - - 0 1".parse().unwrap();
        let dark_right: Board = "7k/8/5K2/4N3/8/8/3B4/8 w - - 0 1".parse().unwrap();
        let light_wrong: Board = "7k/8/5K2/4N3/8/8/8/5B2 w - - 0 1".parse().unwrap();
        let dark_wrong_black: Board = "2b5/8/8/8/3n4/2k5/8/K7 b - - 0 1".parse().unwrap();
        let wrong_defender_turn: Board = "k7/8/2K5/3N4/8/8/8/2B5 b - - 0 1".parse().unwrap();
        let score = |b: &Board, side| EndgameContext::new(b).bishop_knight_corner(side);
        assert_eq!(score(&dark_wrong, Color::White), 0);
        assert_eq!(score(&dark_near, Color::White), 20);
        assert_eq!(score(&dark_right, Color::White), 140);
        assert_eq!(score(&light_wrong, Color::White), 0);
        assert_eq!(score(&dark_wrong_black, Color::Black), 0);
        assert_eq!(score(&wrong_defender_turn, Color::White), 0);
        assert_eq!(score(&dark_right, Color::Black), 0);
        for fen in [
            "7k/8/5K2/4N3/8/8/P2B4/8 w - - 0 1",
            "7k/8/5K2/4B3/8/8/3B4/8 w - - 0 1",
            "7k/8/5K2/4n3/8/8/3B4/8 w - - 0 1",
        ] {
            let b: Board = fen.parse().unwrap();
            assert_eq!(score(&b, Color::White), 0);
            assert_eq!(score(&b, Color::Black), 0);
        }
    }
    #[cfg(feature = "kbb-corner-experiment")]
    #[test]
    fn two_bishops_corner_only_opposite_colors_and_bare_king() {
        let source: Board = "8/8/8/3k4/8/8/8/2B1KB2 w - - 0 1".parse().unwrap();
        let near: Board = "7k/8/5K2/8/4B3/8/3B4/8 w - - 0 1".parse().unwrap();
        let source_mirror: Board = "2b1kb2/8/8/8/3K4/8/8/8 b - - 0 1".parse().unwrap();
        let s = |b: &Board, side| EndgameContext::new(b).two_bishops_corner(side);
        assert!(s(&near, Color::White) > s(&source, Color::White));
        assert_eq!(s(&source, Color::White), s(&source_mirror, Color::Black));
        assert_eq!(s(&source, Color::Black), 0);
        for fen in [
            "8/8/8/3k4/8/8/8/1Q2K3 w - - 0 1",
            "8/8/8/3k4/8/8/8/R3K3 w - - 0 1",
            "8/8/8/3k4/8/5N2/8/2B1K3 w - - 0 1",
            "8/8/8/3k4/8/8/8/B1B1KB2 w - - 0 1",
            "8/8/8/3k4/8/8/P7/2B1KB2 w - - 0 1",
            "8/8/8/3k4/8/8/8/B1B1K3 w - - 0 1",
        ] {
            let b: Board = fen.parse().unwrap();
            assert_eq!(s(&b, Color::White), 0, "{fen}");
        }
    }

    #[cfg(feature = "kpk-draw-experiment")]
    #[test]
    fn kpk_corner_guard_matches_independent_state_count() {
        use cozy_chess::{get_king_moves, BoardBuilder};
        let mut matches = [[0u32; 2]; 2];
        for side in [Color::White, Color::Black] {
            for file in [File::A, File::H] {
                let corner = EndgameContext::promotion_square(side, file);
                let safe = get_king_moves(corner) | corner.bitboard();
                for rank in 1..7 {
                    let pawn = Square::index_const(rank * 8 + file as usize);
                    for own_king in Square::ALL {
                        if own_king == pawn {
                            continue;
                        }
                        for other_king in Square::ALL {
                            if other_king == pawn || other_king == own_king {
                                continue;
                            }
                            for turn in [side, !side] {
                                let mut builder = BoardBuilder::empty();
                                builder.board[pawn as usize] = Some((Piece::Pawn, side));
                                builder.board[own_king as usize] = Some((Piece::King, side));
                                builder.board[other_king as usize] = Some((Piece::King, !side));
                                builder.side_to_move = turn;
                                let Ok(b) = builder.build() else {
                                    continue;
                                };
                                let matched = EndgameContext::new(&b).proved_draw()
                                    == Some(EndgameRule::KpkRookPawnCorner);
                                assert_eq!(
                                    matched,
                                    safe.has(other_king)
                                        && !get_king_moves(own_king).has(other_king)
                                );
                                if matched {
                                    matches[side as usize][usize::from(turn != side)] += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        // Independent offline reference computed all 331352 canonical
        // legal KPK states, including these exact 5014 matches per color.
        assert_eq!(matches, [[2394, 2620], [2394, 2620]]);
    }

    #[cfg(feature = "kpk-draw-experiment")]
    #[test]
    fn kpk_draw_guard_and_mirror() {
        for fen in [
            "7k/8/6K1/7P/8/8/8/8 b - - 0 1",
            "7k/8/6K1/7P/8/8/8/8 w - - 0 1",
            "8/8/8/8/7p/6k1/8/7K w - - 0 1",
            "1k6/8/K7/P7/8/8/8/8 b - - 0 1",
        ] {
            let b: Board = fen.parse().unwrap();
            assert_eq!(
                EndgameContext::new(&b).proved_draw(),
                Some(EndgameRule::KpkRookPawnCorner),
                "{fen}"
            );
        }
        for fen in [
            "5k2/8/4K3/5P2/8/8/8/8 w - - 0 1",
            "1k6/1P6/8/K7/8/8/8/8 w - - 0 1", // front counterexample
            "8/8/8/1k6/1P6/1K6/8/8 w - - 0 1", // outside narrow rook guard
            "5k2/8/6K1/7P/8/8/8/8 w - - 0 1", // corner too far
            "8/8/8/1k6/1P6/1K6/7P/8 w - - 0 1",
            "8/8/8/1k6/1P6/1K6/8/2B5 w - - 0 1",
            "8/8/8/1k6/1P6/1K6/7p/8 w - - 0 1",
        ] {
            let b: Board = fen.parse().unwrap();
            assert_eq!(EndgameContext::new(&b).proved_draw(), None, "{fen}");
        }
    }

    #[cfg(feature = "minor-fortress-experiment")]
    #[test]
    fn fortress_guard_and_mirror() {
        // h8 and c1 share a color; d1 is wrong for h8 (mirror d8 for h1).
        for fen in [
            "7k/8/7P/4K3/8/8/8/3B4 w - - 0 1",
            "8/6k1/7P/4K3/8/8/8/3B4 b - - 0 1",
            "7k/8/7P/4K2P/8/8/8/3B4 w - - 0 1",
            "3b4/8/8/8/4k3/7p/8/7K b - - 0 1",
        ] {
            let b: Board = fen.parse().unwrap();
            assert_eq!(
                EndgameContext::new(&b).proved_draw(),
                Some(EndgameRule::WrongBishopRookPawnCorner),
                "{fen}"
            );
        }
        for fen in [
            "7k/8/7P/4K3/8/8/8/2B5 w - - 0 1",  // correct bishop
            "5k2/8/7P/4K3/8/8/8/3B4 w - - 0 1", // king far
            "7k/8/6PP/4K3/8/8/8/3B4 w - - 0 1", // extra file
            "7k/8/7P/4K3/8/8/8/3BN3 w - - 0 1", // extra knight
            "7k/8/7P/4K3/8/p7/8/3B4 w - - 0 1", // opposing pawn
        ] {
            let b: Board = fen.parse().unwrap();
            assert_eq!(EndgameContext::new(&b).proved_draw(), None, "{fen}");
        }
        assert_eq!(EndgameContext::new(&Board::default()).proved_draw(), None);
    }
}
