# Deferred child-board materialization pilot

2026-12-25, steel-horse, experimental commit `f48f87f`.
Feature `staged-children-experiment` is opt-in; v0.16.0 live engine
is unchanged (null move enabled, futility disabled).

Instead of materializing every legal child before sorting, classify checks
from occupancy deltas and slider rays, with actual child construction for
castling/en passant fallback. Preserve the existing candidate order exactly;
materialize only visited candidates. This is not forward pruning.
The new test compares classification to actual legal child checks on over
10,000 moves, including special moves. 45 active tests passed (one ignored).

## Fixed-depth results

11 positions, depth 7 (forced mates can finish at depth 1).
Serial repeats are alternated. The parallel result is only one repeat and
thread scheduling makes node counts nondeterministic.

| Comparison | CPU seconds before → after | Score parity | Move parity | Node parity |
|---|---:|---:|---:|---:|
| Exact (no LMR/null), 1 thread, 3 repeats | 11.72 → 11.01 | 33/33 | 33/33 | 33/33 |
| Exact, 3 threads, 1 repeat | 16.78 → 14.62 | 11/11 | 11/11 | 2/11 |
| v0.16 vs instrumented control, 1 thread | 5.68 → 5.51 | 11/11 | 11/11 | 11/11 |
| Instrumented control vs staged, 1 thread, 3 repeats | 5.46 → 5.02 | 33/33 | 33/33 | 33/33 |

Staged fixed-depth CPU saving 8.1%; same 3,959,376 median nodes.
40,168,098 candidates across repeats; 11,857,101 materialized for search,
233,547 additional check fallbacks (0.58% of candidates). Counting both
kinds gives 12,090,648 materializations (~69.9% fewer than eager).

## Equal-clock and bullet audit

- 1.5 seconds, three workers, three repeats: 1 gained ply, 32 tied,
  zero lost (33 paired positions); median nodes 13,066,414 → 14,496,305.
- 3 seconds, three workers, two repeats: 22 tied, zero gained/lost;
  median nodes 23,734,040 → 23,822,735.
- Real 1+1 UCI clock, one worker, cold adaptive bank, 41 historical
  positions: all soft budgets matched (1051–2546 ms, mean 1744.5 ms).
  Two gained one ply, 39 same, zero lost. 40 matching moves and 40
  identical oracle losses. One changed move (rLGoPNDj ply85, Bc4 → Ba2)
  was six centipawns worse per the oracle while reaching depth 11 vs 10.
  Second depth gain (4dv0KLAL ply55, Bd5 at both depths) unchanged
  oracle loss. Two forced-mate losses in both builds, no new mate loss.
  Mean oracle loss over 38 non-mate cases 152.45 → 152.61 cp.
  Mean search time 1397 → 1387 ms.

## Decision

A modest exact performance improvement; promising for a future release,
but does not establish a full additional ply or Elo gain. Keep local
and opt-in until approval for target-hardware validation and release.
Consider profiling the evaluator and group-wise ordering next.

Raw results, runner, executable checksums and source commit:
`results/staged-children-pilot-20261225/` (ignored local directory).
