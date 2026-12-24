# Seirawan System Bot

An unofficial hobby project inspired by GM Yasser Seirawan's *Play Winning Chess* (1990), with IM Jeremy Silman's contributions to the book. [Book preview and historical credit](https://www.newinchess.com/media/wysiwyg/product_pdf/82148.pdf). Not endorsed by either author or publisher. [Lichess BOT account](https://lichess.org/@/Seirawan-System-Bot).

The question: how much playing strength do four understandable chess principles add to plain material evaluation? Both modes use the same iterative-deepening minimax (negamax), alpha-beta pruning, basic capture ordering and node/time limits. No NNUE, opening book, tablebase or quiescence search. The engine uses the chess library for legal move generation.

The **material** mode counts pieces. The **four-elements** mode adds phase-scaled development and castling as time proxies, influence in the opponent's half as space, and simple pawn islands, doubled and isolated pawns, connected pawns and passed pawn bonuses. These numerical weights are our own initial implementation, not values asserted by the book. Inspect `terms(board,color)` to understand any score. All weights are in centipawns.

## Run and test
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
