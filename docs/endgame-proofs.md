# v0.20 exact endgame knowledge

This release adds two sufficient geometric draw recognizers. They do not
replace legal terminal detection, alter static material values, assert a draw
claim to a server, or enumerate a runtime tablebase. They allow search to
recognize some draws without calculating many redundant continuations.

## Rook pawn against a lone king

Source: GM Yasser Seirawan, *Winning Chess Endings*, Chapter 2, Example 14
(pp. 42–45 in the linked [publisher book excerpt](https://www.euroschach.de/media/products/yasser-seirawan-winning-chess-endings-pb-hc-teaser.pdf)).
The example discusses the failure to cover the rook-pawn promotion corner.
The engine's sufficient guard: exactly the two kings and one a- or h-file
pawn; defending king at most one king step from its promotion corner;
legal nonadjacent kings. This is not a general KPK solver. A king within
one step can occupy the corner because the three adjacent squares of a
corner all touch each other, so the opposing king cannot occupy them while
the defending king is adjacent. The rook pawn never attacks its own
promotion square. The defender can keep access, capture an unsupported
promoted piece, or be stalemated. The broad direct-front blockade rule
was **rejected**, because even plausible-looking versions had counterexamples.

The independent, offline-only retrograde verifier in
[`scripts/kpk-rule-reference.cpp`](../scripts/kpk-rule-reference.cpp)
enumerates legal canonical KPK positions and checks the corner condition.
Its 331,352 positions include 5,014 rule-matching positions, all drawn;
reflection/color reversal covers both colors. A broad front-blockade
candidate had 66 winning counterexamples among 5,396 claimed draws and
was removed entirely. The C++ verifier is never linked into the engine
and writes no lookup table. Reproduce:

```sh
g++ -O2 -std=c++17 scripts/kpk-rule-reference.cpp -o /tmp/seirawan-kpk-proof
/tmp/seirawan-kpk-proof
```

The Rust unit tests independently check the legal guarded position count
for both colors and turns and excluded positions. On 48 independent cold
1+1 clock tests, all move outcomes were already correct in both builds;
exact zero scores on 24 guarded true draws rose from 17 to 24, and total
wall time on those roots fell from roughly 689 ms to 90 ms on the test
laptop. All four winning near-controls remained winning. This is evidence
of precise recognition and reduced work, not an Elo gain.

## Wrong-colored bishop with rook-file pawn(s)

Source: Seirawan's authored [Seirawan Chess Endings 1](https://www.seirawanchess.com/articles.html)
(also his [PyChess author article](https://www.pychess.org/blogs/@/yasser-seirawan/s-chess-endings-1/L263f047)).
The rule concerns an orthodox bishop and rook-file pawn whose promotion
corner the bishop cannot control. The guard requires exactly one bishop,
one or more pawns on a single a- or h-file, and two kings; the bishop and
pawns belong to the same side; bishop square color is opposite the corner
color; defender within one king step of the corner. The bishop cannot
cover that square. The same king-access and corner-stalemate argument
applies even with extra pawns on the *same* rook file. Different-file
pawns, another piece, the correct-colored bishop, or a more distant
king do not automatically qualify. The proof is a sufficient condition,
not an exhaustive classifier of all bishop-and-pawn endings.

The geometric guard and one-step invariant were checked on independent
legal fixtures including opposing-color/extra-piece/too-far controls.
At fixed depths 4 and 6, 24/24 theorem positions received the exact zero
score rather than 7/24 in baseline. In eight guarded actual cold 1+1
positions, exact zero recognition went from 3/8 to 8/8. Equal theoretical
draws are ordered at recognized roots to retain attacking material or
prefer a known safe defender child when possible. This is practical
move ordering, not a numerical distortion of the draw.

## Combined regression and provenance

The release source is the exact-only engine snapshot from a research
candidate with both theorem features explicitly enabled; the release changes
only their default feature activation, version metadata and documentation.
The separate research branch retains the reproducible standing regression
harness, corpus manifest, raw paired results, and independent proof audits.
Historical game data were obtained from the [PGN Mentor archive](https://www.pgnmentor.com/files.html)
without copying annotations. That research corpus and raw game records are
not redistributed in the crate; the package includes only the existing
lightweight generated Rust reference fixtures, analysis smoke and offline
proof verifier, under this project's GPL-3.0-or-later license. The local
opening lines retain their explicit CC0 upstream attribution in
`src/openings.tsv`.

On the frozen 152-position endgame-weighted development-only standing
regression with true cold nominal 1+1 clock inputs, exact-only compared to
v0.19 selected the same move in 150/152 cases (the two alternatives differed
by +8cp and −31cp under the bounded reference). All 98 meaningful paired
positions were within one win-percentage point; mean accuracy 92.035% to
92.067% and median depth unchanged. All 91 endgame roots retained the same
moves. No direct proof roots occurred in that particular set, so this
is noninterference evidence rather than proof of improved game outcomes.
The separate 41-position ordinary actual-clock regression selected
41/41 identical moves, one shallower completed depth and no mate changes.
These small controlled measurements are not live results, FIDE/Elo ratings,
or proof of general accuracy. The static source tests, theorem tests, and
same-binary UCI analysis smoke are included with the release.

## v0.21 basic mate conversion

Unlike the exact draw recognizers above, these two additions are bounded
positional gradients inside King Position, not outcome proofs. All normal
legal-move, repetition, stalemate, capture, and fifty-move handling still
applies. No raw Force values, opening preferences or other evaluation
terms change.

* **Bishop and knight against a bare king:** exactly four pieces, one
  bishop and one knight belonging to the same side. The defender's
  Chebyshev distance to the nearer corner matching the bishop's square
  color is `d`; add `20 * (7 - d)` centipawns for the attacker.
  The matching-color corner is the standard forced mating geometry, not
  a claim that every legal four-piece position wins. Seirawan's
  *Winning Chess Endings* Chapter 1 covers basic mates (see the publisher
  excerpt linked above); the complete KBNK lesson was not available in
  that excerpt. His own
  [Saint Louis Chess Club curriculum](https://saintlouischessclub.org/wp-content/uploads/2025/02/Yasser-Curriculum-Aug-2019.pdf)
  pp. 82 and 101 explains driving a lone king from the center while
  restricting its escapes in basic mates.
* **Two opposite-colored bishops against a bare king:** exactly four
  pieces, both bishops of one side and on different square colors.
  Add `20 * (7 - d)` with `d` the nearer of all four corners, plus
  `10 * (7 - k)` with `k` the distance between kings. Seirawan's
  curriculum diagrams 77–79 (pp. 81–83) illustrate this coordinated
  confinement and use of the supporting king. Same-colored pairs,
  additional material and all unrelated endings are excluded.

The distances, scales and material guards are implementation choices,
not published Seirawan numerical weights. Independent pilots used
ordinary single-threaded actual 1+1 clocks with full game histories,
against Stockfish at 16,000 nodes per defending move, with Syzygy
disabled. The KBNK pilot converted seven of seven chosen roots compared
with one of seven for v0.20; the KBBK pilot converted six of six where
v0.20 converted three, and reduced attacker moves by six or seven on
the other three. These practical tests are not an exhaustive mate proof
or an Elo estimate. Both gradients are default features
(`kbn-corner-experiment`, `kbb-corner-experiment`); the named feature
switches preserve build-time ablation.
