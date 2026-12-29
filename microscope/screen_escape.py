import pathlib,json,sys,statistics as st
import chess,chess.engine
from force_ledger import king_escape_capture
R=pathlib.Path.cwd();A=R.parent/'seirawan-system-accuracy';sys.path.insert(0,str(A/'scripts'));from standing_regression import score,metrics
D=R/'microscope';data=list(map(json.loads,(D/'development-results.jsonl').read_text().splitlines()));lat={r['id']:r for r in map(json.loads,(D/'latent-development.jsonl').read_text().splitlines())};out=D/'escape-development.jsonl'
keys=['v022','v022_escape','xray75','xray_escape','forktrap','xray_escape_forktrap']
with chess.engine.SimpleEngine.popen_uci('/usr/sbin/stockfish',timeout=60) as sf,out.open('w') as f:
 sf.configure({'Threads':1,'Hash':32,'SyzygyPath':'','SyzygyProbeLimit':0})
 for i,r in enumerate(data):
  b=chess.Board(r['fen']);vals=r['values'];esc={};fs=lat[r['id']]['features']
  for m in b.legal_moves:
   b.push(m);esc[m.uci()]=king_escape_capture(b);b.pop()
  penalties={k:{} for k in keys}
  for m,v in vals.items():
   x=r['xray'][m]*.75; ftr=fs[m]; time=max(.375*ftr['fork_all'],.375*ftr['trapped'])
   penalties['v022'][m]=r['simple'][m]*.5;penalties['v022_escape'][m]=max(r['simple'][m],esc[m])*.5
   penalties['xray75'][m]=x;penalties['xray_escape'][m]=max(r['xray'][m],esc[m])*.75
   penalties['forktrap'][m]=max(x,time);penalties['xray_escape_forktrap'][m]=max(penalties['xray_escape'][m],time)
  picks={k:max(sorted(vals),key=lambda m:vals[m]-penalties[k][m]) for k in keys}
  assert picks['v022']==r['picks']['v022'] and picks['xray75']==r['picks']['xray_75']
  scores=dict(lat[r['id']]['scores']);ref=r['reference']
  for m in sorted(set(picks.values())|{ref}):
   if m not in scores:scores[m]=score(sf.analyse(b,chess.engine.Limit(nodes=100000),game=object(),root_moves=[chess.Move.from_uci(m)]),b.turn)
  met={k:metrics(scores[ref],scores[m]) for k,m in picks.items()}
  met['v022']=r['metrics']['v022'];met['xray75']=r['metrics']['xray_75']
  result={k:r[k] for k in ['id','group','phase','fen','reference']};result.update(picks=picks,metrics=met,scores=scores,esc=esc)
  f.write(json.dumps(result)+'\n');f.flush()
rs=list(map(json.loads,out.read_text().splitlines()));valid=[r for r in rs if all(r['metrics'][k]['accuracy'] is not None for k in keys)]
summary={k:{'accuracy':st.mean(r['metrics'][k]['accuracy'] for r in valid),'cpl':st.mean(r['metrics'][k]['cp_loss'] for r in valid),'large':sum(r['metrics'][k]['cp_loss']>=100 for r in valid),'changed_from_xray':sum(r['picks'][k]!=r['picks']['xray75'] for r in valid)} for k in keys}
(D/'escape-development-summary.json').write_text(json.dumps({'n':len(valid),'metrics':summary},indent=2)+'\n');print(json.dumps(summary,indent=2))
