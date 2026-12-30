"""Fixed-depth whole-engine CPU workload using previously frozen standing roots."""
import pathlib,sys,json,hashlib,collections,time
import chess,chess.engine
R=pathlib.Path.cwd(); A=R.parent/'seirawan-system-accuracy'
sys.path.insert(0,str(A/'scripts'))
from accuracy_spotcheck import make_board
D=R/'microscope/profile-native'
manifest=D/'fixtures.json'
if not manifest.exists():
 roots=json.loads((R/'microscope/depth-opt/fixtures.json').read_text())['fixtures'];groups=collections.defaultdict(list)
 for r in roots:groups[r['phase']].append(r)
 chosen=[]
 for stage,rs in sorted(groups.items()):
  chosen += sorted(rs,key=lambda r:hashlib.sha256(('v023-native-profile'+r['game_id']).encode()).digest())[:8]
 assert len(chosen)==24
 manifest.write_text(json.dumps({'seed':'v023-native-profile','fixtures':chosen},indent=2)+'\n')
roots=json.loads(manifest.read_text())['fixtures']
path=sys.argv[1];depth=int(sys.argv[2]) if len(sys.argv)>2 else 8
opts={'EvalMode':'seirawan','OwnBook':False,'Threads':1,'Hash':16,'MaxDepth':12,'Quiescence':True,'AdaptiveTime':True,'LateMoveReductions':True,'AspirationWindows':True,'NullMovePruning':True,'FutilityPruning':False,'ReverseFutilityPruning':False}
with chess.engine.SimpleEngine.popen_uci(path,timeout=120) as e:
 e.configure({k:v for k,v in opts.items() if k in e.options})
 print('pid',e.transport.get_pid(),flush=True)
 for i,r in enumerate(roots):
  b=make_board(r);start=time.monotonic();info=e.analyse(b,chess.engine.Limit(depth=depth),game=object());d={'id':r['game_id'],'phase':r['phase'],'depth':info['depth'],'score':info['score'].pov(b.turn).score(mate_score=100000),'move':info['pv'][0].uci(),'pv':[m.uci() for m in info['pv']],'nodes':info['nodes'],'seconds':time.monotonic()-start};print(json.dumps(d),flush=True)
