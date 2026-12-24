#!/usr/bin/env python3
"""Generate deterministic cross-language golden evaluation and move fixtures."""
import random
from pathlib import Path
import chess
from engine import relative_terms, evaluate
KEYS=('force','time','space','pawn_structure','king_safety')
rng=random.Random(82653)
positions=[]
for _ in range(20):
    b=chess.Board()
    for _ in range(60):
        if b.is_game_over():break
        positions.append(b.copy(stack=False))
        b.push(rng.choice(list(b.legal_moves)))
for fen in ('rn1qkb1r/4pp1p/3p1np1/2pP4/4P3/2N5/PP3PPP/R1BQ1KNR w - - 0 1',
            '5k2/8/8/8/8/8/8/4K2R w K - 0 1','8/8/8/k2pP2R/8/8/8/4K3 w - d6 0 1',
            '7k/P7/8/8/8/8/8/4K3 w - - 0 1','6k1/8/2p5/3r4/4Q3/8/8/4K3 w - - 0 1',
            '4k3/4Q3/8/8/8/8/8/4K3 b - - 0 1','7k/5Q2/6K1/8/8/8/8/8 w - - 0 1'):
    b=chess.Board(fen);positions.extend((b,b.mirror()))
lines=[]
for b in positions:
    terms=[str(relative_terms(b,c)[k]) for c in (chess.WHITE,chess.BLACK) for k in KEYS]
    values=[str(evaluate(b,m)) for m in ('material','four-elements','five-elements')]
    moves=' '.join(sorted(m.uci() for m in b.legal_moves))
    lines.append('\t'.join([b.fen(),','.join(terms),','.join(values),moves]))
Path('tests/reference.tsv').write_text('\n'.join(lines)+'\n')
print('Wrote',len(lines),'deterministic legal positions.')
