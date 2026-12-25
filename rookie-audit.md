# Completed-game tactical audit: December 25, 2026

Audit of the twenty named **completed rated 5+3 blitz games** from v0.10 through v0.13. Source: the public Lichess games linked below, with versions supplied from historical local game logs. No live games were studied. The script `rookie_audit.py` uses Stockfish 18, Threads=1, Hash=32, full PGN history. Screen each non-forced bot decision with 12,000 nodes for unrestricted and played-move-restricted branches; if the unrestricted top move is the actual move, reuse that result. Refine at 180,000 nodes per branch any preliminary loss ≥100 cp while the unrestricted score is >−550 cp, plus the illustrative Na5. Mate scores are normalized to a large signed number only for screening; differences involving mate are not centipawn measurements. Nonidentical best/played search depths, path dependence, and fixed budgets mean these are estimates, not exhaustive tactical proofs; a low-budget screen can miss errors. This is not an Elo comparison.

| Version | Games | Non-forced bot decisions | Refined ≥150cp loss, pre-move score >−500 cp |
|---|---:|---:|---:|
| 0.10 | 2 | 98 | 0 |
| 0.11 | 13 | 940 | 16 |
| 0.12 adaptive | 1 | 68 | 0 |
| 0.12 geometric | 2 | 103 | 1 |
| 0.13 | 2 | 104 | 1 |
| Total | 20 | 1,313 | 18 |

41 moves were deep-tested, including the illustrative Na5; 18 exceeded a loss threshold of 150cp with pre-move score above −500cp, 27 exceeded 100cp. Sparse, unequal sample sizes, opponents, game lengths, and selection make per-version numbers descriptive only.

## Main confirmed examples

All scores are Stockfish from our bot's perspective; the played move is restricted at the root. Numbers are approximate pawns, not the Seirawan evaluation units.

| Game | Move | Best→played | Explanation |
|---|---|---|---|
| [bnoZaO0t](https://lichess.org/game/bnoZaO0t) v0.11 | 62.Nxd8 | +5.57→0.00 | Rook capture lets the enemy queen force perpetual check; Qe3 instead. Historic engine score +11.6 depth 7. |
| [4dv0KLAL](https://lichess.org/game/4dv0KLAL) v0.11 | 31...d4 | 0.00→−4.89 | Qc6+ and a series of checks with severe king exposure; Rhc8 held equality in the reference line. Historic score +5.94 depth 7. |
| [BEGreQm8](https://lichess.org/game/BEGreQm8) v0.11 | 52.f4 | +4.54→0.00 | ...Nf3, fxe5 Nxh2+ and Ra1+/Ra2+ repetition. Historic score +7.03 depth 9; nonchecking Nf3 is outside a check-only proof. |
| [eS6slOqO](https://lichess.org/game/eS6slOqO) v0.11 | 12...Qe7 | +1.09→−2.71 | 13.Nxh7 Kxh7 14.Qh5+ Kg8 15.Ng5 forces queen exchange for knight; h6 earlier. Historic score +1.13 depth 7. Our bot recovered and won later. |
| [4dv0KLAL](https://lichess.org/game/4dv0KLAL) v0.11 | 28...Bd5 | +2.12→−1.67 | Rad8 was stronger. Historic +4.22 depth 9. |
| [rLGoPNDj](https://lichess.org/game/rLGoPNDj) v0.12 geometric | 43...Ba2 | +2.95→+0.28 | Missed bishop-ending conversion with 43...Kg5; not a simple hanging piece. |
| [a4nUFMNT](https://lichess.org/game/a4nUFMNT) v0.13 | 25.g5 | 0.00→−2.13 | ...Bf8; missed cxb4 and subsequent checking knight captures. Historic +0.20 depth 9. |
| [oHvpqE20](https://lichess.org/game/oHvpqE20) v0.13 | 7...Na5 | −0.25→−0.72 | No clean piece loss after b4, possible Nxc4 counterplay; not a material blunder by itself. |

Additional refined ≥150cp cases: eS6slOqO 49...Rh1 (0→−2.74); 87Tk1lti 10...Ne7 (+0.07→−2.55); 1qpT1Z65 17...Qc3 (−2.51→−4.91), 15...Qa2 (−0.48→−2.33), 16...Qxb2 (−0.55→−2.34); 4dv0KLAL 14...Qd2 (−1.10→−3.41), 15...Qxe3+ (−3.25→−5.29), 23...Qc7 (0→−1.95), 22...Be6 (+1.73→−0.09); 6YHoncO2 17.Ne5 (+1.45→−0.74); 7pOC9A4p 17.a4 (+0.31→−1.39). These include positional disagreements or already difficult situations, not 18 provably hanging pieces.

## Search experiment, not evaluation tuning

The ordinary quiescence search includes captures/promotions and all legal evasions when checked, but does not include quiet checks unless in check. Adding quiet checks across the first three q plies improved some shallow decisions but was a poor use of time: 11 untouched UCI positions, fixed depth 5, two repeats, 2.27→3.74 median CPU seconds (+65%) and 553,261→934,515 nodes (+69%); at 800ms two opening positions lost a ply in both repeats. It did not prevent the two highlighted perpetual-check throws at equal time. The experiment was **rejected**, not included.

A narrower independent root proof checks whether the opponent can force at least a draw using checks alone against *every* defender response. It is a real upper bound only; no proof from a depth or time cutoff, and no new evaluator term. On a proved cap, search for a positive alternative without treating the cap as an alpha lower bound. Details in README. In the concrete FEN after 61...Rf7 (see game; exact before 62.Nxd8):

```
3r2k1/5r2/p1N1pq2/P5pp/1PP1R3/R2P2P1/5P1P/2Q3K1 w - - 3 62
```

After Nxd8 Black can force Qxf2+ Kh1 Qf3+ Kg1 Qf2+ Kh1 Qf3+ Kg1 Qf2+, reaching threefold. The ordinary v0.13 search reproduced Nxd8 at depth 5 and equal 800ms (depth 6); the root-proof prototype selects Qe3 at depth 5 under both limits. This is an actual specific improvement, not evidence every other blunder is fixed.

## Reproduce

```sh
python rookie_audit.py fetch
python rookie_audit.py scan
python rookie_audit.py refine
python rookie_audit_search.py /path/to/v0.13/seirawan-system base
python rookie_audit_search.py target/release/seirawan-system rootproof
```

Results in ignored `results/rookie-audit/`. Use an isolated CPU and the same host/configuration for runtime comparisons. Individual played-move analyses are intentionally independent of the engine's ranking; there is no automated fitting to Stockfish.

## Supplementary completed PeachFruit game (not part of the frozen 20)

[PeachFruit, DQg3azNt](https://lichess.org/game/DQg3azNt), White, v0.13, completed rated 5+3 loss. Stockfish 18, 180k nodes for each unrestricted and played branch, moves 7–35. The decisive earlier tactical miss was 16.b3 (−0.14→−2.45; 16.Nc5 held near equality). The actual continuation was ...Qe5 17.f4 Qd4+ 18.Kh1 Qa7 19.Qc3 Qxa6, losing the bishop. 29.c4 worsened −4.65→−5.77 and 31.Rff2 worsened −5.68→−6.49, but position was already poor. The apparently hanging rook on 35.h4 was pinned on g2 by the bishop on c6 to Kh1. The best available moves 32.Rd1, 33.Rfd2 and 34.Rxg2 were already −6.56, −6.84 and −8.03 respectively. By move 35 the deeper search showed forced mate against White (best h3 mate against in 15, played h4 mate against in 13). Thus fixing 35.h4 is not a meaningful tactical improvement. The narrow check-only proof in v0.14 is not expected to cure the original 16.b3 because the forcing setup starts with a nonchecking ...Qe5.

Reproduce the supplementary analysis with
`python rookie_audit_peachfruit.py > results/rookie-audit/peachfruit-deep.jsonl`.
