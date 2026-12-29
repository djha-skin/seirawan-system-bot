"""Frozen third-rule comparison on distinct World Blitz games. Candidate uses
the actual v0.22 static UCI eval, plus only the transparent Force delta."""
import pathlib,sys,json,statistics as st,collections,random,hashlib,re,subprocess,math
import chess,chess.engine
from force_ledger import xray_gain,king_escape_capture
from latent_threats_protected import features
from defender_dependencies import dependencies
from discovered_geometry import features as discoveries
R=pathlib.Path.cwd(); A=R.parent/'seirawan-system-accuracy'; S=R.parent/'scruffy-chess-long-selfplay/runs'
sys.path[:0]=[str(A/'scripts'),str(S/'seirawan-static-microscope3'),str(S/'seirawan-static-microscope2')]
from standing_regression import score,metrics
from live_loss_audit import board_of
from local_concentration import gain as lg
from check_exposure import revised_gain
D=R/'microscope'; name=sys.argv[1] if len(sys.argv)>1 else 'mixed-holdout-192'; manifest=D/(name+'.json'); selected=json.loads(manifest.read_text())['fixtures']
assert len(selected)==192 and len({r['game_id'] for r in selected})==192
binary=R.parent/'seirawan-system-release-v022/target/release/seirawan-system'
assert hashlib.sha256(binary.read_bytes()).hexdigest()=='66e5a071b2e0c40d91a8cd4fd1a9f31866ffab4bdaf26301e7826b80401aa561'
p=subprocess.Popen([str(binary)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
def ev(b):
 p.stdin.write('position fen '+b.fen()+'\neval\n');p.stdin.flush();line=p.stdout.readline()
 try:
  assert 'pov='+('white' if b.turn else 'black') in line,line
  return -int(re.search(r'total=(-?\d+)',line)[1])
 except Exception:raise RuntimeError(line)
def pick(vals,g,w):return max(sorted(vals),key=lambda m:vals[m]-w*g[m])
out=D/(name+'-results.jsonl')
done={r['game_id'] for r in map(json.loads,out.read_text().splitlines())} if out.exists() else set()
keys=['v022','xray75','forktrap_protected','cage','protected_combined','defender75','discovery','motifs_all']
try:
 with chess.engine.SimpleEngine.popen_uci('/usr/sbin/stockfish',timeout=60) as sf,out.open('a') as f:
  sf.configure({'Threads':1,'Hash':32,'SyzygyPath':'','SyzygyProbeLimit':0})
  for i,r in enumerate(selected):
   if r['game_id'] in done:continue
   b=board_of(r); root=sf.analyse(b,chess.engine.Limit(nodes=100000),game=object());reference=root['pv'][0].uci();root_score=score(root,b.turn)
   vals={};simple={};xr={};actual={};esc={};fs={}
   for m in sorted(b.legal_moves,key=lambda m:m.uci()):
    u=m.uci();b.push(m)
    try:
     if b.is_checkmate():v=1000000;g=xg=e=0
     elif b.is_game_over():v=0;g=xg=e=0
     else:v=ev(b);g=revised_gain(b);xg=xray_gain(b);e=king_escape_capture(b)
     actual[u]=v;vals[u]=v+g/2;simple[u]=g;xr[u]=xg;esc[u]=e;fs[u]={**features(b),**{k:v for k,v in dependencies(b).items() if k!="examples"},**{k:v for k,v in discoveries(b).items() if k!="examples"}}
    finally:b.pop()
   penalties={k:{} for k in keys}
   for m,v in vals.items():
    x=xr[m]*.75; ftr=fs[m]; fork=.375*ftr['fork_all']; trap=.375*ftr['trapped']
    penalties['v022'][m]=simple[m]*.5
    penalties['xray75'][m]=x
    penalties['forktrap_protected'][m]=max(x,fork,trap)
    penalties['cage'][m]=max(x,ftr['cage'])
    penalties['protected_combined'][m]=max(x,fork,trap,ftr['cage'])
    guard=.75*max(ftr['overload'],ftr['removal'],ftr['relative_pin'])
    disc=.375*ftr['discovery']
    penalties['defender75'][m]=max(x,guard)
    penalties['discovery'][m]=max(x,disc)
    penalties['motifs_all'][m]=max(x,fork,trap,ftr['cage'],guard,disc)
   picks={k:max(sorted(vals),key=lambda m:vals[m]-penalties[k][m]) for k in keys}
   assert picks['v022']==max(sorted(actual),key=actual.get)
   scores={m:score(sf.analyse(b,chess.engine.Limit(nodes=100000),game=object(),root_moves=[chess.Move.from_uci(m)]),b.turn) for m in sorted(set(picks.values())|{reference})}
   result={k:r[k] for k in ['game_id','fen','phase','color','source','headers']};result.update(reference=reference,root_score=root_score,picks=picks,metrics={k:metrics(scores[reference],scores[m]) for k,m in picks.items()},actual=actual,values=vals,simple=simple,xray=xr,escape=esc,features=fs,scores=scores)
   f.write(json.dumps(result)+'\n');f.flush()
   if i%10==0:print(i+1,len(selected),flush=True)
finally:p.stdin.write('quit\n');p.stdin.flush();p.wait()
rs=list(map(json.loads,out.read_text().splitlines()))
valid=[r for r in rs if abs(r['root_score']['cp'])<=250 and all(r['metrics'][k]['accuracy'] is not None for k in keys)]
def summarize(z):
 return {k:{'accuracy':st.mean(r['metrics'][k]['accuracy'] for r in z),'cpl':st.mean(r['metrics'][k]['cp_loss'] for r in z),'large':sum(r['metrics'][k]['cp_loss']>=100 for r in z),'exact':sum(r['picks'][k]==r['reference'] for r in z),'better':sum(r['metrics'][k]['accuracy']>r['metrics']['v022']['accuracy']+1e-9 for r in z),'worse':sum(r['metrics'][k]['accuracy']+1e-9<r['metrics']['v022']['accuracy'] for r in z),'same':sum(abs(r['metrics'][k]['accuracy']-r['metrics']['v022']['accuracy'])<1e-9 for r in z)} for k in keys}
rng=random.Random(291230); cis={}
for k in keys:
 d=[r['metrics'][k]['accuracy']-r['metrics']['xray75']['accuracy'] for r in valid];z=sorted(st.mean(rng.choices(d,k=len(d))) for i in range(5000));cis[k]=[z[125],z[4875]]
summary={'count':len(rs),'meaningful':len(valid),'all':summarize(valid),'source':{s:{'n':len([r for r in valid if r['source']==s]),'metrics':summarize([r for r in valid if r['source']==s])} for s in sorted({r['source'] for r in valid})},'phase':{s:{'n':len([r for r in valid if r['phase']==s]),'metrics':summarize([r for r in valid if r['phase']==s])} for s in sorted({r['phase'] for r in valid})},'mate_transitions':{k:sum(r['metrics'][k]['mate_transition'] for r in rs) for k in keys},'delta_vs_xray75_ci95':cis,'fixture_sha256':hashlib.sha256(manifest.read_bytes()).hexdigest()}
(D/(name+'-summary.json')).write_text(json.dumps(summary,indent=2)+'\n');print(json.dumps(summary['all'],indent=2),flush=True)
