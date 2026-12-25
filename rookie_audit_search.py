#!/usr/bin/env python3
"""Reproduce 8 finished-game UCI comparisons after rookie_audit.py refine."""
import chess,chess.engine,chess.pgn,json,pathlib,time,sys
base=pathlib.Path('results/rookie-audit')
rs=[json.loads(x) for x in (base/'refined.jsonl').read_text().splitlines()]
focus={'12...Qe7','31...d4','28...Bd5','52.f4','62.Nxd8','25.g5','19...Be7','43...Ba2'}
def run(binary,label,limit,threads=1):
 rows=[]
 with chess.engine.SimpleEngine.popen_uci([binary]) as eng:
  eng.configure({'Threads':threads,'Hash':16,'OwnBook':False,'AdaptiveTime':False,'MaxDepth':12})
  for r in rs:
   if r['move'] not in focus:continue
   with (base/f"{r['id']}.pgn").open() as p:g=chess.pgn.read_game(p)
   b=g.board()
   for m in list(g.mainline_moves())[:r['ply']]: b.push(m)
   assert b.fen()==r['fen']
   t=time.monotonic();info=eng.analyse(b,limit,game=object())
   mv=info['pv'][0]
   row=dict(id=r['id'],historic=r['move'],fen=b.fen(),move=b.san(mv),uci=mv.uci(),cp=info['score'].pov(b.turn).score(mate_score=100000),depth=info['depth'],nodes=info['nodes'],wall=time.monotonic()-t,label=label,limit=str(limit))
   rows.append(row);print(json.dumps(row),flush=True)
 return rows
if __name__=='__main__':
 binary=sys.argv[1];label=sys.argv[2]
 rows=run(binary,label,chess.engine.Limit(depth=5))+run(binary,label,chess.engine.Limit(time=.8))
 (base/f'{label}-search.json').write_text(json.dumps(rows,indent=2)+'\n')
