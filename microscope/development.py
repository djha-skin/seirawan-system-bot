import pathlib,json,sys,statistics as st,collections,random,hashlib
import chess,chess.engine
from force_ledger import xray_gain
R=pathlib.Path.cwd(); A=R.parent/'seirawan-system-accuracy'; S=R.parent/'scruffy-chess-long-selfplay/runs'
sys.path[:0]=[str(A/'scripts'),str(S/'seirawan-static-microscope3'),str(S/'seirawan-static-microscope2')]
from standing_regression import score,metrics
from local_concentration import gain as lg
from check_exposure import revised_gain
def rows(p):return list(map(json.loads,pathlib.Path(p).read_text().splitlines()))
p=S/'seirawan-force-availability-pilot';c=S/'seirawan-static-microscope2';d=S/'seirawan-static-microscope3'
h={r['id']:r for r in rows(p/'development-results.jsonl')}; y={r['game_id']:r for r in rows(p/'validation-results.jsonl')}; s={r['game_id']:r for r in rows(S/'sf11-zero-reply-audit/results.jsonl')}; local={r['id']:r for r in rows(d/'development.jsonl')}; data=[]
for r in rows(c/'check-development.jsonl'):
 q=(h if r['group']=='human55' else y)[r['id']]; is_h=r['group']=='human55'; data.append(dict(group=r['group'],id=r['id'],fen=q['fen'],phase=r['phase'],reference=r['ref'],old=r['candidate'],local=local[r['id']]['candidate'],base_metrics=r['candidate_metrics'],local_metrics=local[r['id']]['candidate_metrics'],values=q['values'] if is_h else q['vals'],scores=s[r['id']]['scores'] if is_h else q['scores'],checked_gain=None,local_gain=local[r['id']]['gain']))
for stage,path in [('external64',c/'validation-results.jsonl'),('external49',d/'validation-results.jsonl')]:
 for r in rows(path):
  oldkey='candidate' if stage=='external64' else 'old'
  if abs(r['root_score']['cp'])>250 or any(r['metrics_'+k]['accuracy'] is None for k in ['base','old','candidate']):continue
  lr=local.get(r['game_id']) if stage=='external64' else None
  data.append(dict(group=stage,id=r['game_id'],fen=r['fen'],phase=r['phase'],reference=r['reference'],old=r[oldkey],local=lr['candidate'] if lr else r['candidate'],base_metrics=r['metrics_'+oldkey],local_metrics=lr['candidate_metrics'] if lr else r['metrics_candidate'],values=r['vals'],scores=r['scores'],checked_gain=r['checked_gain'],local_gain=lr['gain'] if lr else r['local_gain']))
assert len(data)==266,len(data)
variants=['v022','fixed_half','fixed_75','fixed_full','xray_half','xray_75','xray_full','xray_nopromo_half','simple_75','simple_full']
def pick(vals,gain,w):return max(sorted(vals),key=lambda m:vals[m]-w*gain[m])
def done_path():return R/'microscope/development-results.jsonl'
done={r['id'] for r in rows(done_path())} if done_path().exists() else set()
with chess.engine.SimpleEngine.popen_uci('/usr/sbin/stockfish',timeout=60) as sf,done_path().open('a') as f:
 sf.configure({'Threads':1,'Hash':32,'SyzygyPath':'','SyzygyProbeLimit':0})
 for i,r in enumerate(data):
  if r['id'] in done:continue
  b=chess.Board(r['fen']); vals=r['values']; simple={};fixed=r['local_gain']; xr={};xn={}
  for m in b.legal_moves:
   b.push(m);u=m.uci();simple[u]=revised_gain(b);xr[u]=xray_gain(b);xn[u]=xray_gain(b,False);b.pop()
  if r['checked_gain'] is not None: assert simple==r['checked_gain'],r['id']
  assert pick(vals,simple,.5)==r['old'],(r['id'],pick(vals,simple,.5),r['old'])
  assert pick(vals,fixed,.5)==r['local'],(r['id'],pick(vals,fixed,.5),r['local'])
  picks=dict(v022=r['old'],fixed_half=r['local'],fixed_75=pick(vals,fixed,.75),fixed_full=pick(vals,fixed,1),xray_half=pick(vals,xr,.5),xray_75=pick(vals,xr,.75),xray_full=pick(vals,xr,1),xray_nopromo_half=pick(vals,xn,.5),simple_75=pick(vals,simple,.75),simple_full=pick(vals,simple,1))
  scores=dict(r['scores']);ref=r['reference']
  for m in sorted(set(picks.values())|{ref}):
   if m not in scores:scores[m]=score(sf.analyse(b,chess.engine.Limit(nodes=100000),game=object(),root_moves=[chess.Move.from_uci(m)]),b.turn)
  met={k:metrics(scores[ref],scores[m]) for k,m in picks.items()}
  # Retain exact prior scores for baseline/fixed, same reference policy.
  met['v022']=r['base_metrics'];met['fixed_half']=r['local_metrics']
  result={k:r[k] for k in ['group','id','phase','fen','reference','values']};result.update(picks=picks,metrics=met,scores=scores,simple=simple,fixed=fixed,xray=xr,xray_nopromo=xn)
  f.write(json.dumps(result)+'\n');f.flush()
  if i%10==0:print(i+1,len(data),flush=True)
rs=rows(done_path());summary={}
for group in ['human55','seirawan98','external64','external49','all']:
 sub=[r for r in rs if (group=='all' or r['group']==group) and all(r['metrics'][k]['accuracy'] is not None for k in variants)]
 summary[group]={'n':len(sub),'variants':{k:{'acc':st.mean(r['metrics'][k]['accuracy'] for r in sub),'cpl':st.mean(r['metrics'][k]['cp_loss'] for r in sub),'large':sum(r['metrics'][k]['cp_loss']>=100 for r in sub),'changed':sum(r['picks'][k]!=r['picks']['v022'] for r in sub)} for k in variants}}
(R/'microscope/development-summary.json').write_text(json.dumps(summary,indent=2)+'\n');print(json.dumps(summary['all'],indent=2))
