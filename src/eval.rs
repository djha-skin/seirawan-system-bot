//! The five Seirawan-inspired positional terms, directly ported from engine.py.
use cozy_chess::{
    get_bishop_moves, get_king_moves, get_knight_moves, get_pawn_attacks, get_rook_moves, BitBoard,
    Board, Color, Piece, Square,
};

pub const VALUES: [i32; 6] = [100, 320, 330, 500, 900, 0];
const PIECES: [Piece; 6] = [
    Piece::Pawn,
    Piece::Knight,
    Piece::Bishop,
    Piece::Rook,
    Piece::Queen,
    Piece::King,
];
const ATTACK_WEIGHTS: [i32; 6] = [4, 6, 6, 8, 10, 0];
const DARK: u64 = 0xaa55aa55aa55aa55;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Material,
    Four,
    Five,
}
impl Mode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "material" => Some(Self::Material),
            "four-elements" => Some(Self::Four),
            "five-elements" => Some(Self::Five),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Terms {
    pub force: i32,
    pub time: i32,
    pub space: i32,
    pub pawn_structure: i32,
    pub king_safety: i32,
}
impl Terms {
    pub fn values(self) -> [i32; 5] {
        [
            self.force,
            self.time,
            self.space,
            self.pawn_structure,
            self.king_safety,
        ]
    }
    pub fn sum(self) -> i32 {
        self.values().iter().sum()
    }
}
#[inline]
fn pop(b: BitBoard) -> i32 {
    b.len() as i32
}
#[inline]
fn file_mask(f: usize) -> BitBoard {
    BitBoard(0x0101010101010101u64 << f)
}
#[inline]
fn rank_mask(r: usize) -> BitBoard {
    BitBoard(0xffu64 << (8 * r))
}
#[inline]
fn sq(f: usize, r: usize) -> Square {
    Square::index_const(r * 8 + f)
}
#[inline]
fn home_rank(c: Color) -> usize {
    if c == Color::White {
        0
    } else {
        7
    }
}
#[inline]
fn pawn_rank(c: Color) -> usize {
    if c == Color::White {
        1
    } else {
        6
    }
}
#[inline]
fn enemy_half(c: Color) -> BitBoard {
    if c == Color::White {
        BitBoard(0xffffffff00000000)
    } else {
        BitBoard(0x00000000ffffffff)
    }
}
#[inline]
fn adjacent(f: usize) -> BitBoard {
    (if f > 0 {
        file_mask(f - 1)
    } else {
        BitBoard::EMPTY
    }) | (if f < 7 {
        file_mask(f + 1)
    } else {
        BitBoard::EMPTY
    })
}
// Round half to even exactly, including negative values, like Python round().
#[inline]
fn round_ratio(n: i32, d: i32) -> i32 {
    let a = n.abs();
    let q = a / d;
    let r = a % d;
    let v = q + ((2 * r > d || (2 * r == d && q % 2 == 1)) as i32);
    if n < 0 {
        -v
    } else {
        v
    }
}
#[inline]
pub fn material(b: &Board, c: Color) -> i32 {
    PIECES
        .iter()
        .map(|&p| pop(b.colored_pieces(c, p)) * VALUES[p as usize])
        .sum()
}
#[inline]
fn phase_raw(b: &Board, c: Color) -> i32 {
    pop(b.colored_pieces(c, Piece::Knight) | b.colored_pieces(c, Piece::Bishop))
        + 2 * pop(b.colored_pieces(c, Piece::Rook))
        + 4 * pop(b.colored_pieces(c, Piece::Queen))
}
#[inline]
fn phase_of(b: &Board, c: Color) -> i32 {
    phase_raw(b, c).min(12)
}
#[inline]
fn attacks(b: &Board, s: Square, c: Color) -> BitBoard {
    match b.piece_on(s).unwrap() {
        Piece::Pawn => get_pawn_attacks(s, c),
        Piece::Knight => get_knight_moves(s),
        Piece::Bishop => get_bishop_moves(s, b.occupied()),
        Piece::Rook => get_rook_moves(s, b.occupied()),
        Piece::Queen => get_bishop_moves(s, b.occupied()) | get_rook_moves(s, b.occupied()),
        Piece::King => get_king_moves(s),
    }
}

pub fn pawn_structure(b: &Board, c: Color) -> i32 {
    let pawns = b.colored_pieces(c, Piece::Pawn);
    let enemy = b.colored_pieces(!c, Piece::Pawn);
    let mut s = 0;
    let mut islands = 0;
    let mut prev = false;
    for f in 0..8 {
        let n = pop(pawns & file_mask(f));
        s -= 14 * (n - 1).max(0);
        if n > 0 && !prev {
            islands += 1;
        }
        prev = n > 0;
    }
    s -= 5 * (islands - 1i32).max(0);
    for square in pawns {
        let f = square.file() as usize;
        let r = square.rank() as usize;
        let near = adjacent(f);
        if (pawns & near).is_empty() {
            s -= 12;
        }
        if !(get_pawn_attacks(square, !c) & pawns).is_empty() {
            s += 6;
        }
        let forward = if c == Color::White {
            if r == 7 {
                BitBoard::EMPTY
            } else {
                BitBoard(u64::MAX << ((r + 1) * 8))
            }
        } else {
            BitBoard((1u64 << (r * 8)).wrapping_sub(1))
        };
        if (enemy & forward & (near | file_mask(f))).is_empty() {
            let a = if c == Color::White { r } else { 7 - r } as i32;
            s += 10 + 3 * a * a;
        }
    }
    s
}
pub fn legacy_terms(b: &Board, c: Color) -> Terms {
    let force = material(b, c);
    let phase = (phase_raw(b, c) + phase_raw(b, !c)).min(24);
    let rank = home_rank(c);
    let minors = b.colored_pieces(c, Piece::Knight) | b.colored_pieces(c, Piece::Bishop);
    let undeveloped = (1..=6)
        .filter(|&f| [1, 2, 5, 6].contains(&f) && minors.has(sq(f, rank)))
        .count() as i32;
    let k = b.king(c);
    let castled = k == sq(2, rank) || k == sq(6, rank);
    let time = ((-14 * undeveloped + 18 * castled as i32) * phase).div_euclid(24);
    let space = 3 * b
        .colors(c)
        .into_iter()
        .map(|s| pop(attacks(b, s, c) & enemy_half(c) & !b.colors(c)))
        .sum::<i32>();
    Terms {
        force,
        time,
        space,
        pawn_structure: pawn_structure(b, c),
        king_safety: 0,
    }
}
pub fn development_count(b: &Board, c: Color) -> i32 {
    let rank = home_rank(c);
    let home = rank_mask(rank);
    let minors = b.colored_pieces(c, Piece::Knight) | b.colored_pieces(c, Piece::Bishop);
    let mut units = 2 * pop(minors & !home);
    if !(b.colored_pieces(c, Piece::Queen) & !home).is_empty() {
        units -= 2 * pop(minors & home);
    }
    let pawns = b.colored_pieces(c, Piece::Pawn);
    for f in [3, 4] {
        if !pawns.has(sq(f, pawn_rank(c))) && !(pawns & file_mask(f)).is_empty() {
            units += 1;
        }
    }
    let k = b.king(c);
    if k == sq(2, rank) || k == sq(6, rank) {
        let rf = if k.file() as usize == 2 { 3 } else { 5 };
        if b.colored_pieces(c, Piece::Rook).has(sq(rf, rank)) {
            units += 2;
        }
    }
    units
}
fn king_shelter(b: &Board, c: Color) -> i32 {
    let k = b.king(c);
    let f = k.file() as i32;
    let r = k.rank() as i32;
    let step = if c == Color::White { 1 } else { -1 };
    let pawns = b.colored_pieces(c, Piece::Pawn);
    let mut s = 0;
    for file in (f - 1).max(0)..=(f + 1).min(7) {
        let near = r + step;
        let far = r + 2 * step;
        if (0..8).contains(&near) && pawns.has(sq(file as usize, near as usize)) {
            continue;
        }
        s += if (0..8).contains(&far) && pawns.has(sq(file as usize, far as usize)) {
            10
        } else {
            24
        };
        if (pawns & file_mask(file as usize)).is_empty() {
            s += 10;
        }
    }
    if (3..=4).contains(&f) && r == home_rank(c) as i32 {
        s /= 2;
    }
    s
}
pub fn relative_terms(b: &Board, c: Color) -> Terms {
    let own = material(b, c);
    let enemy = material(b, !c);
    let delta = own - enemy;
    let own_phase = phase_of(b, c);
    let enemy_phase = phase_of(b, !c);
    let our_zone = get_king_moves(b.king(c)) | b.king(c).bitboard();
    let their_zone = get_king_moves(b.king(!c)) | b.king(!c).bitboard();
    let mut space = 0;
    let mut other_space = 0;
    let mut pressure = 0;
    let mut other_pressure = 0;
    for s in b.colors(c) {
        let a = attacks(b, s, c);
        space += pop(a & enemy_half(c));
        if own_phase > 0 {
            other_pressure += ATTACK_WEIGHTS[b.piece_on(s).unwrap() as usize] * pop(a & their_zone);
        }
    }
    for s in b.colors(!c) {
        let a = attacks(b, s, !c);
        other_space += pop(a & enemy_half(!c));
        if enemy_phase > 0 {
            pressure += ATTACK_WEIGHTS[b.piece_on(s).unwrap() as usize] * pop(a & our_zone);
        }
    }
    let own_safety = if enemy_phase == 0 {
        0
    } else {
        -((king_shelter(b, c) + pressure) * enemy_phase / 12)
    };
    let enemy_safety = if own_phase == 0 {
        0
    } else {
        -((king_shelter(b, !c) + other_pressure) * own_phase / 12)
    };
    Terms {
        force: delta + round_ratio(100 * delta, own + enemy + 100),
        time: round_ratio(
            7 * (development_count(b, c) - development_count(b, !c)) * (own_phase + enemy_phase),
            24,
        ),
        space: round_ratio(100 * (space - other_space), space + other_space + 12),
        pawn_structure: pawn_structure(b, c) - pawn_structure(b, !c),
        king_safety: own_safety - enemy_safety,
    }
}
pub fn evaluate(b: &Board, mode: Mode) -> i32 {
    let c = b.side_to_move();
    match mode {
        Mode::Material => material(b, c) - material(b, !c),
        Mode::Four => legacy_terms(b, c).sum() - legacy_terms(b, !c).sum(),
        Mode::Five => relative_terms(b, c).sum(),
    }
}
pub fn insufficient(b: &Board) -> bool {
    if !(b.pieces(Piece::Pawn) | b.pieces(Piece::Rook) | b.pieces(Piece::Queen)).is_empty() {
        return false;
    }
    let bishops = b.pieces(Piece::Bishop);
    let knights = b.pieces(Piece::Knight);
    if (bishops | knights).len() <= 1 {
        return true;
    }
    knights.is_empty() && ((bishops.0 & DARK) == 0 || (bishops.0 & !DARK) == 0)
}
