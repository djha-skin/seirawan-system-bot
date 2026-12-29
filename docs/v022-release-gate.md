# v0.22 release gate (Dec 29, 2026)

The two independently validated static Force corrections are enabled by
default; the provisional local concentration correction is excluded. The
expanded book contains 18 screened additions, preserves every legacy key,
and remains off by default. Ordinary no-book search algorithm and pruning
settings unchanged. Initial candidate binary SHA256
bc2de294585e90567a99780cc30426cc0ed996f5e4e3823699fdb0be152cf355;
exact v0.21 baseline SHA256
198825dfc2859d5722bab12a7b6ff58cdb4c129105e34bab03a5a2e66ca1d216.
The tested feature set is identical to the v0.22 default build.

## Performance and accuracy

Seirawan standing development suite, 72 fixed distinct game roots (8 opening,
32 middlegame, 32 endgame, balanced colors), actual nominal 1+1, adaptive clock
policy, book off, one thread Hash16, no pondering. Alternated engine order on
personal laptop same physical core; exact same positions and clock banks.
Stockfish 18 reference 100k nodes per root and conditioned move; 48 common
meaningful finite positions, abs root <=250 cp. No sealed data.

| Measure | v0.21 | v0.22 candidate |
|---|---:|---:|
| Median completed depth | 8 | 8.5 |
| Mean completed depth | 8.75 | 9.01 |
| Aggregate searched nodes/second | 526,848 | 570,103 |
| Mean move accuracy | 91.98% | 92.12% |
| Mean centipawn loss | 24.94 | 24.67 |
| Mate transitions | 0 | 0 |

19 roots gained completed depth; 2 lost; 51 unchanged. Profile of identical
uncached Rust evaluator workload (1,164 boards, release microbench, same
compiler and CPU): full aligned eval 1,504→1,708 ns/position, attack-map
preprocessing 801→843 ns; new available-Force logic itself 22.8 ns/position
with shared prepared maps. Per-call costs and whole-engine node rates are
not directly interchangeable, as the changed evaluation changes its search
tree. The required paired median completed search depth has been attained.
This laptop benchmark is not a Pi-specific throughput claim.

## Verification

63 tests with the two Force corrections enabled, including 8,460 independently
scored static children (236 checked) and 1,164 exact frozen historical Force
deltas. The only changes to the frozen score expectations are those independently
calculated deltas in Force; other terms and legal moves stay exact. The Rust
book test proves preservation of legacy choices; headless UCI smoke verifies
default disabled and all 18 added choices exactly. A paired actual-game smoke
is being collected before handing back the release; no strength claim from
static scores or median depth alone.
