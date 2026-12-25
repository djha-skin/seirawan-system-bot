# Conservative late move reduction pilot (2026-12-25)

Local only, layered on lazy preferred successor generation (c88986a).
Candidate source a744ad8, opt-in Cargo feature `lmr-experiment`.
No publication or live deployment.

* Depth >= 3: at interior null-window nodes, reduce the fifth and
  later quiet non-preferred, non-killer move by one ply, except while
  in check or near mate bounds. Re-search at full depth on fail-high.
* This is selective rather than exact. Fail-low at reduced depth can
  miss a stronger deeper move. The static evaluator is unchanged.
* All 41 active release tests passed (one ignored test).
* Laptop, single CPU, 11 positions x 3 repeated depth-seven searches:
  11.477 -> 6.504 s median wall time (-43.3%); 11.41 -> 6.45 CPU s;
  10,078,789 -> 5,016,029 nodes (-50.2%). 27/33 scores equal;
  two distinct scores changed by 5 and 6 engine units. 88,586 reduced
  probes and 291 full-depth re-searches per repeat. Versus the previous
  v0.14 control median 12.538 s (prior pilot), combined time reduction
  is approximately 48%; different sessions, therefore approximate.
* Equal 1.5-second limit, three threads: 16/33 searches gained one ply,
  17 unchanged, none lost; same-depth scores all equal.
* 41 historical positions, equal 0.5 s, one thread, common Stockfish 18
  root-move oracle: 37 equal, LMR better 1, worse 3. Two deteriorations
  >=150 cp (0->214 and 0->161), one significant improvement (342->61).
  Non-mate subset (39 positions) mean losses 133.4 vs 135.8 cp.
* 12 finished color-swapped games, equal 0.18 s per move, one core,
  six opening pairs: LMR 3 wins, 6 draws, 3 losses (6/12); mean
  completed depth 6.92 vs control 6.46. Not evidence of Elo gain.
* Raw artifacts in results/lmr-pilot-20261225, including provenance
  hashes, fixed/timed/tactical JSON, and match PGNs. Both binaries
  retained locally. Run.sh documents exact commands.

Recommendation: preserve opt-in pilot; validate on Raspberry Pi and
test conservative reduction thresholds on independent positions/games
before enabling by default. No claim of strength improvement yet.
