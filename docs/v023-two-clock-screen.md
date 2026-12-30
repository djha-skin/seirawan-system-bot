# Two-current-clock geometric controller

Exact same v0.23 reserve-Force search and evaluator; only the ordinary UCI clock budget changes. 71 tests passed, one ignored; UCI smoke covers both colors, low clock, explicit limits, missing clocks; 24/24 fixed-depth move/score/PV/nodes exact versus the original profiled candidate. Frozen new engine SHA 5ca0328504e49ed257773b73abf93f638854b3466c471282cb260a75e70fb2ab.

72 distinct fixture games, 36 each actual 1+1 and 5+3, 12 each per TC with equal/4:1 ahead/1:4 behind clocks. Randomized within-root order. No clock overruns in any of 216 searches. Standing fixture accuracy is an offline Stockfish18 reference proxy. Not strength proof.

| TC | Policy | Mean depth | Accuracy | Mean seconds |
|--|--|--:|--:|--:|
|1+1|Legacy|8.917|87.08%|1.289|
|1+1|Current only|9.000|86.64%|1.236|
|1+1|Surplus15|8.972|86.64%|1.283|
|5+3|Legacy|10.278|96.49%|3.730|
|5+3|Current only|10.250|96.49%|3.542|
|5+3|Surplus15|10.250|96.49%|3.677|

In 5+3 ahead, mean seconds 3.392→4.082; behind 3.407→2.248, same accuracy within each stratum. At 1+1 ahead 1.250→1.565 and median 8.5→9; behind 1.367→0.980 with modest accuracy reduction on just seven meaningful roots. No clear accuracy gain from surplus over current-only at these snapshots. Full-game test needed to measure cumulative budgeting. Frozen 6 pairs, identical source binary, legacy vs surplus15; one third equal, other two thirds asymmetric 4:1 with color swap. No deploy.

First 12 clock-only games: 3 wins, 4 draws, 4 losses, one 200-ply cap (5/11=45.45% normally finished), no flags/errors; median depth 9 both. Mean seconds 1.22 legacy vs 1.41 surplus15; median remaining-time observation 34.72 vs 21.16 seconds (all moves, mixed clocks). The modest one-game deficit does not establish a strength loss or gain. Freeze a disjoint second 6 pairs before play and use the same binary/options exactly; no default selection yet.


Disjoint 12-game replication: 6 wins, 2 draws, 4 losses. Combined
two-clock vs legacy: 9 wins, 6 draws, 8 losses, one cap; 12/23=52.17%
on normally finished games; no flags or engine errors. Median depth 9
for both; mean per-move seconds 1.468 vs legacy 1.278. The equal-clock
stratum was 2W/3D/2L+1cap and the initial clock-ahead stratum 3W/1D/4L;
the initially behind stratum 4W/2D/2L. The result is compatible with
no strength difference, not proof of an Elo gain. Select the conservative
surplus15 policy as default because it gives the requested real-clock
feedback, has passed both safety screens, and showed no material
aggregate regression in this bounded sample. Keep legacy selectable.
