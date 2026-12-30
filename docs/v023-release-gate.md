# v0.23 release gate

The validated reserve-Force correction and seven screened feature defaults
are enabled. Clock management is separate from on-board Time: surplus15 is
the conservative new default and legacy remains selectable. The existing
opening book is preserved, off by default. Other tactical motifs remain
research only.

## Static evaluation and correctness

Across 486 comparable held-out positions, static move accuracy rose from
73.41% to 82.08%; the count of large errors fell from 158 to 96.
The packaged source passed 71 tests (one ignored), including independent
local-Force reference tests, and 24/24 exact fixed-depth search comparisons
against the profiled evaluator (move, depth, score, PV and nodes). Both
clock options and all 18 previously expanded opening-book replies passed
UCI smoke testing. See the linked research notes for methodology.

## Clock-only gate

Two independent color-swapped actual-clock sets: 9 wins, 6 draws, 8 losses
and one capped game (52.17% of the 23 scored games). No time forfeits or
engine errors; median depth 9 for both policies. On matched 5+3 root scenarios
the new policy spent 34% less time when behind and 20% more when ahead with
the same move accuracy. This validates the intended behavior, not an Elo gain.

## Target hardware and final joint match

Frozen source commit: `ef27a2c26512b0206c489b509d07d248cad2c1b8`.
Original exact validated crate SHA256:
`eb01c93dd642adbb2e0acfa95f3f3753dc51775de0008fd5d510a5d3ad414470`.
Laptop binary SHA256:
`500cdf643395e1784ef0088b0a73baa4089e653f4862e4c75902f1b7c1c5b436`.
Pi generic binary:
`bcf45b6ecc4de83a2e98ab0659a0d7648aa7fa2e82e79692797178cd22d9a744`.
Pi-native binary:
`f4891ca45707abac252cd5669a276bbbab6c186cfbfea6755a5111b06f608fea`.

On the Raspberry Pi, 36 matched 1+1 roots using the exact packaged candidate
versus live v0.22:

| Measure | v0.22 | v0.23 generic | v0.23 native |
|---|---:|---:|---:|
| Median depth | 7.5 | 7.5 | 7.5 |
| Mean depth | 8.056 | 8.194 | 8.194 |
| Nodes per second | 234,233 | 242,467 | 242,642 |

Five roots gained a ply, none lost a ply for either candidate.

Twelve fresh frozen historical openings, each played with both colors at
actual 1+1, single thread, book off, v0.22 legacy versus v0.23 surplus15.
All 24 games completed naturally: **6 wins, 11 draws, 7 losses** (47.92%),
13 checkmates, 10 repetitions, 1 insufficient material; no flags, caps, or
engine errors. Median depth 9 both, mean 9.496 v0.23 vs 9.189 v0.22
across 1,402 moves per engine; mean elapsed 1.628 vs 1.356 seconds.
The small paired match is effectively even, not evidence of a measured
playing-strength gain, and the preserved depth and static improvement
support a release for live rating measurement.

This report is a documentation-only revision of the frozen tested source.
