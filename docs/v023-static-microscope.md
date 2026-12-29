# v0.23 research: static evaluator microscope (unreleased)

Baseline: exact published v0.22, b5dc1a4793e48294ca8df04467ac8bed59b827a3.
The live bot and default evaluation are unchanged; the prototype is opt-in
with `--features local-force-reserves`, not a new release.

## Reserve Force

A defender may be too expensive to recapture; a participant can uncover
a supporting reserve (two rooks on a file, or bishop backed by queen on a
diagonal). The original fixed-board local ledger used sorted participating
pieces, each side allowed to decline its next exchange. Refine that ledger
by computing raw attack geometry and absolute pins on an occupancy mask
after vacating each cheapest participant's origin. No Board move, alternate
reply tree, positional evaluation or search is performed. A king cannot
capture onto any geometrically attacked square. Promotion captures count
the value increase; ordinary checking restrictions remain identical.
Only the largest opportunity in the current turn counts, discounted 3/4
rather than 1/2. The numerical coefficient is a transparent development
screen, not attributed to Seirawan.

Development (265 comparable across exposed cohorts): v0.22 78.33%,
fixed list half 80.87%, fixed list 3/4 83.08%, dynamic reserves half 81.48%,
dynamic reserves 3/4 84.20% (large errors 72→44).

Two separately frozen, phase/color-balanced, game/FEN-disjoint cohorts
from TWIC World Blitz 2026 open and women's games, 144 roots each:
- First 107 common meaningful: v0.22 74.45%; fixed half 79.26%, fixed
  3/4 81.89%, reserves 3/4 82.62%. Large errors 31→18, 21 better/4 worse,
  82 unchanged; paired bootstrap +4.81..+11.90 accuracy points.
- Second 117 common meaningful: v0.22 71.76%, reserves 3/4 79.02%,
  large errors 40→28. No candidate reply search. SF18 uses a conditioned
  100k-node score per selected move; finite comparable roots within 250cp,
  separate mate transition counts. No Elo or full-game accuracy claim.

Fixtures include source hashes, full legal histories and identifiers;
source: https://theweekinchess.com/chessnews/events/fide-world-rapid-and-blitz-championships-2026.
English Blitz additional balanced cohort was not used: too few unexposed
recorded endgame roots. The third distinct Rapid sample is frozen separately.

The initial opt-in Rust prototype passed all 64 tests (one explicit microbenchmark
ignored), including 13,021 independent child deltas and 1,164 independent
historical reference deltas. Only Force changes. Full static evaluator on
the same 1,164 positions and single core: 1,452.9→1,885.5 ns per position;
the exact 72 paired real-clock diagnostic is underway. No deployment.

## Other observed mistakes

- A knight can safely fork king and rook: one example Ne5 allows ...Nc2+,
  gaining a1 rook. Static projected fork masks correct Ne5→Rb1, raising
  conditioned accuracy from 36.21% to 80.18% in that particular case.
  A trapped rook on d4 can be attacked by ...e5 with no safe retreat;
  a restricted-escape-space term shifts Rd4→Ke3, 22.31%→100%. Both are
  intuitive Time/Space defects, but combined dev 83.96→84.46% and sealed
  cohort 79.02→79.31%, bootstrap [-0.96,+1.80]; not keepers.
- A checked king can capture a nonchecking piece while escaping: Nb7+
  Kxc6, not a capture of the checker. A geometrically legal correction
  fixed a large mistake but worsened one equally consequential checking
  promotion tactic; unchanged second cohort. Not retained.
- A supported checking piece adjacent to a king is not automatically
  capturable. Safe-check opportunity and constrained-king escape-square
  geometry: dev 83.96→84.77% for combined protected fork/trap/cage; fresh
  Rapid validation pending. Safe capture-with-check bonus in isolation did
  not change choices on exposed development roots, so not included.
- Safe-promotion and general pawn harassment screens did not convincingly
  improve the exposed aggregate. Do not stack unverified adjustments.

## Follow-up validation and performance

The independent World Rapid cohort has 108 common meaningful roots.
v0.22 73.78%; reserves 81.06%; protected fork/trap 82.51%; restricted
king-escape geometry 82.33%; combined 82.76%. Combined large errors
25→22 relative to reserves, paired bootstrap interval +0.32..+3.44
accuracy points; mate-transition counts unchanged. Still research only:
a second independent replication and a speed-conscious Rust design are
needed before considering inclusion, especially since the earlier
unprotected fork/trap rule did not independently transfer.

Initial Rust candidate: 72 paired real-clock roots, median 8→8,
mean depth 8.96→8.89, gained 6/lost 11; searched accuracy 91.94→92.49%
on 48 comparable roots, mean CPL 25.13→23.65, no mate-transition difference.
Lossless optimization (pin-aware initial reach, reuse initial exact pins,
skip pin work off king rays, descending target values with a sound
promotion-aware upper bound) passes all 64 tests, including all 13,021
child deltas. Full static evaluator 1452.9→1570.6 ns/position in separate
same-core runs, approximately 8% versus v0.22 (initial candidate 1885.5 ns).
Optimized matched-clock gate is pending; no live changes.

## Polgar-inspired motif audit and final independent replication

The taxonomy of Susan Polgar and Paul Truong's *Chess Tactics for Champions*
motivates distinct dependency checks: one guard obligated to two contested
targets, a defender removable by capture, a guard also shielding a more
valuable piece on a slider ray, and cross-square discovered double attack.
These are approximate Force/Time projections, not proofs of combinations.
Development screen across 598 already-examined positions: guard dependency
rule 82.23→82.46%, four better and zero worse; general discovery
82.23→82.30%, one better and zero worse. In one concrete position,
Qe2 allows ...Ba2, uncovering a rook attack on e2 while attacking the rook
on b1; Re1 yields 84.39% rather than 40.48% conditioned accuracy. The
conservative skewer rule changed no choices and is not retained.

A predeclared fourth cohort has 192 separate completed World Blitz/Rapid
open/women games and 154 common meaningful roots. Results:
v0.22 73.66%; reserves 84.74% (large errors 50→25);
protected forks/traps 85.39%; protected king cage 84.74%;
protected combined 85.00%; defender dependency 85.13%; cross-square
discovery 84.94%; all motifs 85.39%. The tiny additional effects
have wide intervals, so do not automatically stack all of them.

Across the four game/FEN-disjoint independent cohorts, 486 comparable
roots: v0.22 **73.41%→82.08%** with reserves, 95 better/17 worse/374
unchanged, 158→96 large errors, paired bootstrap +6.73..+10.57 points.
Across the two separate cohorts frozen for protected forks/traps,
262 comparable roots: reserves **83.22%→84.20%**, gain +0.98 points,
7 better/1 worse/254 unchanged, paired bootstrap +0.23..+1.93 points.
This motif is worth an efficient follow-up; protected combined gains
+0.85, cage alone +0.52. Guard/discovery remain promising rare examples
but insufficient transfer evidence for automatic inclusion. See
microscope/pooled-holdout-summary.json and frozen fixtures for exact results.

Optimized reserve candidate: verified exact tests; 72 paired actual-clock
roots: median completed depth 9→8, but mean depth 9.07→9.04, 6 gained/8 lost,
58 unchanged; searched accuracy 92.12→92.49% over 48 comparable positions,
CPL24.67→23.65; no mate transitions. Aggregate node rate 614,223→565,964.
The initial slower binary held median 8→8 in a separate run, so clock
thresholds vary. Do not describe the optimized rerun as passing the median
depth gate. The prototype is ready for further speed work before a new
release; neither it nor the additional motifs is deployed, and the live
v0.22 rating trial is unaffected.
