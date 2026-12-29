# Historical game-derived opening repertoire pilot

This pilot expands only the optional local opening book from published
v0.21.0. The original 172 keyed positions and their choices are unchanged;
legacy entries always take precedence. New rows are explicit final-position
choices: a legal replay prefix locates the exact board and fullmove number,
but only its final move is inserted. Existing transposition-safe board/hash
checks remain unchanged. The additional path cap is 16 half-moves, with the
old 12-ply cap retained for the original repertoire. The engine does not
change its search/evaluation or resume book after the first actual search.

## Source and frozen selection

Data source: publicly available [PGN Mentor Seirawan game archive](https://www.pgnmentor.com/files.html), original corpus SHA256
`9851750243630b141c11bb3f5c3bd17b840fa1c735ee0ca59e9393f7b30712eb`.
Only the existing 1,166-game **development** split was used, source fixture
SHA256 `771ea6e5d421da5d9eee045d523e1dcd6e030031d657cf34e14ea2b7d17d650a`.
Original and expanded reserved validation splits were not opened. Deduplicate
by game ID and use the longest recorded move prefix. Hash game IDs with the
fixed string `opening-book-v1:` and reserve 1/5 for internal game-disjoint
coverage measurement (actual split 940 train, 226 held-out). Both played
colors count separately as prospective book paths, but each candidate's
frequency is in distinct games and records **Yasser's own moves separately
from opponents' moves**. No annotations, full game corpus, or held-out
fixtures are distributed in the opening book.

Only consider positions in training game paths whose previous own-color
moves match the existing or already accepted repertoire; the opponent is
allowed any historical reply. Group by board position and fullmove (the
runtime key concept). Choose the most frequent move if at least 3 distinct
training games and at least 50% support it. Freeze these rules, screen at
most 80 candidates with local Stockfish 25,000 nodes for its preferred move
and 25,000 conditional nodes if the candidate differs, one worker, Syzygy
disabled. Reject candidate if conditional score below −80cp or more than
40cp worse than the reference best. This is a modest quality check, not
opening-theory proof. A first Seirawan-actor-only replay yielded just four
Black Réti responses because the existing book frequently diverges from
his historical choices; both sides broadened the **training** reachability
without replacing the old book. The internal held-out coverage is thus
exploratory rather than a final blinded strength test.

## Results

18 added positions, 14 White and 4 Black; 7 have at least one recorded
Seirawan play (19 total Seirawan instances and 72 opponent instances among
accepted move occurrences). All 18 screened passed, worst observed loss
12cp, mean 1.17cp under bounded oracle. The labels in
`src/openings-expanded.tsv` distinguish counts. The output
`opening-book-study.json` contains the small derived summary/choices, not the
large source corpus. Static opening coverage on the held-out sample:

| Metric | Original | Expanded |
|---|---:|---:|
| Keyed position replies in historical paths | 1,150/3,612 | 1,177/3,612 |
| Reachable replies before first missing/divergent own move | 612 | 632 |
| Color trajectories with ≥4 replies | 16 | 19 |
| Color trajectories with ≥6 replies | 9 | 10 |

There are 452 color trajectories from the 226 held-out games, not 452
independent games. A final differing recommended move counts as one reachable
reply, not continuation of the historical path. The measured improvement is
small and does not establish stronger play or Elo. It potentially saves
clock time in a few more branches while retaining prior preferences.

Regenerate locally with python-chess and the exact development fixture:

```
python scripts/expand-opening-book.py /path/to/historical-corpus-development.json
```

Book-off remains default. No live deployment, release, or network runtime
lookup. Rust tests verify every old choice and every added final path,
including actual legal replay and full key lookup; `scripts/opening-book-smoke.py`
checks actual UCI 1+1 book replies and ordinary book-off fixed-depth parity
against v0.21.

Verification: all three book unit tests and actual UCI 18/18 added replies
passed. Book-off fixed-depth score, PV, nodes and bestmove exactly matched
published v0.21 on three ordinary roots, including two new book positions.
`opening_clock.started()` gates lookup after first search, so adding
unreachable historical positions would generally not help and is excluded.
No separate curated general opening corpus was found locally beyond the
existing CC0 standard repertoire, which is retained unchanged.
