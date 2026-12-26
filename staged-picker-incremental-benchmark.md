# Staged move picker and incremental geometry experiment

2026-12-25, steel-horse. Commit `e5d72e9`, v0.17.0 default baseline.
Two independent opt-in features; 49 active tests passed on every build,
one ignored. Live bot unchanged.

- `staged-picker-experiment`: retain exact ordering key, snapshot all
  keys before recursive search; sort preferred+tactical prefix and
  ordinary quiet suffix only if reached at interior negamax nodes.
  Tested exact ordering over 2000 deterministic positions with
  exclusions/preferences and cutoff avoidance.
- `incremental-eval-experiment`: a per-worker prior evaluated position
  (often siblings), exact piece/color identity, same kings and pin
  membership, no changed occupancy on relevant slider rays. Reuse
  geometric attacks and piece space/local king force contributions,
  recompute other positional terms. Verified full attack maps, scores,
  space and force across thousands of parent/child/sibling positions
  and special move fixtures.

## Fixed-depth results, single thread

All runs retain identical score, move and individual search node count
(3,959,376 median nodes). 11 positions at depth 7 except early mate.

| Comparison | Median CPU s before → after | Saving | Pairs |
|---|---:|---:|---:|
| v0.17 vs instrumented | 4.57 → 4.55 | 0.4% | 11 |
| Instrumented vs staged picker | 4.54 → 4.28 | 5.7% | 33 |
| Instrumented vs incremental | 4.96 → 4.93 | 0.6% | 33 |
| Instrumented vs combined | 4.47 → 4.55 | -1.8% | 33 |
| v0.17 vs picker, five repeats | 4.53 → 4.30 | 5.1% | 55 |

Picker skipped sorting 29,781,080 of 42,181,020 staged quiet candidates
(70.6%). Incremental reused 130,783,545 of 216,689,169 piece
contributions (60.4%), but maintenance cost erased its savings.

## Picker equal-clock and tactical results

Three threads: at 1.5 seconds, +1 ply on 2/33, 31 tied; at 3 seconds,
+1 ply on 2/22, 20 tied; none lost depth in either.
Median nodes 16,096,551 → 17,029,133 and 25,009,318 → 28,036,606.

Single-thread actual 1+1: 41 positions, budgets matched 1051–2546 ms.
40 chose the same move, one (7pOC9A4p ply32) a4 → Nd5 gained a ply
and improved reference loss by 100 cp. All other oracle losses equal,
no new forced mate misses (two each); 38 non-mate cases mean loss
144.92 → 142.29 cp. Mean search time 1390 → 1384 ms.
Low clock 16 additional cases (580 and 230 ms): all moves, depths
and oracle losses identical, one forced loss each.

Retain the staged picker for potential next release; initial incremental
prototype stays opt-in, not a release candidate without net gain.
Raw results and provenance: `results/staged-picker-incremental-20261225/`.
