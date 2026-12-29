use cozy_chess::{Board, Color};
use seirawan_system::{
    eval::{self, Mode},
    search::{legal_moves, uci_move},
};
#[test]
fn python_reference_positions() {
    let mut n = 0;
    for ((((line, frozen), king), space), time) in include_str!("reference.tsv")
        .lines()
        .zip(include_str!("source-aligned.tsv").lines())
        .zip(include_str!("source-aligned-king-v012.tsv").lines())
        .zip(include_str!("source-aligned-space-v013.tsv").lines())
        .zip(include_str!("source-aligned-time-v014.tsv").lines())
    {
        let parts: Vec<_> = line.split('\t').collect();
        assert_eq!(parts.len(), 4);
        let b: Board = parts[0]
            .parse()
            .unwrap_or_else(|_| panic!("Invalid FEN: {}", parts[0]));
        let expected: Vec<i32> = parts[1].split(',').map(|s| s.parse().unwrap()).collect();
        let actual = [
            eval::relative_terms(&b, Color::White).values(),
            eval::relative_terms(&b, Color::Black).values(),
        ]
        .concat();
        assert_eq!(actual, expected, "{}: terms", parts[0]);
        let aligned_white = eval::seirawan_terms(&b, Color::White).values();
        let expected_aligned: Vec<i32> = frozen.split(',').map(|n| n.parse().unwrap()).collect();
        #[cfg(feature = "available-force")]
        let force_delta: i32 = if cfg!(feature = "local-force-reserves") {
            include_str!("local-force-reserves-reference.tsv")
        } else {
            include_str!("available-force-reference.tsv")
        }
        .lines()
        .nth(n)
        .unwrap()
        .parse()
        .unwrap();
        #[cfg(not(feature = "available-force"))]
        let force_delta = 0;
        assert_eq!(
            [aligned_white[0], aligned_white[3]],
            [expected_aligned[0] + force_delta, expected_aligned[3]],
            "{}: frozen force and pawn scores",
            parts[0]
        );
        #[cfg(feature = "promotion-route-experiment")]
        let (route_time, route_space) = eval::promotion_route_deltas(&b, Color::White);
        #[cfg(not(feature = "promotion-route-experiment"))]
        let (route_time, route_space) = (0, 0);
        assert_eq!(
            aligned_white[2],
            space.parse::<i32>().unwrap() + route_space,
            "{}: independent pin-aware space",
            parts[0]
        );
        assert_eq!(
            aligned_white[1],
            time.parse::<i32>().unwrap() + route_time,
            "{}: independent queenless home-minor time",
            parts[0]
        );
        if eval::queenless_king_blend(&b) == 0 {
            assert_eq!(
                aligned_white[4], expected_aligned[4],
                "{}: frozen non-endgame king score",
                parts[0]
            );
        }
        assert_eq!(
            aligned_white[4],
            king.parse::<i32>().unwrap(),
            "{}: frozen v0.12 king score",
            parts[0]
        );
        let aligned_black = eval::seirawan_terms(&b, Color::Black).values();
        assert_eq!(
            aligned_white,
            aligned_black.map(|v| -v),
            "{}: source-aligned antisymmetry",
            parts[0]
        );
        let expected: Vec<i32> = parts[2].split(',').map(|s| s.parse().unwrap()).collect();
        let actual = [Mode::Material, Mode::Four, Mode::Five]
            .map(|m| eval::evaluate(&b, m))
            .to_vec();
        assert_eq!(actual, expected, "{}: evaluation", parts[0]);
        let mut moves: Vec<_> = legal_moves(&b)
            .into_iter()
            .map(|m| uci_move(&b, m))
            .collect();
        moves.sort();
        assert_eq!(moves.join(" "), parts[3], "{}: legal moves", parts[0]);
        n += 1;
    }
    println!(
        "Verified {} Python-reference positions, per-term scores, and legal moves",
        n
    );
    assert_eq!(n, include_str!("reference.tsv").lines().count());
    assert_eq!(n, include_str!("source-aligned.tsv").lines().count());
    assert_eq!(
        n,
        include_str!("source-aligned-king-v012.tsv").lines().count()
    );
    assert_eq!(
        n,
        include_str!("source-aligned-space-v013.tsv")
            .lines()
            .count()
    );
    assert_eq!(
        n,
        include_str!("source-aligned-time-v014.tsv").lines().count()
    );
    assert!(n >= 1000);
}
