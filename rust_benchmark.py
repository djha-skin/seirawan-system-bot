#!/usr/bin/env python3
"""Compare the exact Python reference and Rust engine through UCI."""
import argparse,chess,chess.engine,json,pathlib,statistics,sys,time
from search_benchmark import OPENINGS

def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',default='target/release/seirawan-system');p.add_argument('--seconds',type=float,default=2.5);p.add_argument('--out',type=pathlib.Path,required=True);a=p.parse_args();rows=[]
 boards=[]
 for line in OPENINGS:
  b=chess.Board()
  for m in line.split():b.push_san(m)
  boards.append(b)
 b=chess.Board();[b.push_san(m) for m in ('e4','e6','d4')];boards.append(b)
 boards.append(chess.Board('4k3/8/4p3/3pP3/3P4/2K5/8/8 w - - 0 1'))
 with chess.engine.SimpleEngine.popen_uci([sys.executable,'-B','engine.py']) as py, chess.engine.SimpleEngine.popen_uci([a.binary]) as rust:
  for eng in (py,rust):eng.configure({'EvalMode':'five-elements','MaxDepth':12,'Quiescence':True})
  if 'Hash' in rust.options:rust.configure({'Hash':0})
  for i,b in enumerate(boards):
   row={'position':i+1,'fen':b.fen()}
   for name,eng in (('python',py),('rust',rust)):
    info=eng.analyse(b,chess.engine.Limit(depth=3));score=info['score'].pov(b.turn);row[name+'_fixed3']={'score':score.score(mate_score=100000),'nodes':info.get('nodes'),'move':info['pv'][0].uci()}
   assert row['python_fixed3']['score']==row['rust_fixed3']['score'],row
   for name,eng in ((('python',py),('rust',rust)) if i%2==0 else (('rust',rust),('python',py))):
    start=time.monotonic();info=eng.analyse(b,chess.engine.Limit(time=a.seconds));elapsed=time.monotonic()-start;row[name]={'depth':info['depth'],'completed_nodes':info['nodes'],'seconds':round(elapsed,3),'move':info['pv'][0].uci(),'score':info['score'].pov(b.turn).score(mate_score=100000)}
   rows.append(row);print(json.dumps(row),flush=True)
 summary={name:{'median_depth':statistics.median(r[name]['depth'] for r in rows),'completed_nodes':sum(r[name]['completed_nodes'] for r in rows),'seconds':sum(r[name]['seconds'] for r in rows)} for name in ('python','rust')}
 print(json.dumps(summary),flush=True);a.out.parent.mkdir(parents=True,exist_ok=True);a.out.write_text(json.dumps({'rows':rows,'summary':summary},indent=2)+'\n')

if __name__=='__main__':main()
