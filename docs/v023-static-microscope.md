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
