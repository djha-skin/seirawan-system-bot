"""Paired realistic clock snapshots, three policies with identical v0.23 code."""
import sys,pathlib,json,hashlib,random,statistics as st,collections
import chess,chess.engine
R=pathlib.Path.cwd(); D=R/'microscope/two-clock'; A=R.parent/'seirawan-system-accuracy'
sys.path.insert(0,str(A/'scripts'))
from accuracy_spotcheck import make_board,clock_for
from pruning_ablation import play
from standing_regression import score,metrics
source=R.parent/'seirawan-system-v023-weak-area-opt/microscope/weak-areas-depth/fixtures.json'
allroots=json.loads(source.read_text())['fixtures']
tc=sys.argv[1];base,inc=(60000,1000) if tc=='bullet' else (300000,3000)
# Randomly split 72 unique games into complementary 36-root samples, with
# identical phase/color distribution and fixed three-way clock strata.
groups=collections.defaultdict(list)
for r in allroots:groups[(r['phase'],r['seirawan_color'])].append(r)
roots=[]
for (phase,color),rr in sorted(groups.items()):
    rr=sorted(rr,key=lambda r:hashlib.sha256(('v023-two-clock-split'+r['game_id']).encode()).digest())
    roots+=rr[::2] if tc=='bullet' else rr[1::2]
assert len(roots)==36
roots=sorted(roots,key=lambda r:hashlib.sha256(('v023-two-clock-orders'+r['game_id']).encode()).digest())
cases=[]
for i,r in enumerate(roots):
    b=make_board(r);w,bl,_=clock_for(b,base,inc);own=w if b.turn else bl;opp=bl if b.turn else w
    scenario=('ahead','equal','behind')[i%3]
    if scenario=='ahead':opp=max(500,own//4)
    elif scenario=='behind':own=max(500,opp//4)
    else:opp=own
    w,bl=(own,opp) if b.turn else (opp,own)
    cases.append({'fixture':r,'scenario':scenario,'wtime':w,'btime':bl,'own':own,'opponent':opp})
(D/f'{tc}-fixtures.json').write_text(json.dumps(cases,indent=2))
opts={'EvalMode':'seirawan','OwnBook':False,'Threads':1,'Hash':16,'MaxDepth':12,'Quiescence':True,'AdaptiveTime':True,'InitialTimeMs':base,'IncrementMs':inc,'LateMoveReductions':True,'AspirationWindows':True,'NullMovePruning':True,'FutilityPruning':False,'ReverseFutilityPruning':False}
policies=['legacy','current','surplus15']
rows=[]
with chess.engine.SimpleEngine.popen_uci('/usr/sbin/stockfish',timeout=60) as sf,(D/f'{tc}-results.jsonl').open('x') as out:
    sf.configure({'Threads':1,'Hash':32,'SyzygyPath':'','SyzygyProbeLimit':0})
    for i,c in enumerate(cases):
        r=c['fixture'];b=make_board(r);lim=chess.engine.Limit(white_clock=c['wtime']/1000,black_clock=c['btime']/1000,white_inc=inc/1000,black_inc=inc/1000)
        row={k:v for k,v in c.items() if k!='fixture'}|{'game_id':r['game_id'],'phase':r['phase'],'fen':r['fen']};order=policies[:];random.Random(r['game_id']).shuffle(order)
        for k in order:
            with chess.engine.SimpleEngine.popen_uci(str(D/'engine'),timeout=60) as e:
                e.configure(opts|{'ClockPolicy':k});row[k]=play(e,b,lim);row[k]['clock_safe']=row[k]['elapsed'] < c['own']/1000
        root=sf.analyse(b,chess.engine.Limit(nodes=100000),game=object());ref=root['pv'][0].uci();row['root']=score(root,b.turn);scores={}
        for m in sorted(set([ref]+[row[k]['move'] for k in policies])):
            scores[m]=score(sf.analyse(b,chess.engine.Limit(nodes=100000),game=object(),root_moves=[chess.Move.from_uci(m)]),b.turn)
        for k in policies:row[k]['metrics']=metrics(scores[ref],scores[row[k]['move']])
        row['ref']=ref;row['scores']=scores;rows.append(row);out.write(json.dumps(row)+'\n');out.flush()
        print(i+1,tc,row['scenario'],{k:(row[k]['depth'],round(row[k]['elapsed'],2),row[k]['san']) for k in policies},flush=True)
def summarize(rs):
    valid=[r for r in rs if abs(r['root']['cp'])<=250 and all(r[k]['metrics']['accuracy'] is not None for k in policies)]
    return {'n':len(rs),'meaningful':len(valid),'policies':{k:{'median_depth':st.median(r[k]['depth'] for r in rs),'mean_depth':st.mean(r[k]['depth'] for r in rs),'mean_seconds':st.mean(r[k]['elapsed'] for r in rs),'accuracy':st.mean(r[k]['metrics']['accuracy'] for r in valid) if valid else None,'cpl':st.mean(r[k]['metrics']['cp_loss'] for r in valid) if valid else None,'flag_risk':sum(not r[k]['clock_safe'] for r in rs)} for k in policies}}
summary={'all':summarize(rows),'scenarios':{s:summarize([r for r in rows if r['scenario']==s]) for s in ('ahead','equal','behind')}}
(D/f'{tc}-summary.json').write_text(json.dumps(summary,indent=2));print(json.dumps(summary),flush=True)
