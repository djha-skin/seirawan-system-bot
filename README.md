# Seirawan System Bot

An unofficial hobby project inspired by GM Yasser Seirawan's *Play Winning Chess* (1990), with IM Jeremy Silman's contributions to the book. [Book preview and historical credit](https://www.newinchess.com/media/wysiwyg/product_pdf/82148.pdf). Not endorsed by either author or publisher. [Lichess BOT account](https://lichess.org/@/Seirawan-System-Bot).

## Philosophy

The aim is to embody Seirawan's teachable positional system inside a reasonable
classical search engine, rather than maximize Elo at the expense of transparency.
The evaluation is expressed in five human-understandable terms: force, time,
space, pawn structure, and king position. Every substantive evaluation addition
should have an explanation tied to one of these categories and a positional
regression test. Seirawan did not publish a complete numerical engine formula;
the exact contextual weights in this implementation are engineering hypotheses,
not an endorsed or proprietary algorithm attributed to him.

Search machinery (iterative-deepening minimax/negamax, alpha-beta pruning,
move ordering, bounded quiescence, transposition caching and parallel root
search) is independent of evaluation. We use it to calculate the consequences
of positions judged according to the system. No learned evaluation/NNUE or
external endgame tablebases. Beginning with v0.7.0 there is an optional short
local opening repertoire, disabled by default, which saves early clock time
before handing play back to the positional search.

The Python reference uses python-chess for legal move generation; the Rust
production engine uses the pinned MIT-licensed cozy-chess 0.3.4 crate.
The Rust engine plays exclusively with the source-aligned Seirawan evaluation.
Historical evaluation code is retained only for diagnostic comparisons and
regression fixtures, not as a selectable UCI play mode.

The historical Python **material** mode counts pieces. Its **four-elements** mode adds phase-scaled development and castling as time proxies, influence in the opponent's half as space, and simple pawn islands, doubled and isolated pawns, connected pawns and passed pawn bonuses. These numerical weights are our own initial implementation, not values asserted by the book. Inspect `terms(board,color)` to understand any score. All weights are in centipawns.

## Run and test (current Rust engine)
```sh
cargo test --locked
cargo build --release --locked
./target/release/seirawan-system  # UCI protocol, Seirawan evaluation
```

The only UCI evaluation choice is `seirawan` (the default). The following
Python experiments and the versioned sections below document historical
development; use the corresponding release binary for their comparisons.

### Historical Python reference
```sh
python3 -m venv .venv
.venv/bin/pip install -r requirements.txt
.venv/bin/python -m unittest -v
.venv/bin/python engine.py   # UCI protocol
.venv/bin/python benchmark.py --out results/pilot --pairs 6 --nodes 1800
```

UCI options: EvalMode (material or four-elements), MaxDepth, MaxTimeMs. The benchmark uses paired openings and swaps colors with identical node limits, reports differing computation time, and records real PGNs. Games unfinished at the ply cap are explicitly unscored, not silently counted as draws. A relative Elo estimate from a small head-to-head sample is exploratory, not a FIDE or Lichess rating.

For online play, use the upstream [lichess-bot](https://github.com/lichess-bot-devs/lichess-bot) bridge. Set the engine name to engine.py, interpreter to its Python virtual environment, protocol to uci, ponder false, and pass the Lichess OAuth token via LICHESS_BOT_TOKEN (never commit a token). Accept standard rated or casual direct challenges with one game at a time. Disable automatic opening books, tablebases, automatic matchmaking and chat greetings for the first experiment. The bridge and engine are separate projects.

Reference comparison: [MinimalChess v0.2](https://github.com/lithander/MinimalChessEngine#version-02) reported 909 CCRL Blitz Elo with material-only iterative-deepening alpha-beta. This is not a Lichess rating prediction. Actual strength depends on hardware, time controls and opponent pool.

License: GPL-3.0-or-later, compatible with the chess library dependency.

## Experimental five-element evaluation

`EvalMode=five-elements` preserves the original four-element baseline and the identical search. All five scores compare the two sides directly (`relative_terms`). Force is the usual centipawn material difference plus a bounded relative material advantage, making equal exchanges more attractive when ahead and less attractive when behind. Space follows Seirawan's own count (including multiple pieces attacking the same square and friendly defended squares in enemy territory), expressed as a bounded relative advantage with a denominator floor. Time estimates useful deployment, not the chess clock: developed surviving minors, central pawn development and castling, tapered by game phase. Pawn structure is the original signed difference. King safety measures pawn cover, open files alongside the king, and enemy influence around the king, fading as enemy attacking material disappears. In his [2013 Saint Louis Chess Club lecture](https://www.youtube.com/watch?v=WljySK5GZ0o), Seirawan lists king position among five structural elements. [His publisher's sample of Chapter 4](https://www.newinchess.com/media/wysiwyg/product_pdf/82148.pdf#page=18) illustrates the exact space count and converting space into material then exchanging pieces. All weights and normalizations are experimental interpretations, not his prescribed numeric formula.

Compare v2 to the original without changing the live bot:

```sh
.venv/bin/python benchmark.py --out results/five-v-four --reference four-elements --candidate five-elements --pairs 6 --nodes 1800
```

### Faster search, unchanged positional scores

The static evaluator reuses attack maps and precomputed pawn masks. Each search also caches static evaluations and remembers previously preferred moves for move ordering, with bounded per-search dictionaries (32,768 entries each). No minimax scores are cached: repetition and fifty-move terminal checks still depend on actual game history. These are computation/ordering changes only, not new chess heuristics. The same position at a completed fixed depth has the same minimax score, although tied moves may be searched in a different order.

A Pi smoke benchmark compared the optimization against commit `ee8e2fd`, six positions (starting position, four opening/middlegame positions and a pawn ending), at the same 2.5-second search limit. Median completed depth rose from 3 to 4 plies; aggregate visited nodes per second rose from about 2,480 to 3,798. All five individual evaluation terms matched exactly for both sides on 1,200 randomly sampled legal positions; completed depth-3 minimax scores matched on all six speed-test positions. These are small performance measurements, not an Elo or playing-strength claim.

### Clock-aware search and quiet-move ordering (v0.2.0)

For a game starting with `B` milliseconds and increment `I`, Daniel's move budget is `floor(B/60) + I` through fullmove 60, then `I` from move 61 onward. With zero increment, the ceiling is `floor(B/100)` throughout. Actual remaining time minus 120 ms, the UCI `movetime` value if supplied, and `MaxTimeMs` are additional ceilings; the engine reserves 20 ms of the computed budget for returning its move. Default `MaxTimeMs` is 60,000 ms, and untimed requests without an explicit limit retain a 2-second fallback. For 5+3 the ceilings are 8 seconds then 3 seconds; for 10+5, 15 then 5 seconds; for 5+0, 3 seconds. The upstream bridge additionally caps its first move at 10 seconds to respect Lichess's first-move timeout. Iterative deepening still returns the best move from the last completed depth.

To give the engine exact per-game base and increment, use the function in `lichess_game_options.py` as `game_specific_options()` in the dedicated Seirawan bridge checkout's `extra_game_handlers.py`, preserving other custom handlers. It passes `InitialTimeMs` and `IncrementMs` from each game's Lichess metadata. Set `EvalMode: five-elements` and `MaxTimeMs: 60000` in its UCI options. Generic UCI GUIs without this extension use the first observed own clock as an initial-time estimate; they can explicitly supply both options if known. The engine uses `wtime/btime` and `winc/binc` from each `go` command for current clock and increment.

Move ordering now searches the previous preferred move, then captures or promotions ordered by victim/attacker values, then quiet moves that previously caused a beta cutoff at the same ply (two killer moves retained), then side-specific quiet-move history based on cutoff depth squared. Ties use the existing deterministic UCI move ordering. No positional scoring term, weights, or terminal-rule handling changes. At completed depth three on five opening positions, the new ordering visited 11,507 nodes versus 15,398 before (25.3% fewer), with identical scores.

Reproduce the time-limited search comparison:

```sh
mkdir -p results/clock-order
git show 1e7ac98:engine.py > results/clock-order/original.py
.venv/bin/python search_benchmark.py --reference results/clock-order/original.py --out results/clock-order/paired.json
```

In the six-position comparison, completed depth at 2.5 seconds was unchanged for all six positions, with the cutoff ordering visiting slightly fewer nodes per second (about 3,697 vs 3,828). With the new 5+3 clock ceiling, the completed depths were 5, 4, 4, 4, 4, and 8 instead of 4, 4, 4, 3, 3, and 8: three positions gained one ply. This is a small depth/throughput benchmark, not a measured Elo gain.

### Check-first ordering

Previous-best moves remain first, then checking moves for either side, then other captures/promotions, then killer and history-ordered quiet moves. The check detector reuses attack rays from the opposing king and handles discovered checks; it defers to python-chess for castling and en passant. It matched the python-chess reference on 31,320 legal moves (1,996 checks), plus explicit mirrored special-move tests, while the prepared detector took 0.124 s versus 0.938 s for the reference on that sample. The six-position 2.5-second benchmark against v0.2.0 retained the same completed depths (median four) and identical depth-three minimax scores; depth-three nodes were 11,524 versus 11,592, with about 8% lower raw nodes/sec. Ordering checks early alone cannot remove the horizon effect.

### Quiescence search

The `Quiescence` UCI check option defaults to true. When ordinary minimax reaches depth zero, it evaluates quiet positions only after searching legal captures (including en passant), promotions, and all legal check evasions when checked. It may stand pat only outside check until the bounded horizon guard. Normal tactical continuation is limited to six extra plies, with up to two more for checks; repetition, mate, stalemate, and insufficient-material checks still apply. All additional nodes count toward the same node and elapsed-time limits. The five static positional scores are unchanged. Disable `Quiescence` when reproducing older depth-limited results. Reported UCI depth remains the completed normal search depth, so a shallower nominal depth can nevertheless have better tactical coverage.

The UCI regression at depth one on `6k1/8/2p5/3r4/4Q3/8/8/4K3 w - - 0 1` correctly avoids the tempting Qxd5+, where the c6 pawn captures the queen. With quiescence disabled it selects Qxd5+; enabled it selects Qg6+. The test suite also verifies that a checked king cannot stand pat, legal promotions/check evasions are considered and the node budget is respected. This reduces horizon errors, but does not guarantee immunity from tactical blunders.


Five-position 5-second quiescence A/B benchmark (same five-element scoring, same check ordering) reduced the median completed nominal depth from 4 to 3. On the sample from the completed first v0.2.0 Lichess game, move 13 changed from Bxh4 to Bxf6 and move 14 from Nxd5 to Bxf6; move 15 stayed Bxf6. This is evidence of different tactical choices, not proof of better play in the full game. The depth-one queen/pawn-recapture regression is a direct test of the intended horizon fix. Playing strength still needs a separate rated sample.


## v0.4.0: native Rust engine

The default Rust UCI binary uses the same five-element evaluation, check-first alpha-beta move ordering, bounded quiescence, repetition/draw logic, and clock allocation as the Python reference. The small approved time-term correction subtracts two development units per surviving minor piece still on its home rank when the queen has ventured off her home rank. The phase taper remains unchanged; once the minors are deployed there is no penalty. This implements Seirawan’s advice to develop the supporting army before the queen (see his published Chapter 4 sample), rather than introducing a new positional principle. In the opening `1.e4 e6 2.d4`, the corrected Python reference chose `Nf6` instead of the premature `Qh4`.

Build and run the UCI engine:

```sh
cargo build --release --locked
cargo test --locked
./target/release/seirawan-system
```

The Rust engine defaults to `EvalMode=five-elements`, `Quiescence=true`, and a maximum of 12 normal plies (option range 1–24). It retains the same clock policy and supports the same game-specific Lichess options. For the bridge, set `engine.dir` to the compiled binary's directory, `engine.name` to `seirawan-system`, leave `engine.interpreter` unset, and set the UCI options `EvalMode: five-elements`, `MaxDepth: 12`, `Quiescence: true`, and `MaxTimeMs: 60000`. Install the same `game_specific_options()` shim to pass exact initial clock and increment. No credentials are included in the source or package.

### Cross-language verification and benchmark

`reference_fixtures.py` creates deterministic legal FENs, exact centipawn contributions for both sides, aggregate scores in all three evaluation modes, and sorted legal UCI moves. `cargo test` checks them on 1,164 positions. `rust_benchmark.py` compares through UCI against the Python reference; on seven positions at fixed depth three, both engines returned identical moves, scores, and node counts. At the same 2.5-second limit on the Raspberry Pi 4, Python reached completed depths 4, 3, 2, 3, 3, 3, 8 (median 3), Rust 7, 6, 5, 5, 5, 6, 12 (median 6). Rust reached the endgame depth cap in 0.532 s. Total nodes at the last completed iteration were 32,979 and 2,271,978 respectively; these counts exclude work in interrupted iterations and are not raw throughput or Elo measurements.

```sh
.venv/bin/python reference_fixtures.py
cargo test --locked
.venv/bin/python rust_benchmark.py --seconds 2.5 --out results/rust-port/paired.json
```

## v0.5.0: parallel root search

Rust supports the UCI spin option `Threads` (default 1, range 1–64).
One worker retains the original serial search. With multiple workers, each
iterative-deepening round searches the previous best move first, then divides
remaining root moves among the search workers, including the original search
thread. Workers share a monotonically increasing root alpha, common clock
deadline, cancellation flag, and (when supplied) an atomic total node budget.
Each has private bounded evaluation and move-ordering caches. Exact root ties
retain the original root ordering; incomplete rounds are discarded. The
five-element evaluation, quiescence, rules, and clock allocation are unchanged.
Scheduling can change the number of searched nodes and the completed depth.

On the four-core Raspberry Pi, the Lichess deployment sets `Threads: 3` and
restricts the full bridge process tree to three logical CPUs (e.g. Linux
`taskset -c 0-2`) with one simultaneous game. This leaves a CPU available
for the host rather than parallelizing all the way to four cores.

Reproduce the paired speed and correctness checks:

```sh
cargo test --locked
cargo build --release --locked
.venv/bin/python parallel_benchmark.py --seconds 2.5 --threads 1 2 3 --out results/parallel-v050/paired.json
```

In a seven-position paired benchmark on the Pi, with 2.5 seconds per move
and the three-CPU affinity described above, the completed normal search depths
were:

| Workers | Completed depths | Median | Sum of completed-iteration nodes |
| --- | --- | --- | --- |
| 1 | 7, 6, 5, 5, 5, 6, 12 | 6 | 2,271,978 |
| 2 | 7, 6, 5, 6, 6, 6, 12 | 6 | 4,666,261 |
| 3 | 7, 6, 6, 6, 6, 6, 12 | 6 | 6,723,480 |

Three workers reached one extra ply in three positions, with none losing
depth; the last position reached the configured depth cap in 0.423 s
versus 0.532 s serial. Every depth-three score and selected move matched
across all three configurations. The node counts exclude unfinished
iterations and include potentially redundant parallel work; they are not
a raw throughput or Elo estimate. Thread scheduling can vary results.

## v0.6.0: persistent transposition table and geometric clock

The Rust UCI `Hash` option (16 MiB default, 0 disables, maximum 128 MiB)
allocates a fixed-size, 64-shard shared transposition table. Workers store
the searched remaining depth, mate-distance-normalized score, exact/lower/upper
bound, best move, board key, reversible-history fingerprint, clock and generation.
Scores can cut off only at the matching depth and draw-history context; a
matching board with a different history or depth can still supply a move-ordering
hint. No interrupted subtree stores a score. The table survives successive
`position` and `go` commands, and resets on `ucinewgame` or a change in the
evaluation or quiescence option. This leaves all positional terms and weights
unchanged. As with ordinary Zobrist tables, hashes are probabilistic identities.

Compare `Hash=0` and `Hash=16` using three workers, the same seven positions
and the same 2.5-second budget on the Raspberry Pi:

| Hash | Completed depths | Median | Fixed-depth-four nodes |
| --- | --- | --- | --- |
| 0 MiB | 7, 6, 6, 6, 6, 6, 12 | 6 | 240,353 |
| 16 MiB | 7, 7, 6, 6, 6, 6, 12 | 6 | 204,789 |

The table gained one ply in one position and none lost depth; the fixed-depth
search used 14.8% fewer nodes, with identical scores and selected moves in all
seven positions. A consecutive-position UCI replay of four opening turns
reported 257 prior-search hits, including 45 actual cutoffs from earlier
searches. A new game reset the prior-hit counter to zero. Timings and node
counts vary with thread scheduling; no Elo improvement is claimed.

```sh
.venv/bin/python tt_benchmark.py --seconds 2.5 --threads 3 --out results/tt-v060/paired.json
```

The new clock allocation supersedes the step function described under v0.2.0.
For initial clock `B`, increment `I`, and fullmove number `m >= 1`, each
move has a ceiling of `I + floor(0.9 * B * (1-r) * r^(m-1))`, where
`r = 2^(-1/20)`. The extra time halves every 20 moves and geometrically sums
to at most 90% of the initial clock, leaving a nominal 10% base reserve for
overhead and contingencies. A zero-increment game uses the same decay towards
zero. Actual clock minus 120 ms, explicit UCI movetime, the existing MaxTimeMs
ceiling, bridge first-move timeout and 20-ms search reserve remain in force.
For 5+3, nominal ceilings are 12.197 s, 7.760 s, 5.380 s, and 4.190 s on
moves 1, 20, 40 and 60; they converge smoothly towards 3 s. This time policy
does not change the evaluation. The Python reference uses the same formula.

## v0.7.0: a small optional opening repertoire

Set the Rust UCI option `OwnBook=true` (default false) to use a local,
deterministically ordered repertoire of 29 standard opening lines up to
12 plies. Its source is the [Lichess chess-openings CC0 dataset](https://github.com/lichess-org/chess-openings),
pinned at commit `48a8c0e733facfdc9a3723fe882e51ec28014074`. The lines are
curated for conventional opening development, not ranked by win percentage;
the actual selected legal moves are in `src/openings.tsv`. They cover the
Italian, Ruy Lopez, Scotch, Four Knights, Petroff, Sicilian, French,
Caro-Kann, Scandinavian, Queen's Gambit, London, Indian defenses, English,
and Réti among others. There is no live opening-database lookup.

While in book, the engine immediately returns a verified legal move.
The first position without a matching book entry ends book use for that
game permanently, starting the geometric clock at search move one with
the actual remaining clock (including saved increments) as its base.
If no current clock is supplied, fall back to the configured initial time
or first observed clock. Subsequent moves use that same anchor, rather
than resetting the time budget. The existing actual-clock safety reserve
and explicit ceilings still apply. `ucinewgame` resets the opening state.
Explicit depth/node/infinite analysis bypasses the book, and turning the
option off preserves v0.6.0's previous clock policy. No changes are made
to the Seirawan evaluation or transposition search.

The Lichess bridge keeps its own online and Polyglot books disabled; it
sets the Rust engine's local `OwnBook: true` option. The UCI smoke test
checks legal book play, cancellation of book use on deviation, and the
deferred clock's real remaining-time anchor.

```sh
cargo test --locked
cargo build --release --locked
.venv/bin/python book_benchmark.py --out results/book-v070/smoke.json
```

On the Pi the six white book moves in the Italian line were returned in
1.31–14.38 ms apiece (including the UCI new-game handshake). With a
simulated 317 seconds remaining entering move seven of a 5+3 game, the
first searched move received a 12.718-second ceiling, and the next received
12.387 seconds from the same anchor. The search was capped at depth one for
this fast protocol test, not as a measure of production playing strength.

## v0.8.0: source-aligned evaluation (`EvalMode=seirawan`)

The source-aligned evaluator is the engine's sole UCI play mode. It adds
more of the source material without altering search, book or clock behavior.
For Lichess bridge configurations, change any old `EvalMode: five-elements`
to `EvalMode: seirawan` (or omit it to use the default). The old Python
reference and original golden fixtures are retained to audit historical
behavior, and the new evaluator has independent exact-score fixtures.
All five new terms are checked for antisymmetry on 1,164 reference positions.

| Element | Source-grounded idea | Implementation and limits |
| --- | --- | --- |
| Force | Relative global material and superior local force; printed nominal values 1/3/3/5/9 | Exact nominal values, a bounded simplification bias, concentration of distinct attackers/defenders in the enemy king sector or near an actionable weak pawn. Local counts are material-weighted once per piece, not per controlled square. |
| Time | Purposeful turns, development and initiative; timing in pawn endings | Effective minor-piece mobility, central pawn development, connected rooks and castling, premature queen penalty, modest queenless home-minor development debt while own rooks remain, a small phase/center-sensitive move-right premium, and a conservative clear-passer race bonus. A static estimate, not a history-dependent tally of wasted moves. |
| Space | Control of squares in the opponent's half; use of open lines | Raw space count includes multiple attacks and friendly defended squares; since v0.13.0, absolutely pinned pieces count only influence along their king-pinner ray. Relative normalization and a small open/half-open rook-file bonus. |
| Pawn structure | Durable weaknesses, passed pawns, pawn majorities and plans | Prior island/isolation/doubled/support terms, backward-pawn detection, actual attack or open-file pressure on weaknesses, only the leading doubled passer counted, reduced blockaded-passer bonus, connected passers, mobile distinct-file wing majority. |
| King position | Safety while other pieces attack, active king in the ending | Phase-tapered shelter/exposure with enemy influence, progressively weighted centralization, king escort and enemy-passer blockade, a small direct-opposition bonus in pure pawn endings. Not an exact king-and-pawn oracle. |

Source references (page numbers use the revised 2026 edition; older editions
differ):

- Yasser Seirawan, [Play Winning Chess, chapter 2: Force](https://www.newinchess.com/media/wysiwyg/product_pdf/82148.pdf), pp. 48–50. Nominal values and global versus localized superiority; the author explicitly cautions against treating numerical values as universal.
- Yasser Seirawan, [Play Winning Chess, chapter 4: Space](https://www.euroschach.de/media/products/yasser-seirawan-play-winning-chess-pb-hc-teaser.pdf), pp. 98–103. The published Seirawan–Belotti and Capablanca–Treybal examples give raw counts 10:7 and 23:5 respectively. Both are exact regression tests in the engine.
- Yasser Seirawan, [Winning Chess Strategies, introduction and chapter 3](https://www.euroschach.de/media/products/seirawan-winning-chess-strategies-teaser.pdf), pp. 7–8, 37–51. Positional plans, stopping counterplay, trading to neutralize threats, weak pawns, open lines and permanent versus temporary advantages.
- Yasser Seirawan, [Winning Chess Endings, chapter 2](https://www.euroschach.de/media/products/yasser-seirawan-winning-chess-endings-pb-hc-teaser.pdf), pp. 40–46. Pawn-race timing, direct opposition and active kings escorting or blockading pawns.
- Yasser Seirawan, [Saint Louis Chess Club: Minority Attack / Pawn Structure](https://www.youtube.com/watch?v=WljySK5GZ0o), 2013. The club identifies the five structural elements, including king position, and the lecture topic as the minority attack.

The public excerpts do not reproduce every page of chapters 3 and 5 of
`Play Winning Chess`; the time and pawn-structure implementational details
above are explicitly informed interpretations, not a supposedly exact
formula or word-for-word transcription of those chapters. No source prescribes
the centipawn weights, taper factors or bounding constants.

Inspect all five signed contributions (from the side to move):

```sh
./target/release/seirawan-system --terms seirawan 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1'
```

Run the source-example and legacy-regression tests, then a paired opening
comparison with equal node budgets and no book influence:

```sh
cargo test --locked
cargo build --release --locked
.venv/bin/python source_benchmark.py --reference-binary /path/to/v0.7.0/seirawan-system --nodes 12000 --max-plies 180 --out results/source-audit
```

The benchmark uses one search worker, matching hash and quiescence settings,
alternates colors for each opening, and counts only actual terminal outcomes.
Unfinished games are explicitly unscored. It measures a practical tradeoff:
if a richer but slower evaluation improves decisions at the same node budget,
we must still check time-limited playing strength on the target hardware.


### Paired pilot results

On an eight-logical-CPU x86-64 laptop (not the live Raspberry Pi), with one
search worker per engine, the six opening pairs (colors reversed) gave:

| Match limit | Candidate wins | Draws | Losses | Unfinished |
| --- | ---: | ---: | ---: | ---: |
| 12,000 nodes per move | 5 | 1 | 6 | 0 |
| 50 ms UCI movetime per move | 3 | 5 | 3 | 1 |

Before the later CPU-profiling pass, at equal nodes the candidate's total engine-call time was 8.28 s
versus 6.28 s for the old evaluator in the same games (about 32% more);
the initial implementation took 9.34 s versus 6.30 s. The optimized
version retained the exact same game results and move counts in the paired
node pilot. At equal time, completed games were evenly scored; one game
at the 180-ply ceiling was not scored. These short, low-budget games are
not evidence of increased Elo, nor a Pi-depth measurement.

```sh
.venv/bin/python source_benchmark.py --reference-binary /path/to/v0.7.0/seirawan-system --seconds 0.05 --max-plies 180 --out results/source-audit-time
```

The published material and space calculations are deterministic test
fixtures. In addition, 19 Rust unit tests cover source-inspired judgments,
including useful minor deployment, local force, backward pawns, clear
pawn races and king activity, and the 1,164-position integration test
verifies the historical evaluator, exact frozen source-aligned term scores,
and new term antisymmetry. These are
regression checks of intended behavior, not a claim that the proposed
mathematical weights reproduce every judgment in the books.


### CPU profile and semantics-preserving optimization

The profile uses 1,164 legal reference positions, a single pinned laptop CPU
core, and repeated batched evaluations. On the original source-aligned
implementation the most expensive individual groups were refined pawn
structure (192 ns/position), king-sector local force (177 ns), and local
force at weak pawns (171 ns). Component timings use precomputed inputs for
individual functions and should not be interpreted as additive sampling
percentages for the entire search.

The optimization computes both king-sector concentrations and raw space while
generating each attack map, caches isolated/backward pawn flags for both
structural and local-force evaluations, and precomputes the 128 passed-pawn
masks. Local target force avoids an unpredictable branch per participant.
No rules, weights or normalization changed. In the same profiling harness,
the complete evaluator fell from 1,088 to 794 ns/position (27% less time).
The historical evaluator measured 499–511 ns/position; this is a more nuanced
assessment, so its remaining cost is expected. The test compares all five
term scores on every reference position against the frozen pre-optimization
implementation, not merely their sums.

Run the component profile (optimized release build):

```sh
cargo test --release --locked --lib profile_terms -- --ignored --nocapture
```

Compare complete depth-limited UCI search CPU work on Linux with the saved
pre-optimization source-aligned binary:

```sh
.venv/bin/python profile_search.py --before /path/to/pre-optimization/seirawan-system --depth 6 --repeats 3 --out results/profile-search.json
```

In three alternating-order fixed-depth-six trials on seven positions, both
binaries visited exactly 3,822,274 nodes, with identical scores, chosen
moves and completed depths. Median engine CPU time fell from 5.87 to 5.19
seconds (11.6% less), and elapsed search time from 5.90 to 5.23 seconds.
In a separate single-run matched one-second test, one of seven positions
gained a ply and none lost depth (7,6,5,5,5,6,12 → 7,7,5,5,5,6,12).
Nodes at the last completed iteration rose from 1,881,880 to 2,259,854.
These are laptop CPU measurements, not a Raspberry Pi or Elo claim.


## Opponent-clock pondering (v0.9.0)

Standard UCI `Ponder` is optional and off by default. Enable the GUI's
pondering setting (for lichess-bot, set the bridge's `engine.ponder: true`,
not a managed UCI option). After returning our move, the engine supplies
one legal predicted reply in `bestmove ... ponder ...`, using the
transposition table's principal reply when available and a cheap static
ranking fallback otherwise. In the opening book it can predict a book
reply directly. This is compatible with python-chess's existing UCI
pondering protocol; no private extension to the bridge is necessary.

When the GUI sends `go ponder` on the predicted position, the engine
reconstructs the opponent's turn from the supplied move history. It keeps
the principal prediction and ranks the other legal replies using
full-window shallow negamax (bounded to 100 ms and interruptible). It
speculates on up to one distinct reply per configured search worker;
if fewer legal replies exist, spare workers are assigned to the
available branches. A FEN without prior move history falls back to one
branch. All workers share the same bounded transposition table. No
speculative bestmove is emitted before `ponderhit` or `stop`.

When the real move arrives, cancel and join the speculative workers.
On `ponderhit` or after a prediction miss (`stop` then a fresh
`position`/`go`), transfer a completed result only when the exact board
and complete game history match. Restart iterative deepening at the next
depth with all normal workers; valid entries for other subtrees remain
in the transposition table. An unanticipated move receives a fresh
search with that cache, and a new game or configuration clears the
speculative results. Depth/node-limited analysis does not inherit the
speculative result. Pondering is bonus computation: its elapsed time
never consumes the regular geometric own-clock budget. On a direct hit
the tiny cancel/join overhead is subtracted to respect the actual
remaining time. The configured depth cap and proved mates can still end
search early.

The evaluation formula is unchanged. No extra cores beyond `Threads`
are used for computation. On the 4-core Pi we retain the existing
three-core affinity and three-worker limit.

Run the black-box protocol and Python-chess integration benchmark on Linux:

```sh
cargo test --locked
cargo build --release --locked
taskset -c 0-2 .venv/bin/python ponder_benchmark.py --wait 1.5 --ms 350
```

In a laptop pilot with three workers and 350 ms actual move allowance
(including 20 ms reserve), 1.5 seconds of opponent time improved the
primary predicted position from depth 6 to 7. The alternative branch
resumed at depth 6 and completed depth 7; an unpredicted reply used the
shared cache without a root seed. Primary/alternative/miss all returned
in about 330–333 ms on our clock. The engine did not emit a bestmove
before the opponent move or stop; python-chess's real ponderhit path
also passed. This is a protocol and search-depth smoke benchmark, not
an Elo measurement.

With a longer ten-second opponent interval, the same primary position
reached depth 8 instead of 6 and still used 331 ms on its own clock.
The alternate branch resumed at depth 7 with 332 ms of own-clock
thinking. The tests also cover one worker, a forced reply using all
three workers, no early bestmove even when the depth cap is reached,
and exact-history seed validation.


## v0.10.0 search and pawn-fact reuse (candidate)

No changes to the five evaluation categories, centipawn weights, move-clock
allocation, book, or pondering protocol.

- **Principal variation search (PVS).** Interior nodes and the serial root
  search the first move with the normal alpha–beta window. Later moves
  get a null-window probe; a fail-high that does not already prove a cutoff
  is repeated at the original full window. This is an exact search
  optimization, not reduced-depth speculation. Parallel root tie handling
  is unchanged. A regression compares PVS and full-window fallback scores
  at the same completed depths with one and three workers.
- **Pawn-fact cache.** Each worker has a lazy 4,096-entry direct-mapped cache
  keyed by both exact coloured pawn bitboards. Pawn attacks, passed and
  leading passed pawns, isolation/backward status, support, doubled/island
  counts, and fixed passer bonuses are reusable until a pawn moves or is
  captured. The complete key is checked after hashing. Piece pressure,
  blocked advancement, mobile wing majority, king/rook activity, all
  current attacks, and phase are recomputed at every evaluated position.
  Frozen per-term values from all 1,164 legal positions are tested through
  the cache, including a same-pawns/same-material, different-piece-pressure
  regression. Material counting already uses cheap population counts;
  no separate material hash or approximation has been added.

### Local benchmarks and an experiment not included

All timings below were on the personal x86-64 laptop, using UCI and
Linux CPU accounting, pinned to CPU 2 for fixed-depth serial runs or
CPUs 0–2 for three-worker matched-clock runs. They are not Pi or Elo
measurements. The eleven fixed-depth positions include five opening
positions, an additional French position, a pawn ending and four tactical
fixtures; two are solved/forced before the requested depth cap.

- PVS alone: depth five, 11 positions × 2 repeats. All completed scores
  matched; nodes 651,923 → 559,220; median CPU 0.825 → 0.715 seconds.
  In a separate 800 ms three-worker comparison, one of seven positions
  gained one ply in both repeats and none lost a ply.
- Pawns alone, layered on PVS: depth six, 11 positions × 2 repeats. All
  scores, moves and node counts matched (3,155,558 nodes); median CPU
  4.48 → 4.03 seconds. At 800 ms with three workers all completed depths
  matched.
- Combined against v0.9.0: depth six, 11 positions × 2 repeats. Completed
  scores and depths matched for all 22 comparisons. Nodes
  4,122,540 → 3,155,558 (-23.5%), median CPU 5.70 → 4.065 seconds
  (-28.7%), median elapsed 5.735 → 4.100 seconds (-28.5%).
  At 1.5 seconds with three workers, the median completed depth rose
  from 6 to 7; one position gained a ply in both repeats and a second
  gained a ply in one repeat, with no losses. Median nodes at last
  completed iteration increased 5.46M → 6.78M (+24.2%).

A conservative late-move-reduction (LMR) experiment reduced one ply for
late non-pawn quiet moves only in null-window nodes at depth ≥4. It
excluded checks, captures, promotions, killers, mate windows and
sparse endings and re-searched reduced fail-highs at full depth.
At depth six it saved 22.5% nodes and 27.5% CPU compared with PVS,
but changed one of eleven exact scores (+1 centipawn and a different
bishop move in the Sicilian). In two matched 800 ms trials it gained
no completed plies. LMR is inherently selective: these pilot results
do not justify enabling it by default, so the candidate leaves it out.

Reproduce the combined measurements using an archived v0.9.0 binary and
a release build of the candidate:

```sh
taskset -c 2 .venv/bin/python optimization_benchmark.py \
  --before /path/to/v0.9.0/seirawan-system --depth 6 --repeats 2 --tactical --exact \
  --out results/search-optimization/final-fixed.json
taskset -c 0-2 .venv/bin/python optimization_benchmark.py \
  --before /path/to/v0.9.0/seirawan-system --seconds 1.5 --threads 3 --repeats 2 \
  --out results/search-optimization/final-timed.json
```


## Adaptive game clock (introduced in v0.11.0)

The original geometric allocation remains the soft budget. `AdaptiveTime`
is an opt-in UCI check option (default off since v0.12.1). The default
uses the fixed geometric budget; set it to true to enable adaptive
time allocation. Pondering and its speculative reuse are independent
of this option. Only ordinary real game-clock searches use
adaptation. Explicit movetime, depth and node commands preserve their
existing budgets and neither accrue nor spend credit. Book moves still
defer the geometric clock anchor and are not credited.

The time-management idea comes from Stockfish's
[official search.cpp, time-management section](https://github.com/official-stockfish/Stockfish/blob/eddeb1efac08b29133ff001c2ac82cb4f9afa60f/src/search.cpp)
(`fallingEval`, `timeReduction`, `bestMoveInstability`). This is a small
independent policy using completed root results, not Stockfish's tuned
formula, and does not change any Seirawan scoring or search heuristic:

- Start each real move with the normal geometric allowance. From depth
  four, if the last three completed iterations agree on the best move
  and their total score range is at most 15 centipawns, target 60% of
  the soft allowance (minimum 40ms, never above soft).
- If a recent best move changed or evaluation fell by at least 40cp
  versus either of the previous two completed iterations, allow a larger
  target. Without credit, that is just the soft allowance. A forced legal
  reply returns immediately; proved mates and the existing depth cap
  can also end search before the target.
- Extension is limited to saved bank credit, at most half the current
  soft budget, `MaxTimeMs`, and actual reported remaining time minus
  the existing 120ms clock reserve. The recursive search additionally
  reserves 20ms for handoff. A deadline changes only between completed
  root iterations, and all workers use the same absolute target.
  A newly stable result can shorten a deadline after that iteration;
  elapsed time already spent cannot be reclaimed.
- Count real own-turn elapsed milliseconds plus the 20ms search reserve.
  Unused soft allowance is credited, and use beyond soft debits that
  credit. The bank is capped at 10% of the initial base and 30 seconds,
  whichever is smaller. It cannot finance a future move based on
  expected savings. Unexpected positions, repeated roots, new games
  and relevant option changes reset the bank; external stop cannot
  mint credit. The next eligible root must be a legal opponent reply
  after the previously issued move.
- Ponder remains bonus calculation. On a direct hit, own-turn timing
  starts at receipt of `ponderhit`, including speculative-worker join
  overhead; on a miss it starts at the real `go`. A completed speculative
  result is just one observation, not evidence of three stable iterations.
  Only real own-clock work is charged or generates savings.

This is a heuristic for allocating time, not calibrated confidence:
a stable move can still be wrong, and an unstable move can merely be
one of several near-equal alternatives. Actual process scheduling/GUI
handoff can also delay a wall-clock response, which is why the existing
reserves remain. Playing strength has not been measured.

### Real-clock tests on the laptop

```sh
cargo test --locked
cargo build --release --locked
taskset -c 0-2 .venv/bin/python adaptive_clock_benchmark.py --expect-demo
taskset -c 0-2 .venv/bin/python ponder_benchmark.py --wait 1.5 --ms 350
```

The benchmark uses a deliberately short 12-second base and 500ms
increment so the test finishes quickly. On a single laptop CPU, a
stable opening search with normal allowance 867ms reached depth 7 in
about 500ms rather than 847ms with adaptation off, selecting the same
move and saving 346ms of credit. The forced-reply example used 1ms
of measured own-turn time and saved 618ms from its 639ms allocation.
After a real legal opponent reply, a falling evaluation justified
extending 634ms to 951ms; that search used 932ms and reached depth 7,
versus depth 6 in about 614ms without adaptation. The bank fell from
618ms to 300ms. These are small synthetic protocol/clock tests, not a
claim of increased Elo. The optional `--expect-demo` assertion is for
the laptop timing examples and may not apply at very different CPU speeds.

Tests also cover a zero allocation under 120ms remaining, new game and
repeated-root resets, exact budget bounds, repeated-budget safety over
999 moves, explicit movetime/depth/nodes bypass, raw UCI primary/alternate/
unpredicted ponder replies, and python-chess real-clock ponder hit/miss.

The original explicit-clock pondering benchmark still passes, with 350ms
commands returning in roughly 331–335ms. A separate fixed-depth-five A/B
on 11 positions × two repeats, using the v0.10.0 reference binary and
adaptive candidate, returns identical scores, moves, depths, and node
counts (559,220 nodes each trial). The frozen 1,164 position evaluation
regression also remains unchanged. The opening-book benchmark confirms
the unchanged deferred geometric anchor (first searched move's allowance
12,718ms, second 12,387ms in the 5+3 example). A real-clock search stopped
externally at 1ms also earned zero bank credit.

## v0.12.0 queenless king activity (candidate)

The positional principles and all four non-king evaluation terms are unchanged.
The king term previously rewarded centralization by at most 24cp, attenuated by
enemy piece phase, while still penalizing absent pawn cover after queens were
traded. In [Tomasdfgh–Seirawan-System-Bot](https://lichess.org/game/87Tk1lti),
the bot retreated 29...Ka8 and remained there until 41...Kb8 while the
opposing king reached f5.

The new, explicitly experimental weights implement the active king's
escort/blockade role described in [Seirawan, Winning Chess Endings, chapter 2,
pp. 40–46](https://www.euroschach.de/media/products/yasser-seirawan-winning-chess-endings-pb-hc-teaser.pdf).
The original king score is retained exactly whenever either queen remains or
the combined non-pawn phase is at least 12 (minor = 1, rook = 2, queen = 4).
In lower-material queenless positions, blend in the new score linearly,
reaching full weight at phase six:

- Centrality has up to 60cp of weight (10cp per step toward the four center
  squares).
- The king gets a distance gradient for escorting its passed pawn, blockading
  an enemy passed or advanced pawn, or approaching one of its pawns actually
  attacked by the opponent. Select only the strongest task to avoid counting
  the same role several times; the maximum task bonus is 54cp.
- Ordinary absent pawn shelter is substantially less important. Real enemy
  rook/minor attack coverage into the king zone is still penalized, based on
  the existing per-piece attack maps. Legal move generation, quiescence, and
  tactical search are unchanged. Pure pawn opposition retains its existing
  8cp bonus.

In the exact 29... position from the game, the four non-king terms are
identical after either Ka8 or Kc8. From Black's perspective the old king term
prefers Ka8 by 4cp; the revised term favors Kc8 by 19cp. In an initial
three-worker fixed-depth-eight UCI laptop comparison, v0.11.0 actually
selected Ka8; the candidate selected Kc8. Their scores were -127cp and
-149cp respectively, **on different evaluation functions**, not a measured
advantage over the old move. On the recorded 33... position the same search
changed f5 to Na2; this demonstrates a change in ranking, not proof Na2 is
objectively stronger. It still chooses tactical non-king moves when warranted.

The original 1,164-position source-aligned fixture is retained verbatim.
An additional v0.12 king-only fixture freezes the intentionally changed fifth
term. Across the original positions, all four other terms were bit-for-bit
identical and the king scores were unchanged outside the queenless taper
(only six of the original mixed-game positions changed king scores). New tests
cover approaching passed and threatened pawns, worsening king safety from a
real rook threat, and the observed 29... retreat.

Reproduce the observed position benchmark:

```sh
cargo build --release --locked
.venv/bin/python king_activity_benchmark.py \
  --before /path/to/v0.11.0/seirawan-system --depth 8 --threads 1 \
  --moves 29 33 39 41 --out results/king-activity/final-fixed8.json
```

The benchmark records actual legal choices, scores, elapsed time and
completed nodes in the exact recorded FENs. It is not an Elo estimate or
proof of a won/drawn alternative game.

The final optimized candidate repeated the depth-eight test with one laptop
CPU and one search worker: 29...Ka8 → Kc8, elapsed 3.919 → 3.911 seconds
and nodes 3,544,841 → 3,367,800. The recorded 33...f5 again changed to
Na2; 39...Rf8+ was unchanged; the late 41...Kb8 changed to c5. A separate
general fixed-depth-five benchmark over 11 positions × two repeats retained
every queen-present root's chosen move, score, and completed depth; two
positions searched one additional node because the tree can transition to
the revised endgame. The pure pawn ending retained its chosen Kb4, with the
expected revised score. Overall median CPU 0.665 → 0.660 seconds and nodes
559,220 → 559,251; no material slowdown in this small sample. Timing is
from a laptop, not the Pi. Both debug and release test suites passed.


## v0.13.0 absolute pins and positional space

Seirawan's [chess curriculum, pp. 190–194](https://saintlouischessclub.org/wp-content/uploads/2025/02/Yasser-Curriculum-Aug-2019.pdf#page=190) distinguishes a pin to the king (absolute) from a relative pin. For positional space only, mask off-ray influence of each absolutely pinned piece, irrespective of the side to move. A pinned slider retains influence along its pin ray, including the pinner and friendly defended squares; a pinned knight contributes no space, and a diagonally pinned pawn still counts its capture along that diagonal. The rook-file component similarly requires usable vertical influence along the pin ray. Relative pins, transient checks, pawn moves without captures and other legal-move filtering are not added to the space formula. This is a positional interpretation, not a new pin bonus or a formula prescribed by Seirawan.

The geometric attack map stays intact (pinned pieces still attack squares for king legality), as do Force, Time, Pawn Structure, King Position, search and clocks. Both published space count examples stay exactly 10:7 and 23:5. Independent python-chess pin masks generate the new space reference with `python pin_space_fixtures.py`: 104 of 1,164 relative space scores change; all four other terms match the previous frozen scores. The historical v0.8/v0.12 fixtures are retained unchanged.

Illustrative after-23.Bc4 position `r2k3r/1p1b4/2p2p2/p1b1p2p/P1B1P2N/7P/1PP2PP1/2RR2K1 b - - 0 23`: the bishop on d7 is pinned by Rd1 to Kd8, so Black's raw count drops 11→9 (White stays 14). The black space term changes −16→−22 cp; all other terms are identical. No extra pin penalty is used.

On the same single laptop CPU, the 11-position UCI fixed-depth-five suite (3 repeats) used median 2.23→2.25 CPU seconds and 559,251→553,261 nodes. Median depth was five, all completed depths unchanged. Equal 500ms timed searches (2 repeats) also completed identical depths position by position; nodes 694,341→668,836 (median sums). This pilot indicates modest per-node overhead and no observed lost ply, not a strength or Elo measurement. Reproduce with `optimization_benchmark.py --before /path/to/v0.12.1/seirawan-system --depth 5 --repeats 3 --tactical --out results/pin-space-v013/fixed.json` and separately `--seconds 0.5 --repeats 2 --tactical --out results/pin-space-v013/timed.json`.

## v0.14.0 bounded root check-only proof (candidate)

A [completed-game audit](rookie-audit.md) screened 1,313 non-forced decisions in
20 rated games. It exposed a particularly striking perpetual-check error:
the engine preferred 62.Nxd8 with a large material advantage, but Black's
forcing queen checks could guarantee a draw. Adding quiet checks throughout
quiescence helped a few shallow cases but raised fixed-depth cost 65% and
lost plies at equal wall time. That experiment was rejected.

Instead, after a completed root iteration of depth ≥3, if its proposed move
scores at least +150cp (and is not a search-proved mate), verify whether the
opponent has a check-only strategy that guarantees at least a draw, against
**every** legal defender response. Attacker nodes require one proved check;
defender nodes require all legal evasions to be proved. A terminal mate for
the attacker, stalemate, insufficient material or draw under the engine's
existing exact-repetition/50-move rules proves the bound; mate of the attacker
does not. Every candidate proof has a 256-node / 14-ply ceiling and honors
the normal shared node, time and external-stop limits. Hitting a limit or
finding no strategy is unknown, never positive proof. The full game history
and each path move are included. Results are cached per root choice, never
transferred to unrelated roots or stored in the transposition table.

A proven root choice cannot score above a draw. This is only an **upper
bound**, not proof that the bot can force a draw itself. An ordinary root
re-search looks for a positive alternative among moves without such a proof,
using no synthetic alpha lower bound. If no positive alternative completes,
the original legal move may be retained with UCI `score cp 0 upperbound`;
an interrupted deeper rescue preserves an earlier completed positive
alternative when available. This does not alter the evaluator, qsearch,
geometric clocks or ponder setup. It catches only forcing check-only
sequences, not all tactical threats. No score is learned from Stockfish.

The final local depth-five UCI holdout (11 positions, 3 repeats, single
laptop CPU) used 2.26→2.27 median CPU seconds, 553,261→553,329 nodes,
all 33 scores and depths matched. Equal 800ms runs kept median depth
five; repeated trials showed at most one lost ply in one pawn-ending
run, within timing variability. On the actual perpetual-check regression,
the old binary chose Nxd8 at depth five (+11.69), the proof version Qe3
(+8.35). Under the same 800ms the old version reached six plies but
still chose Nxd8; the proof version reached five and selected Qe3.
The extra root verification costs time specifically on proved cases;
this is a single targeted fix, not a general Elo improvement.

### Principal variation diagnostics

Completed UCI iterations now report the actual main line of the selected
search result, including root-proof rescue alternatives and valid ponder
seeds, instead of just the first move. Main-line tracking follows exact
searched improvements; a short tail from an exact transposition hit is
extended only with exact entries matching remaining depth and full history.
Every displayed move is replayed and checked for legality; a missing TT tail
or terminal position may leave a shorter line, rather than inventing moves.
This is diagnostic only, not another move-ordering or evaluation change.

`pv_benchmark.py` checked 184 emitted lines (13 positions, 1/3 workers,
Hash=0/16, up to depth four): all legal and full length. Comparing the
PV build against the proof-only build, 11-position depth-five holdout
(3 repeats) had identical 33/33 completed depths, scores and node counts
(553,329), median CPU 2.25→2.25 seconds. Equal 800ms runs also had 22/22
identical depths and scores, 1,024,368 median aggregate nodes in both.
Example completed depth-five rescue PV in the historical Nxd8 position:
62.Qe3 Rd6 63.Qc5 Rfd7 64.Re5. The line is the engine's analysis, not a
guarantee of the opponent's actual moves.


### Completing minor development after a queen exchange

Seirawan's own [curriculum, development section, pp. 215–216 and 246–247](https://saintlouischessclub.org/wp-content/uploads/2025/02/Yasser-Curriculum-Aug-2019.pdf#page=216)
emphasizes mobilizing and coordinating the pieces rather than moving them
without purpose. A queen exchange by itself need not finish development.
The candidate Time term therefore adds a modest development debt only
when **both queens are absent** and the side still has a rook:

- Count only knights on their own b/g starting squares or bishops on their
  own c/f starting squares. A returned home minor on a different square is
  not penalized by this new rule.
- Use the existing geometric targets minus friendly occupancy and opposing
  pawn attacks. A home bishop with useful reach in enemy territory, or a
  minor with at least four usable targets, has no additional debt. Three
  targets incur one development unit; zero to two incur two.
- Subtract the debt from useful-development units, using the existing
  `5 × game-phase / 24` taper. This is about 5cp for two units at phase
  12, vanishing with the side's last rook. It is not a new evaluation
  category or a fixed penalty independent of material phase.

These values are our modest engineering interpretation, not a numerical
formula prescribed by Seirawan. Static placement cannot distinguish an
unmoved piece from one that has intentionally returned to its original
square, and "usable" means pawn-safe, not a guarantee against all enemy
tactics. Material, the other four terms and ordinary search still decide
whether a development move is safe. A regression where the only knight
development square would hang to a rook avoids taking that move.

The early-queen penalty, existing off-home mobility and phase taper,
and Force, Space, Pawn Structure and King Position are unchanged. The
new independent fixture from `development_time_fixtures.py` changes
six of 1,164 historical static Time scores; other four frozen term scores
and legal move lists remain identical. Targeted tests cover both colors,
an active long-diagonal home bishop, inactive bishop, flexible/blocked
knight, presence of a queen, and absence of an own rook.

Independent holdout: `development_benchmark.py` selects the midpoint
of asymmetric home-minor debt positions in each of 11 completed games from
the frozen audit sample. All changed static scores matched the independent
Python calculation (Time changes 1–9cp, all four other terms exact). At
fixed depth five, all 11 root moves matched, 468,611→474,278 total nodes
and 1.932→1.964 total wall seconds. At equal 800ms all completed depths
matched (median six), 10/11 root moves stayed the same; the one changed
choice in [rLGoPNDj](https://lichess.org/game/rLGoPNDj) was 13.Ne3→Bf4,
activating a home bishop. A separate Stockfish 18, 180k-node check rated
these two moves approximately −0.16 and +0.30 respectively. This is a
safety spot check, not a tuned objective. The count of chosen moves reducing
own home-minor debt rose from one to two in this small timed sample.

General holdout (11 positions × 3 fixed-depth-five repeats): 33/33 scores
and depths identical, median CPU 2.26→2.26s, nodes 553,329→556,781. Equal
800ms (2 repeats) had 22/22 identical scores and depths, median CPU
6.850→6.835s. No observed lost ply in these pilots, not an Elo claim.

Generic analogous queenless position
`r1b2rk1/ppp2ppp/8/2b1p3/4P3/2P5/PP2BPPP/RN3RK1 w - - 0 16`:
White's Time term changes +4→0cp, with Force 0, Space −15, Pawn Structure
+6, King Position 0 all unchanged. Both choose 16.Rd1 at depth five, but
the previous PV develops Nb1 later via 18.Na3, whereas the new PV includes
17.Nd2 and 18.Nc4. This is a modest nudge, not a forced development move.

## v0.15.0 classical search improvements

Three independent search improvements leave the five-term Seirawan static
evaluation unchanged:

1. At interior null-window nodes, try the legal preferred move before
   generating and sorting siblings.
2. Conservative late move reductions (LMR): search late quiet moves one ply
   shallower at eligible null-window nodes, then re-search at full depth
   on fail-high. Do not reduce checks, captures, promotions, check evasions,
   preferred/killer moves, shallow nodes or near-mate bounds.
3. Aspiration windows: from depth four, try the prior completed score ±24
   and retry at full width/depth on a miss. Interrupted retries retain the
   previous completed iteration.

All three are on by default. UCI options `LateMoveReductions` and
`AspirationWindows` may be set to `false` independently; changing either
clears shared search bounds and saved ponder results. LMR is selective and
may change scores and miss tactics; disabling it retains full-depth
alpha-beta/PVS with the other exact optimizations. No learned evaluation.

The laptop pilot found approximately 2× same-depth speed versus v0.14
(12.54 to 6.23 seconds in separate matched-suite runs). LMR gave most of
the improvement; it tied a 12-game equal-time match, with two significant
tactical regressions and one improvement in the historical audit.
Aspiration added 7.3% on top of LMR, with all 33 fixed-depth scores matching,
one tactical improvement and no new regressions, and won 7–5 in a small
12-game test against LMR alone. These pilots do not establish an Elo gain.

## v0.16.0 guarded null-move pruning and opt-in futility

The five-term evaluation remains entirely classical and unchanged.
`NullMovePruning` is a UCI check option defaulting to true.
`FutilityPruning` defaults to false; enable it explicitly for experimental
play (or build with `--features futility-pruning`). Ponder workers inherit
the same policy, and switching any search option clears the cached
search bounds and saved ponder results.

Null-move probes are limited to non-PV interior nodes at depth >=4 with
static evaluation above the cutoff and sufficient non-pawn material and
pawns. No probes while in check, near a mate/50-move threshold, en passant,
or nested in a speculative pass. A fictitious history is isolated from
the real game history and never stores real transposition bounds. A
passing-turn fail-high only supplies a lower bound.

Futility skips late quiet frontier/pre-frontier moves when static
evaluation plus a conservative margin cannot reach alpha. Always search
at least one real move, preserve checks, captures, promotions, preferred
and killer moves, check evasions and advanced pawns; never prune within
a hypothetical null branch or near a mate/50-move boundary.

Both are selective. In the laptop pilot the guarded null variant had
12–16.5% lower depth-seven time over v0.15, with all 41 historical
tactical assessments unchanged and a small 7–5 paired match win.
Futility added 17% speed and won 7.5–4.5 against null-only, but in
historical game 1qpT1Z65, position before 19...Be7, it missed a forced
mate that 19...f5 avoided at a 0.5-second, one-core limit. Therefore
futility is opt-in only, and no Elo improvement is claimed. The combined
experimental build took 29.6% less fixed-depth time versus v0.15 on the
laptop, gaining a ply in 6/55 equal-clock searches with none lost.

## v0.17.0 exact search/evaluation speedups

Three independent optimizations are now default build features:
deferred child board construction (exact geometric check classification,
with castling/en-passant fallback); bitboard pawn-file and king-distance
evaluation; and a bounded, collision-verified static evaluation memo.
These do not change Seirawan's evaluation weights or the search ordering.
Null-move pruning remains default on, futility default off.

On the laptop, the combined experimental build used 16.8% less CPU at
fixed depth than v0.16.0, with identical moves, scores and node counts
on all 33 paired searches. At single-thread 1+1 timing, eight of 41
historical positions completed one or more additional plies and none
lost depth; two oracle losses improved, one worsened by six centipawns,
and no new forced-mate losses appeared. Another 16 severe-time-pressure
tests matched moves and depths. See the repository's
`staged-children-benchmark.md`, `exact-eval-stack-benchmark.md`, and
`bullet-regression-v016.md` for protocols and limitations.
These are speed measurements, not an Elo claim.

## v0.18.0 exact search speedups

Three default optimizations preserve evaluation, search ordering and
terminal rules: staged interior move sorting (defer the quiet suffix
until needed), dense indexed quiet-history scores (32 KiB per worker),
and bitboard masking of grouped tactical destinations before move
expansion in quiescence (including legal en passant, quiet promotions
and every check evasion). Experimental clustered TT and incremental
geometry are not included. Null-move remains default on, futility off.

The laptop pilot used 21.3% less CPU at fixed depth than v0.17, with
identical moves, scores and node counts in 55 paired searches. At
single-thread simulated 1+1 timing, six of 41 searches reached an
extra ply, three improved their moves and none worsened. Six of 16
low-clock tests reached an extra ply; one improved, one worsened.
Identical-depth analysis of the latter confirmed that all versions
choose the same inferior move at depth 9 and 10. No Elo claim.
See the repository benchmark notes for protocols and limitations.

## v0.19.0 selective search optimization

The source-aligned five-term evaluator is unchanged. The late-move
reduction can now shorten a low-history quiet move by two plies only
at sufficiently deep, late-ranked null-window nodes (depth ≥ 6,
zero-based rank ≥ 8, depth × (rank + 1) ≥ 70). A promising history
score retains the original one-ply reduction; all fail-highs are
re-searched at full depth.

An optional experiment with guarded reverse futility pruning is distinct from ordinary futility:
at depth 1–2 a non-PV position whose static score exceeds beta by
180 centipawns per remaining ply can return the lower bound after
checking legal terminal and draw rules. It excludes thin-material,
check, near-mate, en-passant, near-fifty-move and fictitious null-probe
positions. `ReverseFutilityPruning` can be switched independently
through UCI; both reverse and ordinary `FutilityPruning` are off by default. The release search change enabled by default is adaptive LMR only.
Both rules remain selective, not exact minimax transformations.
The standard portable build remains `cargo build --release --locked`.

### Optional CPU-specific profile-guided build

The local executable can be optimized from representative completed
PGN games, without changing the evaluation or search policy. Install
Rust's matching LLVM tools and Python chess first:

```sh
rustup component add llvm-tools
python3 -m venv .venv
.venv/bin/pip install -r requirements.txt
PYTHON=.venv/bin/python PGO_CPU=cortex-a72 scripts/build-pgo.sh games/*.pgn
```

Use `PGO_CPU=native` on another CPU, and optionally `PGO_JOBS` for build
parallelism. The binary is `target/pgo/seirawan-system`; the ordinary
portable release executable is untouched. The script samples real legal
positions, trains an instrumented executable, quits it gracefully to
flush the LLVM counters, and compiles that exact source revision again
with the merged profile. Re-run for each new revision; never reuse an
incompatible old profile. Intermediate builds are kept under
`target/pgo/run.*` for provenance and can be removed after validation.

## v0.20.0: exact endgame knowledge and interactive analysis

Two narrowly scoped, proven draw patterns are enabled in the standard build:

- Lone king and rook pawn against bare king, when the defending king has
  access to the pawn's promotion corner.
- King, wrong-colored bishop and one or more pawns on a single rook file
  against bare king, with the defending king having access to that corner.

They produce a sufficient geometric search verdict, not an assumed material
value or a claim that the game has actually ended. Ordinary legal terminal,
repetition, and fifty-move rules still take precedence. The engine continues
to select a legal practical move at a recognized root. The five static
positional terms and material weights remain unchanged; no external tablebase
or embedded outcome table is used. See [proof rationale and test
provenance](docs/endgame-proofs.md).

The standard executable also supports `seirawan-system analysis`. That launch
subcommand enables UCI analysis mode, with MultiPV, focused `searchmoves`,
and optional five-term evaluation tracing using the same engine. Ordinary
UCI play remains the default when no argument is supplied.

The existing adaptive late-move reductions, aspiration and null-move
pruning remain enabled; ordinary and reverse futility remain off by default.
Experimental positional promotion-route scoring is not enabled. The two
default theorem features are `minor-fortress-experiment` and
`kpk-draw-experiment`; separate research builds can select explicit Cargo
features with `--no-default-features`. No stronger-playing or Elo claim is
made from exact-score recognition and the bounded regression results.

### Interactive analysis (Nibbler or another UCI GUI)

Build once with `cargo build --locked --release`. The same executable
supports both ordinary UCI play and an analysis subcommand:

```sh
./target/release/seirawan-system          # ordinary UCI, analysis off by default
./target/release/seirawan-system analysis # UCI, analysis on by default
```

The `analysis` subcommand selects the startup `UCI_AnalyseMode` default
without changing the evaluator, search features or binary. `EvalTrace`
remains off and `MultiPV` remains 1 until explicitly enabled. The UCI
option can still be changed after launch. No special Cargo feature or
second executable is required.

In [Nibbler](https://github.com/rooklift/nibbler), choose **Engine →
Choose engine...** and select `target/release/seirawan-system` (not the
Python bot launcher); set the engine argument to `analysis` if the GUI
supports arguments. Choose **Engine → MultiPV → 1** for fastest search
or 2–5 to compare alternatives, and enable centipawn display. The score
is a classical evaluation, not a calibrated win/draw/loss probability;
Seirawan does not report WDL. Nibbler's Leela-specific statistics are not
available. Standard chess is supported, not Chess960.

The default UCI engine remains unchanged for ordinary game commands.
`go infinite` analyzes until `stop` (or waits at MaxDepth, default 12),
and `go searchmoves` restricts the first ply to the specified legal
moves. Set `MultiPV` above 1 to rank alternatives, or
`UCI_AnalyseMode` to true for the normal analysis path including
explicit timed/depth/node searches without book, ponder or game-clock
bank. The full-window MultiPV and focused-root sweep is serial by
design and may be much slower than ordinary MultiPV=1. Every reported
rank at a depth comes from a completed sweep of all allowed root
moves; a cutoff mid-iteration retains the prior completed result.
The normal unrestricted MultiPV=1 search still uses the selected
Threads setting. Scores are selective search estimates, not proofs;
a proven opponent checking resource can cap a positive score
at zero, marked as `upperbound` (not a guaranteed draw).

For a human-readable explanation, launch `seirawan-system analysis` in a
terminal and enter the following UCI commands (wait for results between commands):

```text
uci
setoption name EvalTrace value true
setoption name MultiPV value 3
position startpos moves e2e4 e7e5
eval
go depth 4
```

`eval` emits the static root evaluation as Force, Time, Space, Pawn
Structure, King Position, and total. With `EvalTrace` enabled, every
completed PV additionally reports the static terms **after its first
move** and **at the displayed PV's end**, from the original root side's
perspective (all figures centipawns). These are not a decomposition
of the searched score; terminal results, tactical quiescence, truncated
PV or bound proofs can make the searched score differ. A negative
term is a disadvantage to the stated side. The optional trace is
emitted as standard UCI `info string`; see the raw engine log or
terminal since Nibbler does not render a custom five-term panel.
No probabilities or fictional exact search-score decomposition are
generated.

To compare a historical move separately use, e.g.,
`go depth 5 searchmoves g1f3`, preserving the full position history via
`position startpos moves ...` when available. Existing direct CLI
`--score seirawan FEN` and `--terms seirawan FEN` still work and report
from the side to move. Run `python3 scripts/analysis-smoke.py` after
building for a headless UCI smoke test.

## v0.21: basic mate conversion

In two exact material families only, King Position now rewards progress
toward the appropriate mating corner. Bishop and knight prefer either
corner matching the bishop's color; two opposite-colored bishops prefer
any corner while bringing their supporting king nearer. No stored mating
sequences or tablebases are used. Existing search and terminal conditions
remain responsible for actually finding mate and avoiding draws. Both
features are enabled by default; the other evaluation and search defaults
remain unchanged. See [source, scope and validation](docs/endgame-proofs.md#v021-basic-mate-conversion).


### Optional expanded historical opening book

The expanded local repertoire adds 18 screened choices from games involving
Yasser Seirawan without replacing any prior opening choice. See
[selection and coverage](docs/opening-repertoire.md). `OwnBook` still defaults
to false; no evaluation or search behavior is changed with the book disabled.

## v0.22: available Force and expanded opening book

The five principles remain the complete evaluation framework. Force now
credits the side to move half of its single largest immediately available
approximate exchange, including capture of a checking piece. Material is
not treated as fully usable if it is directly vulnerable. This is a
static, pin-compatible assessment, not a search or calculation of a whole
exchange sequence. The third experimental local-force exchange ledger is
not included. All other positional terms, search settings and terminal
rules remain unchanged. See [the formula and static validation](docs/available-force-v022.md),
[paired depth and accuracy gate](docs/v022-release-gate.md), and
[expanded optional opening book](docs/opening-repertoire.md).


## v0.23.0: concentrated and reserve Force

The static evaluator now permits cheap exchanges to account for local
concentration and latent supporting pieces revealed as exchanges proceed.
The calculation is a square-local ledger, not a game-tree search, and
changes only the available-Force interpretation of the five principles.
The six exact profile optimizations improve search and evaluator throughput
without changing fixed-depth scores, choices, PVs or node counts relative
to the unoptimized reserve-Force logic. The expanded opening repertoire
is preserved and still defaults off.

The UCI `ClockPolicy` setting defaults to `surplus15` and offers `legacy`, `current`,
`surplus15`, `surplus12`, and `surplus10`. These affect the search
controller only, never the evaluator's board-tempi Time principle.
The alternative geometric policies recompute from the current clock,
and the surplus variants allocate a faster geometric decay to time
ahead of the opponent. Fixed depth/nodes and explicit movetime retain
their original semantics and the low-clock reserve is unchanged.
See [clock-policy validation](docs/v023-two-clock-screen.md).
