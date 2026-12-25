# Lazy preferred-move experiment

Classical search optimization only: at an interior null-window node, test the
legal move already selected by the transposition table or previous search.
This was the first move in the eager sort. If it proves a beta cutoff, there
is no need to construct any siblings. If it fails low, construct all remaining
legal moves and apply the ordinary check/capture/killer/history ordering.
No selective pruning, different evaluation, changed root proof, or neural
networks. History scores can update during the first search, so the secondary
quiet ordering and tied choices may differ, but the search window, legal
alternatives, and completed exact minimax scores should be preserved.

Draw and terminal rules are checked before the early move. An illegal or
missing preferred move uses the ordinary generation path; a tried preferred
move cannot be searched twice. Counters record how often this shortcut causes
a cutoff. Regression tests compare eager and lazy bounded/full-window cases.

Historical precedent: staged move picking in Stockfish
(https://github.com/official-stockfish/Stockfish/blob/master/src/movepick.cpp).
The implementation here is independent and deliberately leaves the existing
Seirawan priority categories intact.

Benchmark archived v0.14.0 baseline vs this build (depth 7, 3 repeats serial;
1.5 s, 3 workers, 3 repeats; tactical positions included). Require equivalent
completed fixed-depth scores and a real elapsed-time or depth improvement.
