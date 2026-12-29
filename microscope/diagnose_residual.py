import pathlib,json,sys,collections as co
import chess,chess.engine
from force_ledger import xray_exchange, xray_gain, V
R=pathlib.Path.cwd(); rs=list(map(json.loads,(R/'microscope/development-results.jsonl').read_text().splitlines()))
def attacks(b,color):
 return {chess.square_name(s):[chess.square_name(x) for x in b.attackers(color,s)] for s,v in b.piece_map().items() if v.color!=color and v.piece_type!=chess.KING}
out=R/'microscope/residual-xray75.jsonl'
with chess.engine.SimpleEngine.popen_uci('/usr/sbin/stockfish',timeout=60) as sf,out.open('w') as f:
 sf.configure({'Threads':1,'Hash':32,'SyzygyPath':'','SyzygyProbeLimit':0})
 for r in rs:
  k='xray_75';met=r['metrics'][k]
  if met['cp_loss'] is None or met['cp_loss']<100:continue
  b=chess.Board(r['fen']);m=chess.Move.from_uci(r['picks'][k]);ref=chess.Move.from_uci(r['reference'])
  row=dict(id=r['id'],group=r['group'],phase=r['phase'],cpl=met['cp_loss'],fen=r['fen'],chosen=m.uci(),chosen_san=b.san(m),reference_san=b.san(ref),chosen_capture=b.is_capture(m),chosen_check=b.gives_check(m))
  b.push(m);row['gain']=xray_gain(b);row['passed_7th']=[chess.square_name(s) for s in b.pieces(chess.PAWN,b.turn) if chess.square_rank(s)==(6 if b.turn else 1)]
  if b.is_game_over():continue
  info=sf.analyse(b,chess.engine.Limit(nodes=100000),game=object());pv=info['pv'];reply=pv[0];row.update(reply=reply.uci(),reply_san=b.san(reply),reply_capture=b.is_capture(reply),reply_check=b.gives_check(reply),reply_promotion=bool(reply.promotion),reply_takes_moved=b.is_capture(reply) and reply.to_square==m.to_square,reply_ledger=xray_exchange(b,reply.to_square) if b.is_capture(reply) else None,pv=b.variation_san(pv[:8]),child_fen=b.fen())
  before=attacks(b,b.turn);side=b.turn;b.push(reply);after=attacks(b,side);row['new_attacks']={t:a for t,a in after.items() if a and not before.get(t)};f.write(json.dumps(row)+'\n');f.flush()
rs=list(map(json.loads,out.read_text().splitlines()))
print('residual',len(rs),'captures',sum(r['reply_capture'] for r in rs),'check',sum(r['reply_check'] for r in rs),'takes_moved',sum(r['reply_takes_moved'] for r in rs),'g0',sum(r['gain']==0 for r in rs),'promotions',sum(r['reply_promotion'] for r in rs),flush=True)
for r in sorted(rs,key=lambda r:r['cpl'],reverse=True):print(r['id'][:8],r['phase'],r['cpl'],r['chosen_san'],'vs',r['reference_san'],'reply',r['reply_san'],'ledger',r['gain'],r['reply_ledger'],'PV',r['pv'],flush=True)
