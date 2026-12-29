#!/usr/bin/env python3
"""Actual UCI verification for explicit opening-book additions and default off."""
import pathlib,runpy,sys,re
Engine=runpy.run_path('scripts/analysis-smoke.py')['Engine']
new=sys.argv[1] if len(sys.argv)>1 else 'target/release/seirawan-system'
old=sys.argv[2] if len(sys.argv)>2 else '../seirawan-system-release-v021/target/release/seirawan-system'
a,b=Engine(new),Engine(old)
try:
 for e in (a,b):
  e.send('uci');lines=e.until('uciok');assert 'option name OwnBook type check default false' in lines
 for prefix in ['', 'e2e4 g7g6', 'e2e4 c7c5 g1f3 e7e6']:
  lines=[]
  for e in (a,b):
   e.send('ucinewgame');e.send('position startpos'+(' moves '+prefix if prefix else ''));r=e.go('go depth 4');assert not any('opening book' in x for x in r);lines.append(r)
  def norm(r):
   x=[l for l in r if l.startswith('info depth ')][-1];return re.search(r'depth (\d+) score (.+?) nodes (\d+)',x).groups(), x.split(' pv ')[-1],r[-1]
  assert norm(lines[0])==norm(lines[1]),(prefix,lines)
 a.send('setoption name OwnBook value true')
 count=0
 for line in pathlib.Path('src/openings-expanded.tsv').read_text().splitlines():
  if not line or line.startswith('#'):continue
  label,path=line.split('\t');*prefix,move=path.split();a.send('ucinewgame');a.send('position startpos moves '+' '.join(prefix));r=a.go('go wtime 60000 btime 60000 winc 1000 binc 1000');assert any('opening book '+label in l for l in r),r;assert r[-1].split()[1]==move,r;count+=1
 print(f'UCI: {count} expanded choices correct; book off exact depth/score/nodes/PV/bestmove parity on 3 roots')
finally:a.close();b.close()
