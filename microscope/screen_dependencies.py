import pathlib,json,sys,statistics as st,collections
import chess,chess.engine
from defender_dependencies import dependencies
R=pathlib.Path.cwd();A=R.parent/'seirawan-system-accuracy';sys.path.insert(0,str(A/'scripts'));from standing_regression import score,metrics
D=R/'microscope';data=[]
def lines(f):return list(map(json.loads, (D/f).read_text().splitlines()))
for f,base in [('development-results.jsonl','xray_75'),('world-validation-144-results.jsonl','xray_75'),('world-holdout-144-results.jsonl','xray75'),('rapid-validation-144-results.jsonl','xray75')]:
 for r in lines(f):
  if 'root_score'in r and abs(r['root_score']['cp'])>250:continue
  if not r['metrics'][base]['accuracy'] is not None:continue
  data.append(dict(id=r.get('id',r.get('game_id')),group=r.get('group',f),fen=r['fen'],reference=r['reference'],values=r['values'],xray=r['xray'],base=r['picks'][base],baseline=r['metrics'][base],scores=r['scores']))
assert len({r['id'] for r in data})==len(data)
out=D/'defender-development.jsonl';keys=['base','overload','removal','relative_pin','combined','combined_75']
done={r['id'] for r in map(json.loads,out.read_text().splitlines())} if out.exists() else set()
with chess.engine.SimpleEngine.popen_uci('/usr/sbin/stockfish',timeout=60) as sf,out.open('a') as f:
 sf.configure({'Threads':1,'Hash':32,'SyzygyPath':'','SyzygyProbeLimit':0})
 for i,r in enumerate(data):
  if r['id'] in done:continue
  b=chess.Board(r['fen']);fs={};vals=r['values'];pen={k:{} for k in keys}
  for m in b.legal_moves:
   u=m.uci();b.push(m);fs[u]=dependencies(b);b.pop();dep=fs[u];x=r['xray'][u]*.75
   pen['base'][u]=x
   for k in ['overload','removal','relative_pin']:pen[k][u]=max(x,.5*dep[k])
   mx=max(dep[k] for k in ['overload','removal','relative_pin'])
   pen['combined'][u]=max(x,.5*mx);pen['combined_75'][u]=max(x,.75*mx)
  picks={k:max(sorted(vals),key=lambda m:vals[m]-pen[k][m]) for k in keys};assert picks['base']==r['base'],(r['id'],picks['base'],r['base'])
  scores=dict(r['scores']);ref=r['reference']
  for m in sorted(set(picks.values())|{ref}):
   if m not in scores:scores[m]=score(sf.analyse(b,chess.engine.Limit(nodes=100000),game=object(),root_moves=[chess.Move.from_uci(m)]),b.turn)
  met={k:metrics(scores[ref],scores[m]) for k,m in picks.items()};met['base']=r['baseline']
  res={k:r[k] for k in ['id','group','fen','reference','values','xray']};res.update(picks=picks,metrics=met,scores=scores,features=fs)
  f.write(json.dumps(res)+'\n');f.flush()
  if i%25==0:print(i+1,len(data),flush=True)
rs=list(map(json.loads,out.read_text().splitlines()));summary={}
for group in sorted({r['group'] for r in rs}|{'all'}):
 sub=[r for r in rs if (group=='all' or r['group']==group) and all(r['metrics'][k]['accuracy'] is not None for k in keys)]
 if not sub:continue
 summary[group]={'n':len(sub),'variants':{k:{'acc':st.mean(r['metrics'][k]['accuracy'] for r in sub),'cpl':st.mean(r['metrics'][k]['cp_loss'] for r in sub),'large':sum(r['metrics'][k]['cp_loss']>=100 for r in sub),'better':sum(r['metrics'][k]['accuracy']>r['metrics']['base']['accuracy']+1e-9 for r in sub),'worse':sum(r['metrics'][k]['accuracy']+1e-9<r['metrics']['base']['accuracy'] for r in sub),'changed':sum(r['picks'][k]!=r['picks']['base'] for r in sub)} for k in keys}}
(D/'defender-development-summary.json').write_text(json.dumps(summary,indent=2)+'\n');print(json.dumps(summary['all'],indent=2),flush=True)
