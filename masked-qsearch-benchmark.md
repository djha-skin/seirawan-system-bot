# Bitboard-masked quiescence move expansion

2026-12-25 on steel-horse; opt-in source d4f60af. Baseline published
v0.17 and staged-picker+dense-history, both null on/futility off.
No evaluation, terminal, move order, or pruning change.

Intersect grouped legal destination bitboards before expanding tactical
moves into individual Move values. Keep enemy occupied squares and pawn
promotion/en-passant squares; do not mask check evasions. Test compares
5,000 deterministic legal positions and explicit white/black EP,
promotions, check evasion, castling. 51 active tests passed, one ignored.

| A/B | Depth-7 median CPU | Exact fixed move/score/node | 1.5s 3 threads deeper/shallower |
|---|---|---|---|
| staged+dense vs +mask | 3.73 -> 3.40 s (-8.8%) | 55/55 | 5/0 of 33 |
| v0.17 vs full stack | 4.37 -> 3.44 s (-21.3%) | 55/55 | 8/0 of 33 |

Full stack at 3s/three threads: 7/33 deeper, none shallower.
Nominal 1+1, one thread: mask alone 2/41 deeper, zero shallower,
all moves unchanged. Full stack 6/41 deeper, zero shallower, three
changed moves improve oracle loss by 43/100/115cp, zero worse. Same two
forced-mate misses. At 350/700 ms remaining, full stack 6/16 deeper,
none shallower; one move improves 7cp, one degrades 198cp; same existing
mate miss. This latter case a4nUFMNT ply 48 is a horizon/evaluation
issue rather than a changed search result: all three binaries give an
identical fixed-depth trace (depth 8 Nxg7+ +5cp 253211 nodes; depth 9
g5 +20cp 854589; depth 10 g5 +20cp 2752534). Five repeat trials at
700ms remaining, 580ms soft budget: v0.17 chooses depth8 Nxg7+ 5/5;
staged+dense and full stack choose depth9 g5 5/5.
Flag for future evaluation audit. No new failure at identical depth.

Conclusion: retain full stack; exact speedup accelerates both good and
bad depth-iteration decisions. Recommend hardware validation before
release. Raw logs and provenance in results/masked-qsearch-20261225.
