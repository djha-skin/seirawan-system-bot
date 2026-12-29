# Available Force and checking-piece exposure (v0.22)

Seirawan's Force distinguishes the nominal worth of pieces from usable
force in a local contest (see [Winning Chess curriculum](https://saintlouischessclub.org/wp-content/uploads/2025/02/Yasser-Curriculum-Aug-2019.pdf), especially the examples on concentrating force and defensive obligations). The exact numerical formula below is an independently tested engineering interpretation, not a formula attributed to Seirawan.

Only the Force term changes: the side with the move is credited half of the
single most valuable immediately vulnerable *approximate* exchange. If a
nonking opposing target is under pin-compatible attack and has no
pin-compatible defender, the available opportunity equals its nominal value.
If defended, credit at most the target's value less the cheapest nonking
attacker (never negative); king captures are not counted into defended squares.
Use the existing 1/3/3/5/9 values. Only one opportunity counts, because one move
can be made now. No actual capture is played, no recursive static exchange
calculation or local concentration extension is included. It is not a proof of
legal capture or forced material gain; x-rays, recaptures and tactical obligations
belong to search.

While checked, credit only a capturable *checking* piece, not unrelated targets.
On double check only a king capture may qualify. For a king capturing the checker,
verify raw enemy attack geometry after vacating the king and checker squares,
including pinned attackers for king-move legality. A check does not automatically
shield its giver. Ordinary nonking captures of the single checker use the same
pin-compatible attack/defense estimate.

The scorer reuses pin-compatible attack masks from existing position
preprocessing. The other four principles, raw material scale, mate/draw rules,
search policies and book eligibility are unchanged. The two corrections were
selected on exposed static-only development roots and separately validated on
distinct games with the same Stockfish 18 100k-node reference. No reply search or
quiescence in the candidate static ranking. First correction improved 56.34 to
70.60% on 98 meaningful of 120 fresh Seirawan historical game roots. Second
improved 70.02 to 75.80% on 64 meaningful of 96 different external blitz roots;
original evaluator on the same roots 51.63%. These are move-accuracy diagnostics,
not game accuracy or a playing-strength claim. The third local concentration
experiment remains excluded.

Rust parity: all 1,164 historical reference positions use independent, frozen
Python-derived Force deltas while original four other terms remain fixed; 8,460
nonterminal static child boards including 236 checked positions verify the exact
new formula. Feature-off tests preserve v0.21 terms. The release build includes
all tests and the expanded opening book's 18 screened choices, unchanged legacy
entries, and default OwnBook=false. See the separate clocked gate for measured
search performance; no accuracy claim from static tests alone.
