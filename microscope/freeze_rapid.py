"""Freeze independent one-root-per-game cohorts without observing scores."""
import pathlib,sys,hashlib,json,collections
import chess,chess.pgn
R=pathlib.Path.cwd(); A=R.parent/'seirawan-system-accuracy'; S=R.parent/'scruffy-chess-long-selfplay/runs'
sys.path.insert(0,str(A/'scripts'));from historical_corpus import phase
D=R/'microscope';used=set();keys=set()
def key(fen):return ' '.join(fen.split()[:4])
prior=[A/'fixtures/fide-blitz-calibration-72.json',S/'hard-selfplay-24h/move-audit-2219/fixtures.json', S/'seirawan-static-microscope2/validation-fixtures.json',S/'seirawan-static-microscope3/validation-fixtures.json', S/'seirawan-force-availability-pilot/validation-fixtures.json',A/'fixtures/standing-152.json', A/'results/historical-corpus/historical-corpus-spot120.json',R.parent/'seirawan-system-weight-grid/fixtures/train.json',R.parent/'seirawan-system-weight-grid/fixtures/test.json']
for f in prior:
 for r in json.loads(f.read_text())['fixtures']:
  used.add(r['game_id']);keys.add(key(r['fen']))
def pool(src,tag):
 rows=[]
 with src.open(encoding='utf-8-sig',errors='replace') as f:
  while (g:=chess.pgn.read_game(f)) is not None:
   if g.errors or g.headers.get('Result','*') not in ('1-0','0-1','1/2-1/2') or g.board().fen()!=chess.Board().fen():continue
   moves=list(g.mainline_moves()); gid=hashlib.sha256(' '.join(m.uci() for m in moves).encode()).hexdigest()
   if gid in used:continue
   b=g.board();prefix=[]
   for m in moves:
    stage=phase(b);k=key(b.fen())
    if stage and not b.is_check() and b.legal_moves.count()>=5 and not b.can_claim_draw() and k not in keys:
     rows.append({'source':tag,'fen':b.fen(),'game_id':gid,'moves_from_start':prefix.copy(),'phase':stage,'color':'white' if b.turn else 'black','actual':m.uci(),'headers':{k:g.headers.get(k,'') for k in ['Event','White','Black','Round','WhiteElo','BlackElo']}})
    b.push(m);prefix.append(m.uci())
 return rows
def select(name,srcs,quota):
 seed='v023-microscope-20261229-'+name;count=collections.Counter();rows=[];excluded=len(used)
 for tag,src in srcs:
  candidates=pool(src,tag)
  for r in sorted(candidates,key=lambda r:hashlib.sha256((seed+r['game_id']+r['fen']).encode()).digest()):
   k=(tag,r['phase'],r['color']);gid=r['game_id'];f=key(r['fen'])
   if count[k]>=quota or gid in used or f in keys:continue
   rows.append(r);count[k]+=1;used.add(gid);keys.add(f)
 assert len(rows)==len(srcs)*6*quota,(name,len(rows),count)
 x={'seed':seed,'sources':{tag:{'file':src.name,'sha256':hashlib.sha256(src.read_bytes()).hexdigest()} for tag,src in srcs},'excluded_prior_games':excluded,'quota':{str(k):v for k,v in count.items()},'fixtures':rows}
 dst=D/(name+'.json');dst.write_text(json.dumps(x,indent=2)+'\n');print(name,len(rows),'sha',hashlib.sha256(dst.read_bytes()).hexdigest(),flush=True)
for name in ['world-validation-144','world-holdout-144']:
 for r in json.loads((D/(name+'.json')).read_text())['fixtures']:
  used.add(r['game_id']);keys.add(key(r['fen']))
w=[('rapid-open',D/'sources/wrap26.pgn'),('rapid-women',D/'sources/wrapw26.pgn')]
select('rapid-validation-144',w,12)
