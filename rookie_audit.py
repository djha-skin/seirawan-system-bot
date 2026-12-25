#!/usr/bin/env python3
"""Audit the 20 named, completed v0.10–v0.13 rated blitz games offline.

Usage: python rookie_audit.py fetch|scan|refine
Fetch uses only the explicit finished game IDs below, one request at a time.
Screen 12k nodes per best/played branch; refine candidates at 180k nodes.
Requires python-chess and Stockfish 18 (or set STOCKFISH path in environment).
"""
import chess,chess.pgn,chess.engine, pathlib,json,sys,time,os,urllib.request
base=pathlib.Path("results/rookie-audit")
groups={"0.10":"dHhjt0gd 9k4dHq3K","0.11":"nq4a4lT2 eS6slOqO 4dv0KLAL XoTboe8S BEGreQm8 6YHoncO2 1qpT1Z65 bnoZaO0t Ifgh1B85 87Tk1lti zq8UuFkX 7pOC9A4p INDIqwNx","0.12 adaptive":"jSuzwwTH","0.12 geometric":"AGYoVctV rLGoPNDj","0.13":"oHvpqE20 a4nUFMNT"}
def score(info,color): return info['score'].pov(color).score(mate_score=100000)
def pv_san(b,pv): 
 try:return b.variation_san(pv)
 except:return " ".join(m.uci() for m in pv)
def info_row(b,info,color):
 return dict(cp=score(info,color),mate=info['score'].pov(color).mate(),depth=info.get('depth'),pv=[m.uci() for m in info.get('pv',[])],san=pv_san(b,info.get('pv',[])))
def load(id):
 with (base/f"{id}.pgn").open() as p: g=chess.pgn.read_game(p)
 assert not g.errors and g.headers['Result'] in ('1-0','0-1','1/2-1/2') and g.headers['Event']=='rated blitz game'
 color=g.headers['White'].lower()=='seirawan-system-bot'
 assert g.headers['White' if color else 'Black'].lower()=='seirawan-system-bot'
 return g,color
def init():
 eng=chess.engine.SimpleEngine.popen_uci([os.environ.get('STOCKFISH','/usr/sbin/stockfish')])
 eng.configure({'Threads':1,'Hash':32})
 return eng
def scan():
 with init() as eng, (base/'screen.jsonl').open('w') as out:
  for version,ids in reversed(list(groups.items())):
   for id in ids.split():
    g,color=load(id)
    game=object();b=g.board(); rows=[]
    for node in g.mainline():
     move=node.move
     if b.turn==color:
      if b.legal_moves.count()>1:
       info=eng.analyse(b,chess.engine.Limit(nodes=12000),game=game)
       best=info_row(b,info,color)
       if info['pv'][0] == move:
        played=best
       else:
        forced=eng.analyse(b,chess.engine.Limit(nodes=12000),game=game,root_moves=[move])
        played=info_row(b,forced,color)
       num=f"{b.fullmove_number}{'.' if color else '...'}"
       r=dict(id=id,version=version,move=num+b.san(move),uci=move.uci(),fen=b.fen(),ply=b.ply(),color=color,best=best,played=played,loss=best['cp']-played['cp'])
       rows.append(r);out.write(json.dumps(r)+'\n');out.flush()
     b.push(move)
    print(version,id,len(rows),"candidates",sum(r['loss']>=120 and r['best']['cp']>-500 for r in rows),flush=True)
def refine():
 rows=[json.loads(x) for x in (base/'screen.jsonl').read_text().splitlines()]
 candidates=[r for r in rows if (r['loss']>=100 and r['best']['cp']>-550) or (r['id']=='oHvpqE20' and r['move']=='7...Na5')]
 with init() as eng,(base/'refined.jsonl').open('w') as out:
  for r in candidates:
   g,color=load(r['id']); b=g.board()
   for move in list(g.mainline_moves())[:r['ply']]: b.push(move)
   assert b.fen()==r['fen']
   game=object(); m=chess.Move.from_uci(r['uci'])
   info=eng.analyse(b,chess.engine.Limit(nodes=180000),game=game)
   best=info_row(b,info,color)
   forced=eng.analyse(b,chess.engine.Limit(nodes=180000),game=game,root_moves=[m]) if info['pv'][0]!=m else info
   played=info_row(b,forced,color)
   r.update(deepbest=best,deepplayed=played,deeploss=best['cp']-played['cp'])
   out.write(json.dumps(r)+'\n');out.flush()
   print(r['version'],r['id'],r['move'],best['cp'],played['cp'],r['deeploss'],played['san'],flush=True)
def fetch():
 base.mkdir(parents=True, exist_ok=True)
 for ids in groups.values():
  for id in ids.split():
   path=base/f"{id}.pgn"
   if not path.exists():
    req=urllib.request.Request(f"https://lichess.org/game/export/{id}?clocks=true&opening=true",
                               headers={"Accept":"application/x-chess-pgn"})
    with urllib.request.urlopen(req,timeout=30) as response:
     packet=response.read()
    path.write_bytes(packet)
    time.sleep(.5)
   load(id)  # Never analyse an unfinished/non-rated game.
if __name__=='__main__':
 if len(sys.argv)!=2 or sys.argv[1] not in ("fetch","scan","refine"):
  raise SystemExit("Usage: python rookie_audit.py fetch|scan|refine")
 {"fetch":fetch,"scan":scan,"refine":refine}[sys.argv[1]]()

