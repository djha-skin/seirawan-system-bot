#!/usr/bin/env python3
"""Release smoke: default-off book, legacy keys, and all 18 screened additions.
Force now intentionally changes nonbook search; do not assert old move parity.
"""
import pathlib,runpy,sys
Engine=runpy.run_path('scripts/analysis-smoke.py')['Engine']
new=sys.argv[1] if len(sys.argv)>1 else 'target/release/seirawan-system'; e=Engine(new)
try:
 e.send('uci');assert 'option name OwnBook type check default false' in e.until('uciok')
 rows=[line.split('\t') for line in pathlib.Path('src/openings-expanded.tsv').read_text().splitlines() if line and not line.startswith('#')]
 assert len(rows)==18
 # Use ordinary fixed-depth search to verify absence of book with its
 # disabled default. New static Force may change the output versus v0.21.
 for label,path in rows[::6]:
  *prefix,move=path.split();e.send('ucinewgame');e.send('position startpos moves '+' '.join(prefix));r=e.go('go depth 4');assert not any('opening book' in l for l in r) and r[-1].startswith('bestmove '),r
 e.send('setoption name OwnBook value true')
 for label,path in rows:
  *prefix,move=path.split();e.send('ucinewgame');e.send('position startpos moves '+' '.join(prefix));r=e.go('go wtime 60000 btime 60000 winc 1000 binc 1000');assert any('opening book '+label in l for l in r),r;assert r[-1].split()[1]==move,r
 print('UCI: default off; all 18 expanded choices exact. Legacy lookup parity is covered by Rust unit test.')
finally:e.close()
