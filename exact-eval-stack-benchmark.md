# Exact evaluation optimization stack

2026-12-25, steel-horse. Experimental code commit `bc60a97`.
Retain staged child materialization, with two new independent optional
features: `bitboard-eval-experiment` (pawn wing/file masks, forward shifts,
Chebyshev king distance masks) and `fast-eval-cache-experiment` (32,768 slots
per worker; Zobrist index with complete nine-word key validation, updated
on collision). All changes preserve the evaluation model and score.
The combined build passed 47 active tests, one ignored, including thousands
of legal geometry checks, all singleton square pairs, randomized bitboards,
and a deliberately poisoned memo slot.

## Fixed-depth results, single thread

11 tactical/opening/endgame positions, depth 7 unless proven mate, three
alternated repeats except instrumentation parity (one). All pairs match
move, score, and node count exactly. Rounded median CPU seconds:

| Comparison | Before | After | CPU savings |
|---|---:|---:|---:|
| Prior staged binary vs instrumented staged | 4.84 | 4.81 | 0.6% |
| Staged vs geometry only | 4.94 | 4.92 | 0.4% |
| Staged vs memo only | 4.97 | 4.72 | 5.0% |
| Staged vs both | 5.07 | 4.66 | 8.1% |
| Published v0.16 vs full stack | 5.43 | 4.52 | 16.8% |

Median identical nodes 3,959,376. Direct-map memo increases evaluation
hit proportion from 6.63% to 18.13% on fixed-depth corpus. Geometry alone
was nearly flat. In a separate five-repeat direct test, memo-only versus
memo plus geometry yielded 4.35 → 4.21 CPU seconds (3.2% less):
all five paired repeats faster, all 55 moves/scores/nodes equal. Retain all
three exact optimizations as a local candidate; target-hardware validation
and release require separate direction.

## Equal-clock cumulative comparison, 3 threads

- At 1.5 s (33 pairs): 4 gained a ply, 29 tied, zero lost.
  Median nodes 14,186,701 → 15,759,687.
- At 3 s (22 pairs): 1 gained a ply, 21 tied, zero lost.
  Median nodes 24,357,295 → 25,057,912.

## 1+1 cold-clock tactical regression, one worker

41 historical positions, matched engine-reported budgets 1051–2546 ms
(mean 1745 ms). 7 gained one ply, 1 gained two, 33 tied, zero lost.
38 oracle losses tied, 2 improved (40 and 221 cp), 1 was 6 cp worse.
Both builds chose moves allowing forced mate in two positions; none added
or removed. Mean oracle loss over 38 ordinary cases 149.74 → 143.03 cp.
Mean search time 1397 → 1390 ms.

Added a fixed eight-position low-clock subset, with explicit 1+1 initial
clock and 700/350 ms remaining each. Actual soft budgets 580/230 ms.
All 16 paired decisions, depths, and oracle losses match. One forced-mate
loss in both builds at 580 ms; zero at 230 ms (the sampled move differs
with clock, not between builds). No new misses. Baseline 41 unaffected.
Run with `bullet_regression.py --low-clock` and the historical refined corpus.

## Provenance

`results/exact-eval-stack-20261225/` contains raw results, runner,
executable checksums, and commit. No public release or live Pi change.
