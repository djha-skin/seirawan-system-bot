import pathlib,json,sys,statistics as st
import chess,chess.engine
from latent_threats import features
R=pathlib.Path.cwd(); A=R.parent/'seirawan-system-accuracy';sys.path.insert(0,str(A/'scripts'));from standing_regression import score,metrics
D=R/'microscope';data=list(map(json.loads,(D/'development-results.jsonl').read_text().splitlines()));out=D/'latent-development.jsonl'
keys=['xray75','promotion','fork_np','fork_all','pawn_time','trapped','combined']
done={r['id'] for r in map(json.loads,out.read_text().splitlines())} if out.exists() else set()
def threat_penalty(feature,xray,kind):
 x=xray*.75;f=feature
 options={'xray75':x,'promotion':max(x,.75*f['promotion']),'fork_np':max(x,.375*f['fork_np']),'fork_all':max(x,.375*f['fork_all']),'pawn_time':max(x,.10*f['pawn_time']),'trapped':max(x,.375*f['trapped']),'combined':max(x,.75*f['promotion'],.375*f['fork_all'],.10*f['pawn_time'],.375*f['trapped'])}
 return options[kind]
with chess.engine.SimpleEngine.popen_uci('/usr/sbin/stockfish',timeout=60) as sf,out.open('a') as f:
 sf.configure({'Threads':1,'Hash':32,'SyzygyPath':'','SyzygyProbeLimit':0})
 for i,r in enumerate(data):
  if r['id'] in done:continue
  b=chess.Board(r['fen']);vals=r['values'];fs={}
  for m in b.legal_moves:
   b.push(m);fs[m.uci()]=features(b);b.pop()
  picks={k:max(sorted(vals),key=lambda m:vals[m]-threat_penalty(fs[m],r['xray'][m],k)) for k in keys}
  assert picks['xray75']==r['picks']['xray_75']
  scores=dict(r['scores']);ref=r['reference']
  for m in sorted(set(picks.values())|{ref}):
   if m not in scores:scores[m]=score(sf.analyse(b,chess.engine.Limit(nodes=100000),game=object(),root_moves=[chess.Move.from_uci(m)]),b.turn)
  met={k:metrics(scores[ref],scores[m]) for k,m in picks.items()}
  met['xray75']=r['metrics']['xray_75']
  res={k:r[k] for k in ['id','group','phase','fen','reference','values','xray']};res.update(picks=picks,metrics=met,scores=scores,features=fs)
  f.write(json.dumps(res)+'\n');f.flush()
  if i%10==0:print(i+1,len(data),flush=True)
rs=list(map(json.loads,out.read_text().splitlines()));summary={}
for group in ['human55','seirawan98','external64','external49','all']:
 sub=[r for r in rs if (group=='all' or r['group']==group) and all(r['metrics'][k]['accuracy'] is not None for k in keys)]
 summary[group]={'n':len(sub),'variants':{k:{'acc':st.mean(r['metrics'][k]['accuracy'] for r in sub),'cpl':st.mean(r['metrics'][k]['cp_loss'] for r in sub),'large':sum(r['metrics'][k]['cp_loss']>=100 for r in sub),'better':sum(r['metrics'][k]['accuracy']>r['metrics']['xray75']['accuracy']+1e-9 for r in sub),'worse':sum(r['metrics'][k]['accuracy']+1e-9<r['metrics']['xray75']['accuracy'] for r in sub),'changed':sum(r['picks'][k]!=r['picks']['xray75'] for r in sub)} for k in keys}}
(D/'latent-development-summary.json').write_text(json.dumps(summary,indent=2)+'\n');print(json.dumps(summary['all'],indent=2),flush=True)
