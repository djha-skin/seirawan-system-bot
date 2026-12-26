# Dense history and clustered transposition table experiments

2026-12-25, steel-horse; candidate source e9ec773, published v0.17
baseline 32a103e. Defaults and live bot unchanged.

Dense quiet history uses an exact 2 x 64 x 64 i32 array (32 KiB).
All 8192 indexes are distinct and saturated updates equal the map.
Four-way TT clusters keep the same total allocated entry count:
depth-biased aging/protected admission or stronger age bias/always admit.
Exact key/depth and mate normalization are unchanged.

## Isolated A/B against staged picker

| Variant | Median depth-7 CPU s | Fixed-depth parity | 1+1 bullet |
|---|---|---|---|
| Dense history | 4.29 -> 3.96 (-7.7%) | 55/55 score, move, nodes | 2 deeper, 2 better moves, 0 worse |
| Protected TT | 4.42 -> 4.53 (+2.5%) | 33/33 score/move | 2 shallower, 1 better and 1 worse |
| Recent TT | 4.40 -> 4.53 (+3.0%) | 33/33 score/move | 2 shallower, 1 better and 1 worse |

With nonselective search, each TT variant preserves 22/22 scores/moves,
but fixed-depth CPU saves under 1%; selective cutoff count increases
~14.5% without net CPU improvement. Both TT variants lose 260 cp in
4dv0KLAL ply 61 at bullet time. Retain dense history, shelve both TT
variants. All 50/51 active tests pass respectively, one ignored.

## Combined staged picker + dense history vs published v0.17

No clustered TT or incremental geometry. Five paired depth-7 repeats:
4.19 -> 3.59 CPU seconds (-14.3%), 55/55 scores, moves, node counts exact.
Same-time three-thread 1.5s: 4/33 gained one ply, none lost.
3s: 7/33 gained one ply, one lost one ply. Parallel scheduling is not
deterministic. Single-thread actual 1+1: 3/41 gained a ply; all three
changed moves improved oracle loss by 43, 100, and 115 cp; none worse.
Same two existing forced-mate misses. Ordinary mean loss 144.89 -> 138.11.
At 350/700 ms remaining (16 low-clock fixtures), one gained a ply,
all moves and quality identical, same existing mate miss.

Recommend stacked exact optimizations as base for next experiment.
Raw local evidence: results/tt-cluster-dense-20261225 and
results/staged-dense-v017-20261225 (runner, hashes, JSON, logs).
