"""Freeze a separate tactical-motif validation suite before scores are known."""
import pathlib,json,hashlib,collections,sys
import chess,chess.pgn
R=pathlib.Path.cwd(); A=R.parent/'seirawan-system-accuracy'; S=R.parent/'scruffy-chess-long-selfplay/runs';D=R/'microscope'
sys.path.insert(0,str(A/'scripts'));from historical_corpus import phase
key=lambda fen:' '.join(fen.split()[:4])
used=set();seen=set()
for f in [A/'fixtures/fide-blitz-calibration-72.json',S/'hard-selfplay-24h/move-audit-2219/fixtures.json',S/'seirawan-static-microscope2/validation-fixtures.json',S/'seirawan-static-microscope3/validation-fixtures.json',S/'seirawan-force-availability-pilot/validation-fixtures.json',A/'fixtures/standing-152.json',A/'results/historical-corpus/historical-corpus-spot120.json',R.parent/'seirawan-system-weight-grid/fixtures/train.json',R.parent/'seirawan-system-weight-grid/fixtures/test.json',*(D/name for name in ['world-validation-144.json','world-holdout-144.json','rapid-validation-144.json'])]:
 for r in json.load(f.open())['fixtures']:used.add(r['game_id']);seen.add(key(r['fen']))
seed='v023-polgar-motif-mixed-holdout-20261229';srcs=[('blitz-open','wbli26.pgn'),('blitz-women','wbliw26.pgn'),('rapid-open','wrap26.pgn'),('rapid-women','wrapw26.pgn')]
quota=8;count=collections.Counter();selected=[];nprior=len(used)
def h(s):return hashlib.sha256(s.encode()).hexdigest()
for tag,fn in srcs:
 pool=[]
 with (D/'sources'/fn).open(encoding='utf-8-sig',errors='replace') as f:
  while (g:=chess.pgn.read_game(f)) is not None:
   if g.errors or g.headers.get('Result','*') not in ('1-0','0-1','1/2-1/2') or g.board().fen()!=chess.Board().fen():continue
   moves=list(g.mainline_moves());gid=h(' '.join(m.uci() for m in moves))
   if gid in used:continue
   b=g.board();prefix=[];best={}
   for m in moves:
    stage=phase(b);fen=b.fen();color='white' if b.turn else 'black';k=(tag,stage,color)
    if stage and not b.is_check() and key(fen) not in seen:
     rank=h(seed+gid+fen)
     if (k not in best or rank<best[k][0]) and b.legal_moves.count()>=5 and not b.can_claim_draw():
      best[k]=(rank,{'source':tag,'fen':fen,'game_id':gid,'moves_from_start':prefix.copy(),'phase':stage,'color':color,'actual':m.uci(),'headers':{k:g.headers.get(k,'') for k in ['Event','White','Black','Round','WhiteElo','BlackElo']}})
    b.push(m);prefix.append(m.uci())
   pool.extend(best.values())
 for rank,r in sorted(pool,key=lambda x:x[0]):
  k=(tag,r['phase'],r['color']);gid=r['game_id'];fenkey=key(r['fen'])
  if count[k]>=quota or gid in used or fenkey in seen:continue
  selected.append(r);count[k]+=1;used.add(gid);seen.add(fenkey)
 print(tag,len(selected),flush=True)
assert len(selected)==192,(len(selected),count)
manifest={'seed':seed,'sources':{tag:{'file':fn,'sha256':hashlib.sha256((D/'sources'/fn).read_bytes()).hexdigest()} for tag,fn in srcs},'excluded_prior_games':nprior,'quota':{str(k):v for k,v in count.items()},'fixtures':selected}
p=D/'mixed-holdout-192.json';p.write_text(json.dumps(manifest,indent=2)+'\n')
print('mixed-holdout-192',hashlib.sha256(p.read_bytes()).hexdigest(),flush=True)
