# Aspiration window pilot (2026-12-25)

Local experimental source b677cbb, layered on lazy preferred move
generation and optional LMR. Cargo features aspiration-experiment and
lmr-experiment independently select the search changes; evaluation unchanged.

Starting on depth four, attempt a root window of previous exact completed
iteration score ±24 engine units. Outside the window, retry at full depth
and full width. Skip aspiration for mate scores and proven upper bounds.
When an attempt or retry is stopped, retain the previous completed iteration.
Implemented for both single and parallel root workers.

## Results (steel-horse, same controls)
* Each aspiration-only and combined build passed all 42 active release
  tests (one ignored), including fail-low/high fallback, node interruption,
  parallel behavior, and reference fixtures.
* Exact aspiration-only vs lazy generation: depth-seven serial median
  11.546 -> 11.473 s wall (-0.6%), 10,078,789 -> 10,013,123 nodes.
  33/33 exact scores and moves match; parallel 11/11 match with wall
  7.007 -> 7.162 s (single repeat, +2.2%).
* Combined vs LMR alone: depth-seven median serial 6.722 -> 6.233 s
  (-7.3%), CPU 6.67 -> 6.19 s, nodes 5,016,029 -> 4,716,922 (-6.0%);
  33/33 score and move agreement. No aspiration failures in this fixed
  suite, so unit tests deliberately force both types of retry.
* Equal 1.5-second limit, three threads: 1/33 gained a ply, 32 equal,
  none lost; all same-depth scores match. 167 aspiration attempts,
  no retries over these time-limited searches.
* 41 historical positions at equal 0.5 s/one thread; same Stockfish
  root-move oracle: 40 equal, one improvement 341 -> 0 cp, no regressions.
  Non-mate subset mean losses 136.2 -> 127.4 cp (39 cases). Not a proof
  that these improvements generalize.
* 12 color-swapped games at equal 0.18 s per move, one core: combined
  5 wins, 4 draws, 3 losses (7/12). All games finished by checkmate
  or threefold repetition. Mean depth 6.73 vs LMR 6.75; not an Elo claim.
* Approximately 2x as fast as original v0.14 on laptop (prior control
  12.538 s / combined 6.233 s, different sessions, same position suite).

Recommend Pi validation of all three together before release. Aspiration
windows alone yielded little improvement without LMR, but the combination
is promising. LMR remains selective; its prior audit had two additional
large tactical errors and one improvement, so retain a way to disable it.
All raw results, binaries, hashes, and PGNs are kept under
results/aspiration-pilot-20261225. No release or live deployment yet.
