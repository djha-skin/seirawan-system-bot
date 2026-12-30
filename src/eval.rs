//! The five Seirawan-inspired positional terms, directly ported from engine.py.
use cozy_chess::{
    get_between_rays, get_bishop_moves, get_bishop_rays, get_king_moves, get_knight_moves,
    get_line_rays, get_pawn_attacks, get_rook_moves, get_rook_rays, BitBoard, Board, Color, Piece,
    Square,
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
    Seirawan,
}
impl Mode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "material" => Some(Self::Material),
            "four-elements" => Some(Self::Four),
            "five-elements" => Some(Self::Five),
            "seirawan" => Some(Self::Seirawan),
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
// Seirawan's nominal Force scale, as printed in Play Winning Chess ch. 2.
// The old values remain for prior modes and tactical move ordering.
pub const SEIRAWAN_VALUES: [i32; 6] = [100, 300, 300, 500, 900, 0];

pub fn seirawan_material(b: &Board, c: Color) -> i32 {
    PIECES
        .iter()
        .map(|&p| pop(b.colored_pieces(c, p)) * SEIRAWAN_VALUES[p as usize])
        .sum()
}

/// Facts determined entirely by the two coloured pawn bitboards. No
/// king, piece occupancy, phase, move rights, or attack pressure is cached.
#[derive(Clone, Copy)]
struct PawnFacts {
    key: [u64; 2],
    attacks: [BitBoard; 2],
    isolated: [BitBoard; 2],
    backward: [BitBoard; 2],
    passers: [BitBoard; 2],
    leading: [BitBoard; 2],
    base: [i32; 2],
}
impl PawnFacts {
    fn key(b: &Board) -> [u64; 2] {
        [
            b.colored_pieces(Color::White, Piece::Pawn).0,
            b.colored_pieces(Color::Black, Piece::Pawn).0,
        ]
    }
    fn new(b: &Board) -> Self {
        let key = Self::key(b);
        let mut facts = Self {
            key,
            attacks: [
                BitBoard(((key[0] & !file_mask(0).0) << 7) | ((key[0] & !file_mask(7).0) << 9)),
                BitBoard(((key[1] & !file_mask(0).0) >> 9) | ((key[1] & !file_mask(7).0) >> 7)),
            ],
            isolated: [BitBoard::EMPTY; 2],
            backward: [BitBoard::EMPTY; 2],
            passers: [BitBoard::EMPTY; 2],
            leading: [BitBoard::EMPTY; 2],
            base: [0; 2],
        };
        for c in [Color::White, Color::Black] {
            let i = c as usize;
            let own = BitBoard(key[i]);
            let passers = passed_pawns(b, c);
            facts.passers[i] = passers;
            let mut islands = 0i32;
            let mut previous = false;
            let mut score = 0;
            for f in 0..8 {
                let n = pop(own & file_mask(f));
                score -= 14 * (n - 1).max(0);
                if n > 0 && !previous {
                    islands += 1;
                }
                previous = n > 0;
            }
            score -= 5 * (islands - 1).max(0);
            for p in own {
                let f = p.file() as usize;
                if (own & adjacent(f)).is_empty() {
                    facts.isolated[i] |= p.bitboard();
                    score -= 12;
                } else if backward_pawn_attacks(b, &facts.attacks, c, p) {
                    facts.backward[i] |= p.bitboard();
                    if !passers.has(p) {
                        score -= 12;
                    }
                }
                if !(get_pawn_attacks(p, !c) & own).is_empty() {
                    score += 6;
                }
                if passers.has(p)
                    && (own & file_mask(f) & forward_squares(c, p.rank() as usize)).is_empty()
                {
                    facts.leading[i] |= p.bitboard();
                    let a = advancement(p, c);
                    score += 10 + 3 * a * a;
                    if (passers & adjacent(f))
                        .into_iter()
                        .any(|q| (advancement(q, c) - a).abs() <= 1)
                    {
                        score += 8;
                    }
                }
            }
            facts.base[i] = score;
        }
        facts
    }
}
/// Small direct-mapped per-search-worker cache with complete key validation.
#[derive(Default)]
pub(crate) struct PawnCache {
    entries: Vec<Option<PawnFacts>>,
}
impl PawnCache {
    fn get(&mut self, b: &Board) -> PawnFacts {
        const SIZE: usize = 1 << 12;
        if self.entries.is_empty() {
            self.entries.resize(SIZE, None);
        }
        let key = PawnFacts::key(b);
        let mut h = key[0] ^ key[1].rotate_left(23);
        h ^= h >> 30;
        h = h.wrapping_mul(0xbf58476d1ce4e5b9);
        h ^= h >> 27;
        h = h.wrapping_mul(0x94d049bb133111eb);
        let slot = &mut self.entries[(h ^ (h >> 31)) as usize & (SIZE - 1)];
        if let Some(entry) = slot.filter(|e| e.key == key) {
            return entry;
        }
        let facts = PawnFacts::new(b);
        *slot = Some(facts);
        facts
    }
    pub(crate) fn evaluate(&mut self, b: &Board) -> i32 {
        let facts = self.get(b);
        seirawan_terms_with_pawns(b, b.side_to_move(), facts).sum()
    }
}
/// Absolute pins, independent of whose turn it is. Cozy caches the
/// current king's blockers, including enemy discovered-check blockers;
/// intersect with our color to keep only pieces legally pinned to our king.
#[inline]
fn absolute_pins(b: &Board, c: Color) -> BitBoard {
    let own = b.colors(c);
    if c == b.side_to_move() {
        return b.pinned() & own;
    }
    let king = b.king(c);
    let queens = b.pieces(Piece::Queen);
    let sliders = b.colors(!c)
        & ((get_bishop_rays(king) & (b.pieces(Piece::Bishop) | queens))
            | (get_rook_rays(king) & (b.pieces(Piece::Rook) | queens)));
    let occupied = b.occupied();
    let mut pinned = BitBoard::EMPTY;
    for pinner in sliders {
        let blockers = get_between_rays(king, pinner) & occupied;
        if blockers.len() == 1 {
            pinned |= blockers & own;
        }
    }
    pinned
}

/// Positional influence excludes off-ray reach of absolutely pinned
/// pieces. The actual attack map must remain geometric: even a pinned
/// piece attacks squares for king legality (FIDE rule 3.1.3).
#[inline]
fn space_reach(b: &Board, c: Color, pinned: BitBoard, s: Square, a: BitBoard) -> BitBoard {
    if pinned.has(s) {
        a & get_line_rays(b.king(c), s)
    } else {
        a
    }
}

/// The exact material and phase counts share the same four nonking
/// population counts per side. Cache them only for this evaluator call.
#[cfg(feature = "profile-material-facts")]
#[derive(Clone, Copy)]
struct MaterialFacts {
    material: [i32; 2],
    phase: [i32; 2],
    total: i32,
    blend: i32,
}
#[cfg(feature = "profile-material-facts")]
impl MaterialFacts {
    #[inline]
    fn new(b: &Board) -> Self {
        let mut material = [0; 2];
        let mut phase = [0; 2];
        let mut raw = [0; 2];
        for c in [Color::White, Color::Black] {
            let i = c as usize;
            let own = b.colors(c);
            let p = pop(own & b.pieces(Piece::Pawn));
            let minor = pop(own & (b.pieces(Piece::Knight) | b.pieces(Piece::Bishop)));
            let r = pop(own & b.pieces(Piece::Rook));
            let q = pop(own & b.pieces(Piece::Queen));
            material[i] = 100 * p + 300 * minor + 500 * r + 900 * q;
            raw[i] = minor + 2 * r + 4 * q;
            phase[i] = raw[i].min(12);
        }
        Self {
            material,
            phase,
            total: phase[0] + phase[1],
            blend: if b.pieces(Piece::Queen).is_empty() {
                (12 - raw[0] - raw[1]).clamp(0, 6)
            } else {
                0
            },
        }
    }
}
/// Pawn, knight and king geometry is occupancy-independent. For an
/// unpinned piece, its exact count in the enemy half is a table lookup.
#[cfg(feature = "profile-static-space")]
const fn static_space_counts() -> [[[u8; 64]; 6]; 2] {
    let mut table = [[[0u8; 64]; 6]; 2];
    let mut c = 0;
    while c < 2 {
        let color = if c == 0 { Color::White } else { Color::Black };
        let half = if c == 0 {
            0xffffffff00000000u64
        } else {
            0x00000000ffffffffu64
        };
        let mut i = 0;
        while i < 64 {
            let square = Square::index_const(i);
            table[c][Piece::Pawn as usize][i] =
                (get_pawn_attacks(square, color).0 & half).count_ones() as u8;
            table[c][Piece::Knight as usize][i] =
                (get_knight_moves(square).0 & half).count_ones() as u8;
            table[c][Piece::King as usize][i] =
                (get_king_moves(square).0 & half).count_ones() as u8;
            i += 1;
        }
        c += 1;
    }
    table
}
#[cfg(feature = "profile-static-space")]
const STATIC_SPACE_COUNTS: [[[u8; 64]; 6]; 2] = static_space_counts();
/// The 3x3 neighbourhood relation is symmetric: instead of scanning
/// pieces separately for every weak pawn, dilate each existing reach
/// mask once and intersect it with the weak target squares.
#[cfg(feature = "profile-weak-areas")]
#[inline]
fn king_dilate(reach: BitBoard) -> BitBoard {
    let horizontal = reach.0
        | ((reach.0 & !0x8080808080808080u64) << 1)
        | ((reach.0 & !0x0101010101010101u64) >> 1);
    BitBoard(horizontal | (horizontal << 8) | (horizontal >> 8))
}
struct PositionInfo {
    attacks: [BitBoard; 64],
    #[cfg(not(feature = "profile-weak-areas"))]
    values: [i32; 64],
    #[cfg(feature = "profile-weak-areas")]
    weak_balance: [i16; 64],
    all: [BitBoard; 2],
    #[cfg(all(
        feature = "available-force",
        any(test, not(feature = "profile-reserve-masks"))
    ))]
    available_attacks: [BitBoard; 6], // pin-compatible reach, side to move
    #[cfg(all(
        feature = "available-force",
        any(test, not(feature = "profile-reserve-masks"))
    ))]
    available_defended: BitBoard, // pin-compatible enemy protection
    #[cfg(feature = "profile-reserve-masks")]
    reserve_reach: BitBoard,
    #[cfg(feature = "profile-reserve-masks")]
    reserve_pawn_reach: BitBoard,
    pawn_attacks: [BitBoard; 2],
    space: [i32; 2],
    pinned: [BitBoard; 2],
    king_force: [[i32; 2]; 2], // [participant color][king color]
    isolated: [BitBoard; 2],
    backward: [BitBoard; 2],
    pawn_facts: PawnFacts,
    #[cfg(feature = "profile-material-facts")]
    material_facts: MaterialFacts,
}
impl PositionInfo {
    fn new(b: &Board) -> Self {
        Self::with_pawns(b, PawnFacts::new(b))
    }
    fn with_pawns(b: &Board, pawn_facts: PawnFacts) -> Self {
        let mut info = Self {
            attacks: [BitBoard::EMPTY; 64],
            #[cfg(not(feature = "profile-weak-areas"))]
            values: [0; 64],
            #[cfg(feature = "profile-weak-areas")]
            weak_balance: [0; 64],
            all: [BitBoard::EMPTY; 2],
            #[cfg(all(
                feature = "available-force",
                any(test, not(feature = "profile-reserve-masks"))
            ))]
            available_attacks: [BitBoard::EMPTY; 6],
            #[cfg(all(
                feature = "available-force",
                any(test, not(feature = "profile-reserve-masks"))
            ))]
            available_defended: BitBoard::EMPTY,
            #[cfg(feature = "profile-reserve-masks")]
            reserve_reach: BitBoard::EMPTY,
            #[cfg(feature = "profile-reserve-masks")]
            reserve_pawn_reach: BitBoard::EMPTY,
            pawn_attacks: pawn_facts.attacks,
            space: [0; 2],
            pinned: [
                absolute_pins(b, Color::White),
                absolute_pins(b, Color::Black),
            ],
            king_force: [[0; 2]; 2],
            isolated: pawn_facts.isolated,
            backward: pawn_facts.backward,
            pawn_facts,
            #[cfg(feature = "profile-material-facts")]
            material_facts: MaterialFacts::new(b),
        };
        let zones = [
            radius_two(b.king(Color::White)),
            radius_two(b.king(Color::Black)),
        ];
        let occupied = b.occupied();
        #[cfg(feature = "profile-weak-areas")]
        let weak_targets = ((info.isolated[0] | info.backward[0]) & !zones[0])
            | ((info.isolated[1] | info.backward[1]) & !zones[1]);
        #[cfg(feature = "profile-weak-areas")]
        let single_area = if weak_targets.len() == 1 {
            let p = weak_targets.into_iter().next().unwrap();
            Some(get_king_moves(p) | p.bitboard())
        } else {
            None
        };
        for c in [Color::White, Color::Black] {
            for piece in PIECES {
                for s in b.colored_pieces(c, piece) {
                    let a = match piece {
                        Piece::Pawn => get_pawn_attacks(s, c),
                        Piece::Knight => get_knight_moves(s),
                        Piece::Bishop => get_bishop_moves(s, occupied),
                        Piece::Rook => get_rook_moves(s, occupied),
                        Piece::Queen => get_bishop_moves(s, occupied) | get_rook_moves(s, occupied),
                        Piece::King => get_king_moves(s),
                    };
                    info.attacks[s as usize] = a;
                    let value = SEIRAWAN_VALUES[piece as usize];
                    #[cfg(all(feature = "profile-weak-fast", not(feature = "profile-weak-areas")))]
                    {
                        info.values[s as usize] = if c == Color::White { value } else { -value };
                    }
                    #[cfg(all(
                        not(feature = "profile-weak-fast"),
                        not(feature = "profile-weak-areas")
                    ))]
                    {
                        info.values[s as usize] = value;
                    }
                    let reach = a | s.bitboard();
                    #[cfg(feature = "profile-weak-areas")]
                    if value != 0 && !weak_targets.is_empty() {
                        let affected = if let Some(area) = single_area {
                            if (reach & area).is_empty() {
                                BitBoard::EMPTY
                            } else {
                                weak_targets
                            }
                        } else {
                            king_dilate(reach) & weak_targets
                        };
                        // A legal side has at most 16 pieces, each worth <=900.
                        let signed = if c == Color::White {
                            value as i16
                        } else {
                            -(value as i16)
                        };
                        for p in affected {
                            info.weak_balance[p as usize] += signed;
                        }
                    }
                    let usable = space_reach(b, c, info.pinned[c as usize], s, a);
                    #[cfg(feature = "profile-static-space")]
                    let space = if matches!(piece, Piece::Pawn | Piece::Knight | Piece::King)
                        && !info.pinned[c as usize].has(s)
                    {
                        STATIC_SPACE_COUNTS[c as usize][piece as usize][s as usize] as i32
                    } else {
                        pop(usable & enemy_half(c))
                    };
                    #[cfg(not(feature = "profile-static-space"))]
                    let space = pop(usable & enemy_half(c));
                    info.space[c as usize] += space;
                    #[cfg(all(
                        feature = "available-force",
                        any(test, not(feature = "profile-reserve-masks"))
                    ))]
                    if c == b.side_to_move() {
                        info.available_attacks[piece as usize] |= usable;
                    } else {
                        info.available_defended |= usable;
                    }
                    #[cfg(feature = "profile-reserve-masks")]
                    if c == b.side_to_move() {
                        info.reserve_reach |= usable;
                        if piece == Piece::Pawn {
                            info.reserve_pawn_reach |= usable;
                        }
                    }
                    // King value is zero here (mate is scored by search).
                    info.king_force[c as usize][0] +=
                        value * (!(reach & zones[0]).is_empty()) as i32;
                    info.king_force[c as usize][1] +=
                        value * (!(reach & zones[1]).is_empty()) as i32;
                    info.all[c as usize] |= a;
                }
            }
        }
        info
    }
    #[inline]
    fn material(&self, b: &Board, c: Color) -> i32 {
        #[cfg(feature = "profile-material-facts")]
        {
            let _ = b;
            self.material_facts.material[c as usize]
        }
        #[cfg(not(feature = "profile-material-facts"))]
        {
            seirawan_material(b, c)
        }
    }
    #[inline]
    fn phase(&self, b: &Board, c: Color) -> i32 {
        #[cfg(feature = "profile-material-facts")]
        {
            let _ = b;
            self.material_facts.phase[c as usize]
        }
        #[cfg(not(feature = "profile-material-facts"))]
        {
            phase_of(b, c)
        }
    }
    #[inline]
    fn total_phase(&self, b: &Board) -> i32 {
        #[cfg(feature = "profile-material-facts")]
        {
            let _ = b;
            self.material_facts.total
        }
        #[cfg(not(feature = "profile-material-facts"))]
        {
            phase_of(b, Color::White) + phase_of(b, Color::Black)
        }
    }
    #[inline]
    fn blend(&self, b: &Board) -> i32 {
        #[cfg(feature = "profile-material-facts")]
        {
            let _ = b;
            self.material_facts.blend
        }
        #[cfg(not(feature = "profile-material-facts"))]
        {
            queenless_king_blend(b)
        }
    }
    fn raw_space(&self, _b: &Board, c: Color) -> i32 {
        self.space[c as usize]
    }
}
pub fn seirawan_space_count(b: &Board, c: Color) -> i32 {
    PositionInfo::new(b).raw_space(b, c)
}
const fn radius_masks() -> [BitBoard; 64] {
    let mut out = [BitBoard::EMPTY; 64];
    let mut i = 0;
    while i < 64 {
        let f = (i % 8) as i32;
        let r = (i / 8) as i32;
        let mut j = 0;
        while j < 64 {
            let df = f - (j % 8) as i32;
            let dr = r - (j / 8) as i32;
            if df >= -2 && df <= 2 && dr >= -2 && dr <= 2 {
                out[i].0 |= 1u64 << j;
            }
            j += 1;
        }
        i += 1;
    }
    out
}
const RADIUS_TWO: [BitBoard; 64] = radius_masks();
fn radius_two(s: Square) -> BitBoard {
    RADIUS_TWO[s as usize]
}
/// Count each participant once, not once per square.
#[cfg(all(
    not(feature = "profile-weak-fast"),
    not(feature = "profile-weak-areas")
))]
fn local_force(b: &Board, info: &PositionInfo, c: Color, area: BitBoard) -> i32 {
    let mut value = 0;
    for s in b.colors(c) & !b.colored_pieces(c, Piece::King) {
        let reach = info.attacks[s as usize] | s.bitboard();
        value += info.values[s as usize] * (!(reach & area).is_empty()) as i32;
    }
    value
}
fn king_sector_advantage(b: &Board, info: &PositionInfo, c: Color) -> i32 {
    let phase = info.phase(b, c);
    if phase == 0 {
        return 0;
    }
    let enemy = (!c) as usize;
    let advantage = info.king_force[c as usize][enemy] - info.king_force[enemy][enemy];
    // A deliberately bounded positional premium. No claim these weights
    // are Seirawan's; the qualitative distinction comes from Force ch. 2.
    (advantage.max(0) / 20).min(80) * phase / 12
}
/// A second local-force application: a structural target outside the king
/// sector. Score only the strongest reachable weakness, not a sum over pawns.
#[cfg(all(
    not(feature = "profile-weak-fast"),
    not(feature = "profile-weak-areas")
))]
fn weak_target_force(b: &Board, info: &PositionInfo, c: Color) -> i32 {
    let enemy = (!c) as usize;
    let king_area = radius_two(b.king(!c));
    ((info.isolated[enemy] | info.backward[enemy]) & !king_area)
        .into_iter()
        .filter_map(|p| {
            let area = get_king_moves(p) | p.bitboard();
            if (info.all[c as usize] & area).is_empty() {
                return None;
            }
            let advantage = local_force(b, info, c, area) - local_force(b, info, !c, area);
            Some((advantage.max(0) / 30).min(25))
        })
        .max()
        .unwrap_or(0)
}

#[cfg(all(feature = "profile-weak-fast", not(feature = "profile-weak-areas")))]
fn weak_target_force(b: &Board, info: &PositionInfo, c: Color) -> i32 {
    let enemy = (!c) as usize;
    let candidates = (info.isolated[enemy] | info.backward[enemy]) & !radius_two(b.king(!c));
    let pieces = b.occupied() & !b.pieces(Piece::King);
    let mut best = 0;
    for p in candidates {
        let area = get_king_moves(p) | p.bitboard();
        if (info.all[c as usize] & area).is_empty() {
            continue;
        }
        let mut balance = 0;
        for s in pieces {
            let reach = info.attacks[s as usize] | s.bitboard();
            balance += info.values[s as usize] * (!(reach & area).is_empty()) as i32;
        }
        let advantage = if c == Color::White { balance } else { -balance };
        let score = (advantage.max(0) / 30).min(25);
        if score == 25 {
            return 25;
        }
        best = best.max(score);
    }
    best
}

#[cfg(feature = "profile-weak-areas")]
fn weak_target_force(b: &Board, info: &PositionInfo, c: Color) -> i32 {
    let enemy = (!c) as usize;
    let candidates = (info.isolated[enemy] | info.backward[enemy]) & !radius_two(b.king(!c));
    let mut best = 0;
    for p in candidates {
        let area = get_king_moves(p) | p.bitboard();
        if (info.all[c as usize] & area).is_empty() {
            continue;
        }
        let balance = info.weak_balance[p as usize] as i32;
        let advantage = if c == Color::White { balance } else { -balance };
        let score = (advantage.max(0) / 30).min(25);
        if score == 25 {
            return 25;
        }
        best = best.max(score);
    }
    best
}

fn central_locks(b: &Board) -> i32 {
    let w = b.colored_pieces(Color::White, Piece::Pawn);
    let k = b.colored_pieces(Color::Black, Piece::Pawn);
    pop(BitBoard(w.0 << 8) & k & (file_mask(3) | file_mask(4)))
}
/// A queen exchange does not finish development by itself. When a side
/// still has a rook, a minor left on one of its original squares can remain
/// a coordination liability. Exempt a home bishop with useful long reach,
/// or a minor with at least four usable targets; discount a more flexible
/// three-target minor. Apply the existing phase taper to these units.
fn queenless_development_debt(b: &Board, info: &PositionInfo, c: Color) -> i32 {
    if !b.pieces(Piece::Queen).is_empty() || b.colored_pieces(c, Piece::Rook).is_empty() {
        return 0;
    }
    let rank = home_rank(c);
    let start_knights = sq(1, rank).bitboard() | sq(6, rank).bitboard();
    let start_bishops = sq(2, rank).bitboard() | sq(5, rank).bitboard();
    let undeveloped = (b.colored_pieces(c, Piece::Knight) & start_knights)
        | (b.colored_pieces(c, Piece::Bishop) & start_bishops);
    let own = b.colors(c);
    let unsafe_squares = info.pawn_attacks[(!c) as usize];
    undeveloped
        .into_iter()
        .map(|s| {
            let usable = info.attacks[s as usize] & !own & !unsafe_squares;
            if !(usable & enemy_half(c)).is_empty() || usable.len() >= 4 {
                0
            } else if usable.len() == 3 {
                1
            } else {
                2
            }
        })
        .sum()
}
/// Useful deployment, rather than merely "has left the starting rank".
fn effective_development(b: &Board, info: &PositionInfo, c: Color) -> i32 {
    let home = rank_mask(home_rank(c));
    let own = b.colors(c);
    let unsafe_squares = info.pawn_attacks[(!c) as usize];
    let minors = b.colored_pieces(c, Piece::Knight) | b.colored_pieces(c, Piece::Bishop);
    let mut units = 0;
    for s in minors & !home {
        let usable = pop(info.attacks[s as usize] & !own & !unsafe_squares);
        units += 1 + (usable.min(6) / 2);
    }
    if !(b.colored_pieces(c, Piece::Queen) & !home).is_empty() {
        units -= 2 * pop(minors & home);
    }
    units -= queenless_development_debt(b, info, c);
    let pawns = b.colored_pieces(c, Piece::Pawn);
    for f in [3, 4] {
        if !pawns.has(sq(f, pawn_rank(c))) && !(pawns & file_mask(f)).is_empty() {
            units += 1;
        }
    }
    let king = b.king(c);
    let rank = home_rank(c);
    let rook = b.colored_pieces(c, Piece::Rook);
    if (king == sq(2, rank) && rook.has(sq(3, rank)))
        || (king == sq(6, rank) && rook.has(sq(5, rank)))
    {
        units += 2;
    }
    // Rooks connected across their home rank have joined the army.
    if (rook & home)
        .into_iter()
        .any(|s| !(info.attacks[s as usize] & rook & home).is_empty())
    {
        units += 1;
    }
    units
}
fn rook_file_activity(b: &Board, info: &PositionInfo, c: Color) -> i32 {
    let pawns = b.colored_pieces(c, Piece::Pawn);
    let enemy = b.colored_pieces(!c, Piece::Pawn);
    b.colored_pieces(c, Piece::Rook)
        .into_iter()
        .map(|s| {
            let file = file_mask(s.file() as usize);
            if !(pawns & file).is_empty()
                || (space_reach(b, c, info.pinned[c as usize], s, info.attacks[s as usize])
                    & file
                    & !b.colors(c))
                .is_empty()
            {
                0
            } else if (enemy & file).is_empty() {
                8
            } else {
                4
            }
        })
        .sum()
}
fn forward_squares(c: Color, r: usize) -> BitBoard {
    if c == Color::White {
        if r == 7 {
            BitBoard::EMPTY
        } else {
            BitBoard(u64::MAX << ((r + 1) * 8))
        }
    } else {
        BitBoard((1u64 << (r * 8)).wrapping_sub(1))
    }
}
fn ahead(s: Square, c: Color) -> Option<Square> {
    let r = s.rank() as i32 + if c == Color::White { 1 } else { -1 };
    (0..8)
        .contains(&r)
        .then(|| sq(s.file() as usize, r as usize))
}
fn advancement(s: Square, c: Color) -> i32 {
    let r = s.rank() as i32;
    if c == Color::White {
        r
    } else {
        7 - r
    }
}
const fn passer_masks() -> [[BitBoard; 64]; 2] {
    let mut masks = [[BitBoard::EMPTY; 64]; 2];
    let mut s = 0;
    while s < 64 {
        let file = s % 8;
        let rank = s / 8;
        let mut t = 0;
        while t < 64 {
            let f = t % 8;
            let r = t / 8;
            if f + 1 >= file && f <= file + 1 {
                if r > rank {
                    masks[Color::White as usize][s].0 |= 1u64 << t;
                }
                if r < rank {
                    masks[Color::Black as usize][s].0 |= 1u64 << t;
                }
            }
            t += 1;
        }
        s += 1;
    }
    masks
}
const PASSER_MASKS: [[BitBoard; 64]; 2] = passer_masks();
fn passed_pawns(b: &Board, c: Color) -> BitBoard {
    let pawns = b.colored_pieces(c, Piece::Pawn);
    let enemy = b.colored_pieces(!c, Piece::Pawn);
    let mut result = BitBoard::EMPTY;
    for s in pawns {
        if (enemy & PASSER_MASKS[c as usize][s as usize]).is_empty() {
            result |= s.bitboard();
        }
    }
    result
}
/// A pawn that lags behind neighboring friendly pawns and cannot advance
/// safely against the opponent's pawn control. Isolated pawns are separate.
#[cfg(test)]
fn backward_pawn(b: &Board, info: &PositionInfo, c: Color, s: Square) -> bool {
    backward_pawn_attacks(b, &info.pawn_attacks, c, s)
}
fn backward_pawn_attacks(b: &Board, pawn_attacks: &[BitBoard; 2], c: Color, s: Square) -> bool {
    let own = b.colored_pieces(c, Piece::Pawn);
    let neighbors = own & adjacent(s.file() as usize);
    if neighbors.is_empty() || !(neighbors & !forward_squares(c, s.rank() as usize)).is_empty() {
        return false;
    }
    ahead(s, c).is_some_and(|next| {
        pawn_attacks[(!c) as usize].has(next) && !pawn_attacks[c as usize].has(next)
    })
}
#[cfg(any(test, not(feature = "bitboard-eval-experiment")))]
fn pawn_wing_majority_original(b: &Board, c: Color) -> i32 {
    pawn_wing_majority_original_scaled(b, c, 12 - phase_of(b, !c))
}
#[cfg(any(test, not(feature = "bitboard-eval-experiment")))]
fn pawn_wing_majority_original_scaled(b: &Board, c: Color, scale: i32) -> i32 {
    if scale == 0 {
        return 0;
    }
    let own = b.colored_pieces(c, Piece::Pawn);
    let enemy = b.colored_pieces(!c, Piece::Pawn);
    let mut s = 0;
    // Count files, not doubled pawns masquerading as a healthy majority.
    for files in [0..3, 5..8] {
        let mut ours = 0;
        let mut theirs = 0;
        let mut mobile = false;
        for f in files {
            let file = file_mask(f);
            ours += (!(own & file).is_empty()) as i32;
            theirs += (!(enemy & file).is_empty()) as i32;
            mobile |= (own & file)
                .into_iter()
                .any(|p| ahead(p, c).is_some_and(|n| !b.occupied().has(n)));
        }
        if mobile {
            s += (ours - theirs).max(0) * 6;
        }
    }
    s * scale / 12
}
// Collapse occupancy into an eight-bit mask of occupied pawn files.
#[cfg(any(test, feature = "bitboard-eval-experiment"))]
#[inline]
fn occupied_files(mut bits: u64) -> u8 {
    bits |= bits >> 32;
    bits |= bits >> 16;
    bits |= bits >> 8;
    bits as u8
}
#[cfg(any(test, feature = "bitboard-eval-experiment"))]
#[inline]
fn shift_forward(bits: BitBoard, c: Color) -> BitBoard {
    BitBoard(if c == Color::White {
        bits.0 << 8
    } else {
        bits.0 >> 8
    })
}
#[cfg(any(test, feature = "bitboard-eval-experiment"))]
fn pawn_wing_majority_fast(b: &Board, c: Color) -> i32 {
    pawn_wing_majority_fast_scaled(b, c, 12 - phase_of(b, !c))
}
#[cfg(any(test, feature = "bitboard-eval-experiment"))]
fn pawn_wing_majority_fast_scaled(b: &Board, c: Color, scale: i32) -> i32 {
    if scale == 0 {
        return 0;
    }
    let own = b.colored_pieces(c, Piece::Pawn);
    let enemy = b.colored_pieces(!c, Piece::Pawn);
    let ours = occupied_files(own.0);
    let theirs = occupied_files(enemy.0);
    let mobile = occupied_files((shift_forward(own, c) & !b.occupied()).0);
    let mut score = 0;
    for wing in [0b00000111u8, 0b11100000] {
        if mobile & wing != 0 {
            score += ((ours & wing).count_ones() as i32 - (theirs & wing).count_ones() as i32)
                .max(0)
                * 6;
        }
    }
    score * scale / 12
}
fn pawn_wing_majority(b: &Board, c: Color, scale: i32) -> i32 {
    #[cfg(feature = "bitboard-eval-experiment")]
    {
        pawn_wing_majority_fast_scaled(b, c, scale)
    }
    #[cfg(not(feature = "bitboard-eval-experiment"))]
    {
        pawn_wing_majority_original_scaled(b, c, scale)
    }
}
fn refined_pawns(b: &Board, info: &PositionInfo, c: Color, _passers: BitBoard) -> i32 {
    let i = c as usize;
    let enemy = b.colored_pieces(!c, Piece::Pawn);
    let weaknesses = info.isolated[i] | info.backward[i];
    let mut s = info.pawn_facts.base[i];
    // Piece pressure and blocked advance depend on the current board,
    // not merely the two pawn bitboards, so always recompute them.
    s -= 6 * pop(weaknesses & info.all[(!c) as usize]);
    let rooks = b.colored_pieces(!c, Piece::Rook);
    for p in weaknesses {
        let file = file_mask(p.file() as usize);
        if (enemy & file).is_empty() && !(rooks & file).is_empty() {
            s -= 6;
        }
    }
    for p in info.pawn_facts.leading[i] {
        if ahead(p, c).is_some_and(|n| b.colors(!c).has(n)) {
            let a = advancement(p, c);
            s -= (10 + 3 * a * a) / 2;
        }
    }
    s + pawn_wing_majority(b, c, 12 - info.phase(b, !c))
}

fn distance(a: Square, b: Square) -> i32 {
    (a.file() as i32 - b.file() as i32)
        .abs()
        .max((a.rank() as i32 - b.rank() as i32).abs())
}
// Chebyshev-radius masks turn nearest-target scoring into at most
// six intersections, independent of the number of pawns in the set.
#[cfg(any(test, feature = "bitboard-eval-experiment"))]
const fn distance_masks() -> [[BitBoard; 6]; 64] {
    let mut out = [[BitBoard::EMPTY; 6]; 64];
    let mut k = 0;
    while k < 64 {
        let mut t = 0;
        while t < 64 {
            let df = ((k % 8) as i32 - (t % 8) as i32).abs();
            let dr = ((k / 8) as i32 - (t / 8) as i32).abs();
            let mut r = if df > dr { df } else { dr };
            while r < 6 {
                out[k][r as usize].0 |= 1u64 << t;
                r += 1;
            }
            t += 1;
        }
        k += 1;
    }
    out
}
#[cfg(any(test, feature = "bitboard-eval-experiment"))]
const DISTANCE_MASKS: [[BitBoard; 6]; 64] = distance_masks();
#[cfg(any(test, feature = "bitboard-eval-experiment"))]
#[inline]
fn nearest_reward_fast(k: Square, targets: BitBoard, base: i32, step: i32) -> i32 {
    if targets.is_empty() {
        return 0;
    }
    let masks = &DISTANCE_MASKS[k as usize];
    for (radius, &mask) in masks.iter().enumerate() {
        let score = base - step * radius as i32;
        if score <= 0 {
            return 0;
        }
        if !(targets & mask).is_empty() {
            return score;
        }
    }
    0
}
#[cfg(any(test, not(feature = "bitboard-eval-experiment")))]
fn nearest_reward_original(k: Square, targets: BitBoard, base: i32, step: i32) -> i32 {
    targets
        .into_iter()
        .map(|target| (base - step * distance(k, target)).max(0))
        .max()
        .unwrap_or(0)
}
#[inline]
fn nearest_reward(k: Square, targets: BitBoard, base: i32, step: i32) -> i32 {
    #[cfg(feature = "bitboard-eval-experiment")]
    {
        nearest_reward_fast(k, targets, base, step)
    }
    #[cfg(not(feature = "bitboard-eval-experiment"))]
    {
        nearest_reward_original(k, targets, base, step)
    }
}
#[inline]
fn forward_reward(k: Square, pawns: BitBoard, c: Color, base: i32, step: i32) -> i32 {
    #[cfg(feature = "bitboard-eval-experiment")]
    {
        nearest_reward(k, shift_forward(pawns, c), base, step)
    }
    #[cfg(not(feature = "bitboard-eval-experiment"))]
    {
        pawns
            .into_iter()
            .filter_map(|p| ahead(p, c))
            .map(|target| (base - step * distance(k, target)).max(0))
            .max()
            .unwrap_or(0)
    }
}
/// Conservative pawn-race timing. Ignore defender obstacles when estimating
/// its shortest path, so the bonus is only given when even that king cannot
/// reach any square of the pawn's clear path in time.
fn free_pawn_race(b: &Board, c: Color, passers: BitBoard) -> i32 {
    free_pawn_race_scaled(b, c, passers, phase_of(b, c) + phase_of(b, !c))
}
fn free_pawn_race_scaled(b: &Board, c: Color, passers: BitBoard, total_phase: i32) -> i32 {
    if total_phase != 0 {
        return 0;
    }
    let king = b.king(!c);
    for p in passers {
        let mut current = p;
        let mut t = 0;
        let mut safe = true;
        while let Some(next) = ahead(current, c) {
            if b.occupied().has(next) {
                safe = false;
                break;
            }
            let mut destination = next;
            if t == 0 && current.rank() as usize == pawn_rank(c) {
                if let Some(double) = ahead(next, c) {
                    if !b.occupied().has(double) {
                        destination = double;
                    }
                }
            }
            t += 1;
            let defender_moves = t + if b.side_to_move() == c { 0 } else { 1 };
            if distance(king, destination) <= defender_moves {
                safe = false;
                break;
            }
            current = destination;
        }
        if safe && advancement(current, c) == 7 {
            return 22;
        }
    }
    0
}

fn endgame_king(
    b: &Board,
    c: Color,
    own: BitBoard,
    enemy: BitBoard,
    phase: i32,
    total_phase: i32,
) -> i32 {
    let scale = 12 - phase;
    if scale == 0 {
        return 0;
    }
    let k = b.king(c);
    let file = k.file() as i32;
    let rank = k.rank() as i32;
    let center = (file - 3).abs().min((file - 4).abs()) + (rank - 3).abs().min((rank - 4).abs());
    let active = 4 * (6 - center);
    let escort = forward_reward(k, own, c, 12, 3);
    let blockade = forward_reward(k, enemy, !c, 10, 2);
    // Direct opposition matters in pawn endings, but is not a guaranteed win.
    let other = b.king(!c);
    let opposition = if total_phase == 0
        && !own.is_empty()
        && (k.file() == other.file() || k.rank() == other.rank())
        && distance(k, other) == 2
        && b.side_to_move() != c
    {
        8
    } else {
        0
    };
    (active + escort + blockade + opposition) * scale / 12
}
/// Reachable-looking king activity is increasingly important after queens
/// disappear and the total remaining piece phase falls below 12. Keep
/// the opening/middlegame calculation identical outside this taper.
pub fn queenless_king_blend(b: &Board) -> i32 {
    if !b.pieces(Piece::Queen).is_empty() {
        0
    } else {
        (12 - phase_raw(b, Color::White) - phase_raw(b, Color::Black)).clamp(0, 6)
    }
}
fn queenless_king(
    b: &Board,
    info: &PositionInfo,
    c: Color,
    own: BitBoard,
    enemy: BitBoard,
    shelter: i32,
    phase: i32,
) -> i32 {
    let k = b.king(c);
    let f = k.file() as i32;
    let r = k.rank() as i32;
    let center = (f - 3).abs().min((f - 4).abs()) + (r - 3).abs().min((r - 4).abs());
    let active = 10 * (6 - center);
    // A king should do something useful, not merely head for the center.
    // Distance is a gradient, not a proof of a safe route (search handles
    // legality/tactics). Select the strongest task rather than adding many
    // overlapping pawn rewards.
    let escort = forward_reward(k, own, c, 42, 7);
    let enemy_pawns = b.colored_pieces(!c, Piece::Pawn);
    let threats = (enemy_pawns & enemy_half(!c)) & !enemy;
    let blockade = forward_reward(k, enemy, !c, 54, 9).max(forward_reward(k, threats, !c, 36, 6));
    let defend = nearest_reward(
        k,
        b.colored_pieces(c, Piece::Pawn) & info.all[(!c) as usize],
        24,
        4,
    );
    let other = b.king(!c);
    let opposition = if info.total_phase(b) == 0
        && !own.is_empty()
        && (k.file() == other.file() || k.rank() == other.rank())
        && distance(k, other) == 2
        && b.side_to_move() != c
    {
        8
    } else {
        0
    };
    // With queens gone, absent pawn shelter alone matters far less. Still
    // penalize real rook/minor pressure into the king zone; pawn and king
    // control are part of ordinary endgame opposition, not mating force.
    let attackers = b.colors(!c) & !(b.pieces(Piece::Pawn) | b.pieces(Piece::King));
    let pressure = attackers
        .into_iter()
        .fold(BitBoard::EMPTY, |a, s| a | info.attacks[s as usize]);
    let zone = get_king_moves(k) | k.bitboard();
    let danger = pop(pressure & zone);
    let exposure = shelter * phase / 48 + danger * (phase.min(4) + 2);
    active + escort.max(blockade).max(defend) + opposition - exposure
}
fn king_position(b: &Board, info: &PositionInfo, c: Color, own: BitBoard, enemy: BitBoard) -> i32 {
    let phase = info.phase(b, !c);
    let shelter = if phase == 0 { 0 } else { king_shelter(b, c) };
    let blend = info.blend(b);
    if blend == 6 {
        return queenless_king(b, info, c, own, enemy, shelter, phase);
    }
    let zone = get_king_moves(b.king(c)) | b.king(c).bitboard();
    let danger = pop(info.all[(!c) as usize] & zone);
    // Preserve original middlegame shelter/exposure outside the taper.
    let exposure = (shelter + (shelter * danger / 12).min(40)) * phase / 12;
    let old = endgame_king(b, c, own, enemy, phase, info.total_phase(b)) - exposure;
    if blend == 0 {
        old
    } else {
        (old * (6 - blend) + queenless_king(b, info, c, own, enemy, shelter, phase) * blend) / 6
    }
}

/// Seirawan, Winning Chess Endings ch. 2 examples 12–16, and his
/// own orthodox-chess comments in Seirawan Chess Endings 1 and 3:
/// usable promotion routes and the blockade (not just pawn rank) matter.
/// The following scale is an explicit pilot hypothesis, not a claim of
/// a forced promotion. Give one strongest contested route per side.
#[cfg(feature = "promotion-route-experiment")]
fn promotion_route_terms(b: &Board, info: &PositionInfo, c: Color) -> (i32, i32) {
    let phase = phase_raw(b, Color::White) + phase_raw(b, Color::Black);
    let scale = queenless_king_blend(b);
    if phase == 0 || scale == 0 {
        return (0, 0);
    }
    // Advancement check below covers both colors. Avoid building attack
    // unions when nothing can qualify.
    if info.pawn_facts.leading[c as usize].is_empty() {
        return (0, 0);
    }
    let advanced = info.pawn_facts.leading[c as usize] & enemy_half(c);
    if advanced.is_empty() {
        return (0, 0);
    }
    let useful = |side: Color| {
        let pinned = info.pinned[side as usize];
        if pinned.is_empty() {
            info.all[side as usize]
        } else {
            b.colors(side).into_iter().fold(BitBoard::EMPTY, |a, s| {
                a | space_reach(b, side, pinned, s, info.attacks[s as usize])
            })
        }
    };
    let ours = useful(c);
    let theirs = useful(!c);
    let defender = b.king(!c);
    let behind_rook = |side: Color, p: Square| {
        b.colored_pieces(side, Piece::Rook).into_iter().any(|s| {
            s.file() == p.file()
                && advancement(s, c) < advancement(p, c)
                && space_reach(
                    b,
                    side,
                    info.pinned[side as usize],
                    s,
                    info.attacks[s as usize],
                )
                .has(p)
        })
    };
    let mut best = (0, 0);
    for p in advanced {
        if b.side_to_move() != c && theirs.has(p) && !ours.has(p) {
            // A free capture is not a promotion threat.
            continue;
        }
        let own_rear = behind_rook(c, p);
        let enemy_rear = behind_rook(!c, p);
        let steps = 7 - advancement(p, c);
        let mut next = p;
        let mut quality = 0;
        let mut space = 0;
        let mut clear = true;
        for turn in 1..=steps {
            next = ahead(next, c).unwrap();
            if b.occupied().has(next)
                || (info.pinned[c as usize].has(p) && !get_line_rays(b.king(c), p).has(next))
            {
                clear = false;
                break;
            }
            let attack = ours.has(next) || own_rear;
            // A defender king can potentially intercept by the time this
            // square is reached. Ignore obstacles to its route to stay
            // conservative. The piece-control maps alone are not a proof.
            let king_can_stop =
                distance(defender, next) <= turn + i32::from(b.side_to_move() != c) && !attack;
            let defend = theirs.has(next) || enemy_rear || king_can_stop;
            quality += if !defend {
                2
            } else if attack {
                1
            } else {
                0
            };
            space += (attack as i32) - (defend as i32);
        }
        if !clear {
            continue;
        }
        // A one-move opportunity receives at most one pawn's nominal
        // temporal credit, diluted by distance and opposed route squares.
        // A separate smaller Space credit values actual control along the
        // route. The underlying pawn/material and King Position stay intact.
        let base = 100 / steps;
        let time = base * quality * scale / (2 * steps * 6);
        let route_space = base * space * scale / (4 * steps * 6);
        if time + route_space > best.0 + best.1 {
            best = (time, route_space);
        }
    }
    best
}

/// Explain the optional named contribution separately from the frozen
/// baseline terms. The ordinary leaf evaluator continues to reuse its
/// existing PositionInfo; this fresh calculation is useful to callers
/// verifying cache parity and displaying the contribution.
#[cfg(feature = "promotion-route-experiment")]
pub fn promotion_route_deltas(b: &Board, c: Color) -> (i32, i32) {
    let info = PositionInfo::new(b);
    let ours = promotion_route_terms(b, &info, c);
    let theirs = promotion_route_terms(b, &info, !c);
    (ours.0 - theirs.0, ours.1 - theirs.1)
}

/// A source-aligned candidate: the five published categories remain the
/// only terms. All contextual weights are explicit engineering hypotheses,
/// not a numerical evaluation function authored by Seirawan.
/// Static, discounted Force immediately available to the side with the
/// move. A defended target is credited only for its value in excess of a
/// cheaper attacker. Count one best opportunity, never sum mutually
/// exclusive moves. No actual board move, SEE chain, or tactical search.
/// While in check, consider only a capturable checking piece (single
/// check for nonking captures); check is not immunity from exchange.
#[cfg(all(
    feature = "available-force",
    any(test, not(feature = "profile-reserve-masks"))
))]
#[inline]
fn available_force(b: &Board, info: &PositionInfo) -> i32 {
    let us = b.side_to_move();
    let them = !us;
    let a = &info.available_attacks;
    let pawns = a[Piece::Pawn as usize];
    let minors = a[Piece::Knight as usize] | a[Piece::Bishop as usize];
    let rooks = a[Piece::Rook as usize];
    let queens = a[Piece::Queen as usize];
    let king = a[Piece::King as usize];
    let nonking = pawns | minors | rooks | queens;
    let defended = info.available_defended;
    let checkers = b.checkers();
    if !checkers.is_empty() {
        let mut best = 0;
        let k = b.king(us);
        let single = checkers.len() == 1;
        for target in checkers {
            let Some(victim) = b.piece_on(target) else {
                continue;
            };
            if victim == Piece::King {
                continue;
            }
            let value = SEIRAWAN_VALUES[victim as usize];
            // FIDE attack geometry, including pinned pieces, limits king
            // captures. Vacating the king and checker exposes any x-rays.
            if king.has(target) {
                let occupied = b.occupied() & !k.bitboard() & !target.bitboard();
                let enemy = b.colors(them);
                let bishop_like = b.pieces(Piece::Bishop) | b.pieces(Piece::Queen);
                let rook_like = b.pieces(Piece::Rook) | b.pieces(Piece::Queen);
                let enemy_attack = (get_bishop_moves(target, occupied) & bishop_like)
                    | (get_rook_moves(target, occupied) & rook_like)
                    | (get_knight_moves(target) & b.pieces(Piece::Knight))
                    | (get_pawn_attacks(target, us) & b.pieces(Piece::Pawn))
                    | (get_king_moves(target) & b.pieces(Piece::King));
                if (enemy_attack & enemy).is_empty() {
                    best = best.max(value);
                }
            }
            if !single || !nonking.has(target) {
                continue;
            }
            let gain = if !defended.has(target) {
                value
            } else if pawns.has(target) {
                (value - 100).max(0)
            } else if minors.has(target) {
                (value - 300).max(0)
            } else if rooks.has(target) {
                (value - 500).max(0)
            } else {
                (value - 900).max(0)
            };
            best = best.max(gain);
        }
        return best / 2;
    }
    let attacked = nonking | king;
    let loose = attacked & !defended & b.colors(them);
    let enemy_queens = b.colored_pieces(them, Piece::Queen);
    let enemy_rooks = b.colored_pieces(them, Piece::Rook);
    let enemy_minors =
        b.colored_pieces(them, Piece::Knight) | b.colored_pieces(them, Piece::Bishop);
    // Ordered maxima are exact for Seirawan's 1/3/3/5/9 point scale and
    // the one fixed-board exchange estimate. No count/stack of targets.
    if !(loose & enemy_queens).is_empty() {
        450
    } else if !(defended & pawns & enemy_queens).is_empty() {
        400
    } else if !(defended & minors & enemy_queens).is_empty() {
        300
    } else if !(loose & enemy_rooks).is_empty() {
        250
    } else if !(defended & ((rooks & enemy_queens) | (pawns & enemy_rooks))).is_empty() {
        200
    } else if !(loose & enemy_minors).is_empty() {
        150
    } else if !(defended & ((minors & enemy_rooks) | (pawns & enemy_minors))).is_empty() {
        100
    } else if !(loose & b.colored_pieces(them, Piece::Pawn)).is_empty() {
        50
    } else {
        0
    }
}

/// Raw attack geometry on a target using only an occupancy mask. All
/// piece identities stay on their initial squares; vacated origins are
/// removed by occupancy. The moving target's identity never attacks itself.
#[cfg(feature = "local-force-reserves")]
#[inline]
fn ledger_attackers(b: &Board, side: Color, target: Square, occupied: BitBoard) -> BitBoard {
    let queens = b.pieces(Piece::Queen);
    ((get_bishop_moves(target, occupied) & (b.pieces(Piece::Bishop) | queens))
        | (get_rook_moves(target, occupied) & (b.pieces(Piece::Rook) | queens))
        | (get_knight_moves(target) & b.pieces(Piece::Knight))
        | (get_pawn_attacks(target, !side) & b.pieces(Piece::Pawn))
        | (get_king_moves(target) & b.pieces(Piece::King)))
        & b.colors(side)
        & occupied
}

#[cfg(feature = "local-force-reserves")]
#[inline]
fn ledger_legal_origins(
    b: &Board,
    side: Color,
    target: Square,
    occupied: BitBoard,
    mut attackers: BitBoard,
) -> BitBoard {
    if attackers.is_empty() {
        return attackers;
    }
    let king = b.king(side);
    // No off-ray pin can constrain an attacker not on a king ray.
    if (attackers & (get_bishop_rays(king) | get_rook_rays(king))).is_empty() {
        return attackers;
    }
    let queens = b.pieces(Piece::Queen);
    let snipers = b.colors(!side)
        & occupied
        & ((get_bishop_rays(king) & (b.pieces(Piece::Bishop) | queens))
            | (get_rook_rays(king) & (b.pieces(Piece::Rook) | queens)));
    for sniper in snipers {
        let blockers = get_between_rays(king, sniper) & occupied;
        if blockers.len() == 1
            && !(blockers & attackers).is_empty()
            && !get_line_rays(king, sniper).has(target)
        {
            attackers &= !blockers;
        }
    }
    attackers
}

#[cfg(feature = "local-force-reserves")]
#[inline]
fn ledger_least(b: &Board, a: BitBoard) -> Option<Square> {
    for pieces in [
        b.pieces(Piece::Pawn),
        b.pieces(Piece::Knight) | b.pieces(Piece::Bishop),
        b.pieces(Piece::Rook),
        b.pieces(Piece::Queen),
        b.pieces(Piece::King),
    ] {
        if let Some(s) = (a & pieces).into_iter().next() {
            return Some(s);
        }
    }
    None
}

/// One deterministic local exchange ledger. Vacating a participant can
/// reveal previously blocked reserves or release an absolute pin. No move
/// is played on the Board and no alternate capture/reply tree is searched.
#[cfg(feature = "local-force-reserves")]
#[inline]
fn reserve_exchange(b: &Board, target: Square, double_check: bool, initial_pins: BitBoard) -> i32 {
    let Some(mut victim) = b.piece_on(target) else {
        return 0;
    };
    if victim == Piece::King {
        return 0;
    }
    let mut occupied = b.occupied();
    let mut side = b.side_to_move();
    let mut credits = [0i32; 32];
    let mut n = 0;
    loop {
        let raw = ledger_attackers(b, side, target, occupied);
        let mut a = if n == 0 {
            // Reuse exact pins from initial PositionInfo. Subsequent reserve
            // transfers can expose new pins and must recompute geometry.
            let mut a = raw;
            let king = b.king(side);
            for pinned in raw & initial_pins {
                if !get_line_rays(king, pinned).has(target) {
                    a &= !pinned.bitboard();
                }
            }
            a
        } else {
            ledger_legal_origins(b, side, target, occupied, raw)
        };
        if n == 0 && double_check {
            a &= b.pieces(Piece::King);
        }
        let Some(s) = ledger_least(b, a) else {
            break;
        };
        let piece = b.piece_on(s).unwrap();
        let next = occupied & !s.bitboard();
        if piece == Piece::King {
            if !ledger_attackers(b, !side, target, next).is_empty() {
                break;
            }
            credits[n] = SEIRAWAN_VALUES[victim as usize];
            n += 1;
            break;
        }
        let promotes = piece == Piece::Pawn
            && target.rank() as usize == if side == Color::White { 7 } else { 0 };
        credits[n] = SEIRAWAN_VALUES[victim as usize] + if promotes { 800 } else { 0 };
        n += 1;
        victim = if promotes { Piece::Queen } else { piece };
        occupied = next;
        side = !side;
    }
    let mut gain = 0;
    for &credit in credits[..n].iter().rev() {
        gain = (credit - gain).max(0);
    }
    gain
}

#[cfg(feature = "local-force-reserves")]
#[inline]
fn local_force_reserves(b: &Board, info: &PositionInfo) -> i32 {
    let us = b.side_to_move();
    let checkers = b.checkers();
    let targets = if checkers.is_empty() {
        #[cfg(feature = "profile-reserve-masks")]
        let reach = info.reserve_reach;
        #[cfg(not(feature = "profile-reserve-masks"))]
        let reach = info
            .available_attacks
            .iter()
            .copied()
            .fold(BitBoard::EMPTY, |a, b| a | b);
        b.colors(!us) & !b.pieces(Piece::King) & reach
    } else {
        checkers
    };
    // Process high nominal material first. A local ledger can never earn
    // more than the starting victim plus a first-capture promotion bonus;
    // do not examine a target that cannot improve the current maximum.
    #[cfg(feature = "profile-reserve-masks")]
    let pawn_reach = info.reserve_pawn_reach;
    #[cfg(not(feature = "profile-reserve-masks"))]
    let pawn_reach = info.available_attacks[Piece::Pawn as usize];
    let mut gain = 0;
    let groups = [
        (b.pieces(Piece::Queen), 900),
        (b.pieces(Piece::Rook), 500),
        (b.pieces(Piece::Bishop) | b.pieces(Piece::Knight), 300),
        (b.pieces(Piece::Pawn), 100),
    ];
    for (pieces, value) in groups {
        for target in targets & pieces {
            let promotion = target.rank() as usize == if us == Color::White { 7 } else { 0 }
                && pawn_reach.has(target);
            if gain >= value + if promotion { 800 } else { 0 } {
                continue;
            }
            gain = gain.max(reserve_exchange(
                b,
                target,
                checkers.len() > 1,
                info.pinned[us as usize],
            ));
        }
    }
    gain * 3 / 4
}

pub fn seirawan_terms(b: &Board, c: Color) -> Terms {
    seirawan_terms_with_pawns(b, c, PawnFacts::new(b))
}
fn seirawan_terms_with_pawns(b: &Board, c: Color, pawn_facts: PawnFacts) -> Terms {
    let info = PositionInfo::with_pawns(b, pawn_facts);
    let own = info.material(b, c);
    let enemy = info.material(b, !c);
    let delta = own - enemy;
    let phase = info.total_phase(b);
    let space = info.raw_space(b, c);
    let other_space = info.raw_space(b, !c);
    let passers = pawn_facts.passers[c as usize];
    let other_passers = pawn_facts.passers[(!c) as usize];
    // A small move-right premium, more relevant when the center isn't locked.
    // It vanishes in pure pawn endings, where opposition may reverse its value.
    let tempo = (5 - central_locks(b)) * phase / 24;
    let initiative = if b.side_to_move() == c { tempo } else { -tempo };
    #[allow(unused_mut)]
    let mut terms = Terms {
        force: delta
            + round_ratio(100 * delta, own + enemy + 100)
            + king_sector_advantage(b, &info, c)
            - king_sector_advantage(b, &info, !c)
            + weak_target_force(b, &info, c)
            - weak_target_force(b, &info, !c),
        time: if cfg!(feature = "profile-static-space") && phase == 0 {
            0
        } else {
            round_ratio(
                5 * (effective_development(b, &info, c) - effective_development(b, &info, !c))
                    * phase,
                24,
            )
        } + initiative
            + free_pawn_race_scaled(b, c, passers, phase)
            - free_pawn_race_scaled(b, !c, other_passers, phase),
        space: round_ratio(100 * (space - other_space), space + other_space + 12)
            + rook_file_activity(b, &info, c)
            - rook_file_activity(b, &info, !c),
        pawn_structure: refined_pawns(b, &info, c, passers)
            - refined_pawns(b, &info, !c, other_passers),
        king_safety: king_position(b, &info, c, passers, other_passers)
            - king_position(b, &info, !c, other_passers, passers),
    };
    #[cfg(feature = "available-force")]
    {
        #[cfg(not(feature = "local-force-reserves"))]
        let opportunity = available_force(b, &info);
        #[cfg(feature = "local-force-reserves")]
        let opportunity = local_force_reserves(b, &info);
        terms.force += if c == b.side_to_move() {
            opportunity
        } else {
            -opportunity
        };
    }
    #[cfg(feature = "kbn-corner-experiment")]
    {
        let context = crate::endgame::EndgameContext::new(b);
        terms.king_safety += context.bishop_knight_corner(c) - context.bishop_knight_corner(!c);
    }
    #[cfg(feature = "kbb-corner-experiment")]
    {
        let context = crate::endgame::EndgameContext::new(b);
        terms.king_safety += context.two_bishops_corner(c) - context.two_bishops_corner(!c);
    }
    #[cfg(feature = "promotion-route-experiment")]
    {
        let ours = promotion_route_terms(b, &info, c);
        let theirs = promotion_route_terms(b, &info, !c);
        terms.time += ours.0 - theirs.0;
        terms.space += ours.1 - theirs.1;
    }
    terms
}

#[cfg(test)]
mod source_tests {
    use super::*;
    #[cfg(feature = "available-force")]
    #[test]
    fn available_force_matches_independent_static_children() {
        let rows = include_str!("../tests/available-force-children.tsv");
        let mut checked = 0;
        let mut n = 0;
        for row in rows.lines() {
            let (fen, delta) = row.split_once('\t').unwrap();
            let b: Board = fen.parse().unwrap();
            let expected: i32 = delta.parse().unwrap();
            let side = b.side_to_move();
            let info = PositionInfo::new(&b);
            assert_eq!(
                available_force(&b, &info) * if side == Color::White { 1 } else { -1 },
                expected,
                "{fen}"
            );
            checked += usize::from(!b.checkers().is_empty());
            n += 1;
        }
        assert!(n > 5000 && checked > 100);
    }

    #[cfg(feature = "profile-weak-areas")]
    #[test]
    fn shared_weak_areas_match_independent_piece_scans() {
        for line in include_str!("../tests/local-force-reserves-children.tsv").lines() {
            let b: Board = line.split_once('\t').unwrap().0.parse().unwrap();
            let info = PositionInfo::new(&b);
            for c in [Color::White, Color::Black] {
                let enemy = (!c) as usize;
                let targets =
                    (info.isolated[enemy] | info.backward[enemy]) & !radius_two(b.king(!c));
                let mut best = 0;
                for p in targets {
                    let area = get_king_moves(p) | p.bitboard();
                    let mut advantage = 0;
                    for color in [c, !c] {
                        for s in b.colors(color) & !b.pieces(Piece::King) {
                            if !((info.attacks[s as usize] | s.bitboard()) & area).is_empty() {
                                let v = SEIRAWAN_VALUES[b.piece_on(s).unwrap() as usize];
                                advantage += if color == c { v } else { -v };
                            }
                        }
                    }
                    let abs_balance = if c == Color::White {
                        advantage
                    } else {
                        -advantage
                    };
                    assert_eq!(info.weak_balance[p as usize] as i32, abs_balance, "{b} {p}");
                    if !(info.all[c as usize] & area).is_empty() {
                        best = best.max((advantage.max(0) / 30).min(25));
                    }
                }
                assert_eq!(weak_target_force(&b, &info, c), best, "{b}");
            }
        }
    }
    #[cfg(feature = "profile-static-space")]
    #[test]
    fn static_space_table_agrees_with_geometry() {
        for c in [Color::White, Color::Black] {
            for i in 0..64 {
                let s = Square::index_const(i);
                for (piece, a) in [
                    (Piece::Pawn, get_pawn_attacks(s, c)),
                    (Piece::Knight, get_knight_moves(s)),
                    (Piece::King, get_king_moves(s)),
                ] {
                    assert_eq!(
                        STATIC_SPACE_COUNTS[c as usize][piece as usize][i] as i32,
                        pop(a & enemy_half(c))
                    );
                }
            }
        }
    }
    #[cfg(feature = "profile-reserve-masks")]
    #[test]
    fn reserve_reach_matches_previous_shared_masks() {
        for row in include_str!("../tests/local-force-reserves-children.tsv").lines() {
            let b: Board = row.split_once('\t').unwrap().0.parse().unwrap();
            let info = PositionInfo::new(&b);
            assert_eq!(
                info.reserve_reach,
                info.available_attacks
                    .iter()
                    .copied()
                    .fold(BitBoard::EMPTY, |a, b| a | b)
            );
            assert_eq!(
                info.reserve_pawn_reach,
                info.available_attacks[Piece::Pawn as usize]
            );
        }
    }
    #[cfg(feature = "profile-material-facts")]
    #[test]
    fn cached_material_facts_are_exact() {
        for row in include_str!("../tests/local-force-reserves-children.tsv").lines() {
            let b: Board = row.split_once('\t').unwrap().0.parse().unwrap();
            let facts = MaterialFacts::new(&b);
            for c in [Color::White, Color::Black] {
                assert_eq!(facts.material[c as usize], seirawan_material(&b, c));
                assert_eq!(facts.phase[c as usize], phase_of(&b, c));
            }
            assert_eq!(
                facts.total,
                phase_of(&b, Color::White) + phase_of(&b, Color::Black)
            );
            assert_eq!(facts.blend, queenless_king_blend(&b));
        }
    }
    #[cfg(feature = "local-force-reserves")]
    #[test]
    fn reserve_force_matches_independent_static_children() {
        let mut n = 0;
        let mut checked = 0;
        for row in include_str!("../tests/local-force-reserves-children.tsv").lines() {
            let (fen, delta) = row.split_once('\t').unwrap();
            let b: Board = fen.parse().unwrap();
            let expected: i32 = delta.parse().unwrap();
            let sign = if b.side_to_move() == Color::White {
                1
            } else {
                -1
            };
            assert_eq!(
                local_force_reserves(&b, &PositionInfo::new(&b)) * sign,
                expected,
                "{fen}"
            );
            checked += usize::from(!b.checkers().is_empty());
            n += 1;
        }
        assert!(n > 10000 && checked > 100);
        println!("Verified {n} local-reserve children, {checked} checked");
    }

    #[cfg(feature = "promotion-route-experiment")]
    #[test]
    fn promotion_routes_guard_phase_and_intervention() {
        let free: Board = "7k/8/4P3/8/8/8/8/R6K w - - 0 1".parse().unwrap();
        let block: Board = "4k3/8/4P3/8/8/8/8/R6K w - - 0 1".parse().unwrap();
        let covered: Board = "5k2/8/4P3/8/8/8/8/R6K w - - 0 1".parse().unwrap();
        let score = |b: &Board| promotion_route_terms(b, &PositionInfo::new(b), Color::White).0;
        assert!(score(&free) > score(&covered));
        assert!(score(&free) > score(&block));
        let rear: Board = "7k/8/4P3/8/8/8/8/4R2K w - - 0 1".parse().unwrap();
        assert!(
            promotion_route_terms(&rear, &PositionInfo::new(&rear), Color::White).1
                > promotion_route_terms(&free, &PositionInfo::new(&free), Color::White).1
        );
        for fen in [
            "7k/8/4P3/8/8/8/8/7K w - - 0 1",
            "7k/8/4P3/8/8/8/8/1Q5K w - - 0 1",
            "7k/4p3/4P3/8/8/8/8/R6K w - - 0 1",
            "7k/4R3/4P3/8/8/8/8/7K w - - 0 1",
            "7k/8/4P3/8/8/8/7K/4r3 b - - 0 1",
            "7k/5b2/4P3/3K4/8/8/8/R7 w - - 0 1",
        ] {
            let b: Board = fen.parse().unwrap();
            assert_eq!(score(&b), 0, "{fen}");
        }
        let mirror: Board = "r6k/8/8/8/8/4p3/8/7K b - - 0 1".parse().unwrap();
        assert_eq!(
            promotion_route_terms(&free, &PositionInfo::new(&free), Color::White),
            promotion_route_terms(&mirror, &PositionInfo::new(&mirror), Color::Black)
        );
        assert_eq!(
            promotion_route_terms(
                &Board::default(),
                &PositionInfo::new(&Board::default()),
                Color::White
            ),
            (0, 0)
        );
    }

    #[test]
    fn bitboard_geometry_matches_original() {
        let mut rng = 0x123456789abcdefu64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        for k in Square::ALL {
            for t in Square::ALL {
                for (base, step) in [(12, 3), (10, 2), (42, 7), (54, 9), (36, 6), (24, 4)] {
                    assert_eq!(
                        nearest_reward_fast(k, t.bitboard(), base, step),
                        nearest_reward_original(k, t.bitboard(), base, step)
                    );
                }
            }
            for _ in 0..64 {
                let targets = BitBoard(next() & next() & next());
                for (base, step) in [(12, 3), (10, 2), (42, 7), (54, 9), (36, 6), (24, 4)] {
                    assert_eq!(
                        nearest_reward_fast(k, targets, base, step),
                        nearest_reward_original(k, targets, base, step)
                    );
                }
                for c in [Color::White, Color::Black] {
                    let shifted = targets
                        .into_iter()
                        .filter_map(|s| ahead(s, c))
                        .fold(BitBoard::EMPTY, |acc, s| acc | s.bitboard());
                    assert_eq!(shift_forward(targets, c), shifted);
                }
            }
        }
        let mut boards = 0;
        for _ in 0..80 {
            let mut b = Board::default();
            for _ in 0..150 {
                for c in [Color::White, Color::Black] {
                    assert_eq!(
                        pawn_wing_majority_fast(&b, c),
                        pawn_wing_majority_original(&b, c),
                        "{b}"
                    );
                }
                boards += 1;
                let mut moves = Vec::new();
                b.generate_moves(|m| {
                    moves.extend(m);
                    false
                });
                if moves.is_empty() {
                    break;
                }
                b.play_unchecked(moves[next() as usize % moves.len()]);
            }
        }
        assert!(boards > 5000);
    }
    #[test]
    fn cached_pawn_facts_preserve_frozen_scores() {
        let mut cache = PawnCache::default();
        for ((((line, frozen), space), time), delta) in include_str!("../tests/reference.tsv")
            .lines()
            .zip(include_str!("../tests/source-aligned.tsv").lines())
            .zip(include_str!("../tests/source-aligned-space-v013.tsv").lines())
            .zip(include_str!("../tests/source-aligned-time-v014.tsv").lines())
            .zip(
                if cfg!(feature = "local-force-reserves") {
                    include_str!("../tests/local-force-reserves-reference.tsv")
                } else {
                    include_str!("../tests/available-force-reference.tsv")
                }
                .lines(),
            )
        {
            let board: Board = line.split('\t').next().unwrap().parse().unwrap();
            let expected: Vec<i32> = frozen.split(',').map(|n| n.parse().unwrap()).collect();
            let actual = seirawan_terms_with_pawns(&board, Color::White, cache.get(&board));
            assert_eq!(
                [actual.force, actual.pawn_structure],
                [
                    expected[0]
                        + if cfg!(feature = "available-force") {
                            delta.parse::<i32>().unwrap()
                        } else {
                            0
                        },
                    expected[3]
                ],
                "{board}"
            );
            // Frozen data is the v0.19 baseline. Check exact baseline plus
            // the named opt-in contribution using fresh (uncached) geometry.
            #[cfg(feature = "promotion-route-experiment")]
            let (time_delta, space_delta) = promotion_route_deltas(&board, Color::White);
            #[cfg(not(feature = "promotion-route-experiment"))]
            let (time_delta, space_delta) = (0, 0);
            assert_eq!(
                actual.space,
                space.parse::<i32>().unwrap() + space_delta,
                "{board}"
            );
            assert_eq!(
                actual.time,
                time.parse::<i32>().unwrap() + time_delta,
                "{board}"
            );
            assert_eq!(actual, seirawan_terms(&board, Color::White), "{board}");
            if queenless_king_blend(&board) == 0 {
                assert_eq!(actual.king_safety, expected[4], "{board}");
            }
        }
        // Same pawn key and material, but the rook on d2 attacks a weak
        // pawn that the rook on a2 does not. Dynamic pressure is not cached.
        let quiet: Board = "4k3/8/8/3p4/8/3P4/r7/4K3 w - - 0 1".parse().unwrap();
        let pressure: Board = "4k3/8/8/3p4/8/3P4/3r4/4K3 w - - 0 1".parse().unwrap();
        let quiet_terms = seirawan_terms_with_pawns(&quiet, Color::White, cache.get(&quiet));
        let pressure_terms =
            seirawan_terms_with_pawns(&pressure, Color::White, cache.get(&pressure));
        assert_eq!(quiet_terms, seirawan_terms(&quiet, Color::White));
        assert_eq!(pressure_terms, seirawan_terms(&pressure, Color::White));
        assert_eq!(
            pressure_terms.pawn_structure,
            quiet_terms.pawn_structure - 6
        );
    }
    #[test]
    fn queenless_king_approaches_action_and_keeps_attack_safety() {
        // Same centrality, but the closer king can help blockade a passed
        // h-pawn sooner. The same idea applies to a threatened own pawn.
        let passed_far: Board = "k6r/8/8/8/8/3K3p/8/1R6 w - - 0 1".parse().unwrap();
        let passed_near: Board = "k6r/8/8/8/8/4K2p/8/1R6 w - - 0 1".parse().unwrap();
        let defense_far: Board = "k7/8/7p/7r/7P/3K4/8/1R6 w - - 0 1".parse().unwrap();
        let defense_near: Board = "k7/8/7p/7r/7P/4K3/8/1R6 w - - 0 1".parse().unwrap();
        let safe: Board = "7k/7r/8/8/3K4/8/8/R7 w - - 0 1".parse().unwrap();
        let pressured: Board = "7k/8/8/7r/3K4/8/8/R7 w - - 0 1".parse().unwrap();
        let own_king = |b: &Board| {
            king_position(
                b,
                &PositionInfo::new(b),
                Color::White,
                passed_pawns(b, Color::White),
                passed_pawns(b, Color::Black),
            )
        };
        assert!(own_king(&passed_near) > own_king(&passed_far));
        assert!(own_king(&defense_near) > own_king(&defense_far));
        assert!(own_king(&safe) > own_king(&pressured));
        assert_eq!(queenless_king_blend(&Board::default()), 0);
        let queen: Board = "7k/7q/8/8/3K4/8/8/R7 w - - 0 1".parse().unwrap();
        assert_eq!(queenless_king_blend(&queen), 0);
    }
    #[test]
    fn tomasdfgh_29_king_retreat_regression() {
        // https://lichess.org/game/87Tk1lti; position before 29...Ka8.
        let b: Board = "1k2r3/1pp2p2/p1p3p1/3nP1Bp/4BP1R/P7/1PP2K2/8 b - - 0 29"
            .parse()
            .unwrap();
        assert_eq!(queenless_king_blend(&b), 5);
        let mut retreat = b.clone();
        retreat.play_unchecked(cozy_chess::util::parse_uci_move(&retreat, "b8a8").unwrap());
        let mut approach = b.clone();
        approach.play_unchecked(cozy_chess::util::parse_uci_move(&approach, "b8c8").unwrap());
        let a = seirawan_terms(&approach, Color::Black);
        let r = seirawan_terms(&retreat, Color::Black);
        assert_eq!(&a.values()[..4], &r.values()[..4]);
        assert!(a.king_safety >= r.king_safety + 15);
    }
    #[test]
    fn pin_space_restricts_only_absolute_pins_symmetrically() {
        // Each valid non-check position is tested with either side to move:
        // this exercises both the cached and off-turn pin detection.
        let cases: &[(&str, Square, Color, &[Square], bool)] = &[
            (
                "r2k3r/1p1b4/2p2p2/p1b1p2p/P1B1P2N/7P/1PP2PP1/2RR2K1",
                Square::D7,
                Color::Black,
                &[],
                true,
            ),
            (
                "4r2k/8/8/8/4N3/8/8/4K3",
                Square::E4,
                Color::White,
                &[],
                true,
            ),
            (
                "7k/8/7b/8/8/4B3/3K4/8",
                Square::E3,
                Color::White,
                &[Square::D2, Square::F4, Square::G5, Square::H6],
                true,
            ),
            (
                "4r2k/8/8/8/4R3/8/8/4K3",
                Square::E4,
                Color::White,
                &[
                    Square::E1,
                    Square::E2,
                    Square::E3,
                    Square::E5,
                    Square::E6,
                    Square::E7,
                    Square::E8,
                ],
                true,
            ),
            (
                "7k/8/8/8/6b1/5P2/4K3/8",
                Square::F3,
                Color::White,
                &[Square::G4],
                true,
            ),
            (
                "4r2k/8/8/8/4P3/8/8/4K3",
                Square::E4,
                Color::White,
                &[],
                true,
            ),
            // A relative pin to a queen, an enemy blocking discovered check,
            // and a ray with two blockers are not absolute pins.
            (
                "4r2k/8/8/8/4N3/8/4Q3/K7",
                Square::E4,
                Color::White,
                &[],
                false,
            ),
            (
                "4r2k/8/8/8/4n3/8/8/4K3",
                Square::E4,
                Color::Black,
                &[],
                false,
            ),
            (
                "4r2k/8/8/8/4N3/4P3/8/4K3",
                Square::E4,
                Color::White,
                &[],
                false,
            ),
            (
                "7k/8/8/8/4N3/2P5/8/K7",
                Square::E4,
                Color::White,
                &[],
                false,
            ),
        ];
        for &(placement, square, color, ray, is_pinned) in cases {
            for turn in ["w", "b"] {
                let b: Board = format!("{placement} {turn} - - 0 23").parse().unwrap();
                let info = PositionInfo::new(&b);
                let geometric = attacks(&b, square, color);
                let expected = if is_pinned {
                    ray.iter()
                        .fold(BitBoard::EMPTY, |mask, sq| mask | sq.bitboard())
                } else {
                    geometric
                };
                assert_eq!(info.pinned[color as usize].has(square), is_pinned, "{b}");
                assert_eq!(
                    space_reach(&b, color, info.pinned[color as usize], square, geometric),
                    expected,
                    "{b}"
                );
                assert_eq!(info.attacks[square as usize], geometric);
                assert_eq!(info.all[color as usize] & geometric, geometric);
            }
        }
    }

    #[test]
    fn pin_space_does_not_change_king_attacks_or_count_impossible_rook_file() {
        // Even an absolutely pinned knight attacks d6 for enemy king legality.
        let b: Board = "4r3/8/2k5/8/4N3/8/8/4K3 b - - 0 1".parse().unwrap();
        let info = PositionInfo::new(&b);
        assert!(info.attacks[Square::E4 as usize].has(Square::D6));
        assert!(!space_reach(
            &b,
            Color::White,
            info.pinned[0],
            Square::E4,
            info.attacks[Square::E4 as usize]
        )
        .has(Square::D6));
        assert!(!b.is_legal(cozy_chess::util::parse_uci_move(&b, "c6d6").unwrap()));
        // A rook pinned horizontally is not controlling its otherwise open
        // vertical file for positional purposes, but its geometry stays intact.
        let b: Board = "7k/8/8/8/K2R3r/8/8/8 w - - 0 1".parse().unwrap();
        let info = PositionInfo::new(&b);
        assert_eq!(rook_file_activity(&b, &info, Color::White), 0);
        assert!(info.attacks[Square::D4 as usize].has(Square::D5));
        assert!(space_reach(
            &b,
            Color::White,
            info.pinned[0],
            Square::D4,
            info.attacks[Square::D4 as usize]
        )
        .has(Square::H4));
        // A direct checker has no intervening pinned piece; its own influence
        // is unaffected even while the other side must answer the check.
        let b: Board = "4r2k/8/8/8/8/8/8/4K3 w - - 0 1".parse().unwrap();
        let info = PositionInfo::new(&b);
        assert!(info.pinned.iter().all(|p| p.is_empty()));
        assert!(info.attacks[Square::E8 as usize].has(Square::E1));
    }

    #[test]
    fn published_force_values() {
        let b: Board = "7k/ppp5/8/8/8/2N5/8/K7 w - - 0 1".parse().unwrap();
        assert_eq!(seirawan_material(&b, Color::White), 300);
        assert_eq!(seirawan_material(&b, Color::Black), 300);
    }
    #[test]
    fn published_space_examples() {
        // Play Winning Chess, ch. 4, illustrative examples 24 and 25.
        let belotti: Board = "rn1qkb1r/4pp1p/3p1np1/2pP4/4P3/2N5/PP3PPP/R1BQ1KNR w - - 0 1"
            .parse()
            .unwrap();
        assert_eq!(
            (
                seirawan_space_count(&belotti, Color::White),
                seirawan_space_count(&belotti, Color::Black)
            ),
            (10, 7)
        );
        let treybal: Board = "6rr/1pqbkn1p/1Pp1p1pP/2Pp1pP1/3P1P2/Q2BPN2/5K1R/7R b - - 0 1"
            .parse()
            .unwrap();
        assert_eq!(
            (
                seirawan_space_count(&treybal, Color::White),
                seirawan_space_count(&treybal, Color::Black)
            ),
            (23, 5)
        );
    }
    #[test]
    fn queenless_development_debt_is_small_and_contextual() {
        let cases: &[(&str, Color, i32)] = &[
            // Knight still on its original square: two useful moves.
            ("6kr/8/8/8/8/2P5/PP6/RN4K1 w - - 0 1", Color::White, 2),
            // Three targets slightly reduce its debt.
            ("6kr/8/8/8/8/8/PP6/RN4K1 w - - 0 1", Color::White, 1),
            // Developed knight, or a knight on a non-original home square.
            ("6kr/8/8/8/8/2P5/PP1N4/R5K1 w - - 0 1", Color::White, 0),
            ("6kr/8/8/8/8/2P5/PP6/R4NK1 w - - 0 1", Color::White, 0),
            // Bishop with open diagonal, versus idle blocked home bishop.
            ("6kr/8/8/8/8/8/8/R1B3K1 w - - 0 1", Color::White, 0),
            ("6kr/8/8/8/8/8/1P1P4/R1B3K1 w - - 0 1", Color::White, 2),
            // No own rook, or a queen remains: no extra debt.
            ("6kr/8/8/8/8/2P5/PP6/1N4K1 w - - 0 1", Color::White, 0),
            ("q5kr/8/8/8/8/2P5/PP6/RN4K1 w - - 0 1", Color::White, 0),
            // Mirror the undeveloped knight for Black.
            ("rn4k1/pp6/2p5/8/8/8/8/6KR b - - 0 1", Color::Black, 2),
        ];
        for &(fen, color, expected) in cases {
            let b: Board = fen.parse().unwrap();
            let info = PositionInfo::new(&b);
            assert_eq!(
                queenless_development_debt(&b, &info, color),
                expected,
                "{b}"
            );
        }
    }
    #[test]
    fn modest_home_development_debt_does_not_force_a_hanging_knight() {
        // Only d2 is an available knight destination, where ...Rxd2 wins
        // it immediately. The modest Time penalty must not outweigh force.
        let b: Board = "3r2k1/8/8/8/8/P1P5/8/RN4K1 w - - 0 1".parse().unwrap();
        let info = PositionInfo::new(&b);
        assert_eq!(queenless_development_debt(&b, &info, Color::White), 2);
        let mut s = crate::search::Search::new(
            Mode::Seirawan,
            3,
            None,
            None,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            true,
            true,
        );
        let r = s.run(&b, &[b.clone()], |_| {});
        assert!(r.mv.is_some_and(|m| b.is_legal(m)));
        assert_ne!(crate::search::uci_move(&b, r.mv.unwrap()), "b1d2");
    }

    #[test]
    fn effective_development_rewards_useful_mobility() {
        let mut rim = Board::default();
        let mut center = Board::default();
        rim.play_unchecked(cozy_chess::util::parse_uci_move(&rim, "b1a3").unwrap());
        center.play_unchecked(cozy_chess::util::parse_uci_move(&center, "g1f3").unwrap());
        assert!(
            seirawan_terms(&center, Color::White).time > seirawan_terms(&rim, Color::White).time
        );
    }
    #[test]
    fn local_force_is_distinct_from_global_material() {
        let b: Board = "r5k1/1b6/8/q6Q/8/3B4/8/5RK1 w - - 0 1".parse().unwrap();
        assert_eq!(
            seirawan_material(&b, Color::White),
            seirawan_material(&b, Color::Black)
        );
        let info = PositionInfo::new(&b);
        assert!(
            king_sector_advantage(&b, &info, Color::White)
                > king_sector_advantage(&b, &info, Color::Black)
        );
    }
    #[test]
    fn free_pawn_race_is_conservative() {
        let b: Board = "7k/8/P7/8/8/8/8/K7 w - - 0 1".parse().unwrap();
        assert!(free_pawn_race(&b, Color::White, passed_pawns(&b, Color::White)) > 0);
        let blocked: Board = "1k6/8/P7/8/8/8/8/K7 w - - 0 1".parse().unwrap();
        assert_eq!(
            free_pawn_race(&blocked, Color::White, passed_pawns(&blocked, Color::White)),
            0
        );
    }
    #[test]
    fn detect_backward_pawn_and_endgame_king_activity() {
        let b: Board = "7k/8/8/2p1p3/2P1P3/3P4/8/K7 w - - 0 1".parse().unwrap();
        assert!(backward_pawn(
            &b,
            &PositionInfo::new(&b),
            Color::White,
            Square::D3
        ));
        let corner: Board = "7k/7p/8/8/4P3/8/8/K7 w - - 0 1".parse().unwrap();
        let active: Board = "7k/7p/8/3K4/4P3/8/8/8 w - - 0 1".parse().unwrap();
        assert!(
            seirawan_terms(&active, Color::White).king_safety
                > seirawan_terms(&corner, Color::White).king_safety
        );
    }
}

pub fn evaluate(b: &Board, mode: Mode) -> i32 {
    let c = b.side_to_move();
    match mode {
        Mode::Material => material(b, c) - material(b, !c),
        Mode::Four => legacy_terms(b, c).sum() - legacy_terms(b, !c).sum(),
        Mode::Five => relative_terms(b, c).sum(),
        Mode::Seirawan => seirawan_terms(b, c).sum(),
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

#[cfg(test)]
mod profile_benchmark {
    use super::*;
    #[test]
    #[ignore = "explicit CPU microbenchmark"]
    fn profile_terms() {
        use std::{hint::black_box, time::Instant};
        let boards: Vec<Board> = include_str!("../tests/reference.tsv")
            .lines()
            .map(|l| l.split('\t').next().unwrap().parse().unwrap())
            .collect();
        let info: Vec<_> = boards.iter().map(PositionInfo::new).collect();
        let passes: Vec<_> = boards
            .iter()
            .map(|b| [passed_pawns(b, Color::White), passed_pawns(b, Color::Black)])
            .collect();
        let n = boards.len();
        let reps = 500;
        let run = |name: &str, f: &dyn Fn(usize) -> i32| {
            let start = Instant::now();
            let mut check = 0i64;
            for _ in 0..reps {
                for i in 0..n {
                    check += black_box(f(black_box(i))) as i64;
                }
            }
            println!(
                "{name:24} {:8.1} ns/position checksum {}",
                start.elapsed().as_nanos() as f64 / (n * reps) as f64,
                check
            );
        };
        run("full legacy", &|i| {
            relative_terms(&boards[i], Color::White).sum()
        });
        run("full aligned", &|i| {
            seirawan_terms(&boards[i], Color::White).sum()
        });
        run("attack preprocessing", &|i| {
            let t = black_box(PositionInfo::new(&boards[i]));
            pop(t.all[0]) + pop(t.all[1])
        });
        #[cfg(feature = "available-force")]
        run("available force", &|i| {
            available_force(&boards[i], &info[i])
        });
        run("material + phase", &|i| {
            let b = &boards[i];
            seirawan_material(b, Color::White)
                + seirawan_material(b, Color::Black)
                + phase_of(b, Color::White)
                + phase_of(b, Color::Black)
        });
        run("king sector", &|i| {
            let b = &boards[i];
            let t = &info[i];
            king_sector_advantage(b, t, Color::White) + king_sector_advantage(b, t, Color::Black)
        });
        run("weak target force", &|i| {
            let b = &boards[i];
            let t = &info[i];
            weak_target_force(b, t, Color::White) + weak_target_force(b, t, Color::Black)
        });
        run("effective development", &|i| {
            let b = &boards[i];
            let t = &info[i];
            effective_development(b, t, Color::White)
                + effective_development(b, t, Color::Black)
                + central_locks(b)
        });
        run("raw space + rook file", &|i| {
            let b = &boards[i];
            let t = &info[i];
            t.raw_space(b, Color::White)
                + t.raw_space(b, Color::Black)
                + rook_file_activity(b, t, Color::White)
                + rook_file_activity(b, t, Color::Black)
        });
        run("passed pawn detection", &|i| {
            let b = &boards[i];
            pop(passed_pawns(b, Color::White)) + pop(passed_pawns(b, Color::Black))
        });
        run("refined pawns", &|i| {
            let b = &boards[i];
            let t = &info[i];
            refined_pawns(b, t, Color::White, passes[i][0])
                + refined_pawns(b, t, Color::Black, passes[i][1])
        });
        run("pawn race", &|i| {
            let b = &boards[i];
            free_pawn_race(b, Color::White, passes[i][0])
                + free_pawn_race(b, Color::Black, passes[i][1])
        });
        run("king position", &|i| {
            let b = &boards[i];
            let t = &info[i];
            king_position(b, t, Color::White, passes[i][0], passes[i][1])
                + king_position(b, t, Color::Black, passes[i][1], passes[i][0])
        });
    }
}
