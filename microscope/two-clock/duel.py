"""Bounded, exact-binary, color-swapped actual-clock games; separate clock-only and joint gate."""
import json,sys,pathlib,hashlib,time,os,statistics as st,collections
import chess,chess.engine
R=pathlib.Path.cwd();D=R/'microscope/two-clock'; A=R.parent/'seirawan-system-accuracy'
mode=sys.argv[1];assert mode in ('clock','clock2','release')
manifest_path=D/f'{mode}-openings.json'
def sha(p):return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()
def atomic(p,data):
    q=p.with_suffix('.tmp');q.write_text(json.dumps(data,indent=2)+'\n');os.replace(q,p)
def collect(x,ids,boards):
    if isinstance(x,dict):
        if x.get('game_id'):ids.add(x['game_id'])
        if x.get('fen'):boards.add(x['fen'].split()[0])
        for v in x.values():collect(v,ids,boards)
    elif isinstance(x,list):
        for v in x:collect(v,ids,boards)
if sys.argv[2]=='freeze':
    assert len(sys.argv)==7
    base,cand=map(str,map(pathlib.Path,sys.argv[3:5]));policy=sys.argv[5];n=int(sys.argv[6])
    source=A/'results/historical-corpus/historical-corpus-development.json';d=json.loads(source.read_text());assert d['split']=='development'
    ids=set();boards=set();ecos=set()
    F=R.parent/'seirawan-system-factorial-combo/factorial-results'
    files=[A/'fixtures/standing-152.json',A/'results/historical-corpus/historical-corpus-spot120.json',R.parent/'seirawan-system-weight-grid/fixtures/train.json',R.parent/'seirawan-system-weight-grid/fixtures/test.json',A/'fixtures/static-force-availability/validation-fixtures.json',R.parent/'seirawan-system-release-v022/release-profiles/duel/openings.json',*F.glob('*duel-openings.json'),*R.glob('microscope/*holdout*.json'),*R.glob('microscope/*validation*.json')]
    if mode in ('clock2','release'):files.append(D/'clock-openings.json')
    if mode=='release':files.append(D/'clock2-openings.json')
    for f in files:
        if f.exists():collect(json.loads(f.read_text()),ids,boards)
    pairs=[];seed='v023-two-clock-'+mode+'-20261229'
    for r in sorted(d['fixtures'],key=lambda r:hashlib.sha256((seed+r['game_id']).encode()).digest()):
        gid=r['game_id'];eco=r['headers'].get('ECO','')
        if gid in ids or not eco or eco in ecos or len(r['moves_from_start'])<12:continue
        prefix=r['moves_from_start'][:12];b=chess.Board()
        for m in prefix:b.push_uci(m)
        if b.board_fen() in boards or b.is_game_over():continue
        # Clock-only pairs deliberately vary starting clocks; both policies swap sides.
        # Joint release gate starts at equal 1+1, comparable to previous release.
        wtime,btime=(60.,60.) if mode=='release' or len(pairs)%3==0 else (60.,15.) if len(pairs)%3==1 else (15.,60.)
        pairs.append({'game_id':gid,'eco':eco,'prefix':prefix,'fen':b.fen(),'wtime':wtime,'btime':btime})
        ids.add(gid);boards.add(b.board_fen());ecos.add(eco)
        if len(pairs)==n:break
    assert len(pairs)==n
    manifest={'seed':seed,'pairs':pairs,'binaries':{'base':base,'candidate':cand},'hashes':{'base':sha(base),'candidate':sha(cand)},'policy':policy,'deadline':time.time()+5400,'started':time.time()}
    atomic(manifest_path,manifest);print('frozen',n)
    sys.exit(0)
worker=int(sys.argv[2]);manifest=json.loads(manifest_path.read_text())
assert manifest['hashes']=={k:sha(v) for k,v in manifest['binaries'].items()}
out=D/f'{mode}-games-{worker}.json';rows=json.loads(out.read_text()) if out.exists() else []
seen={(r['opening']['game_id'],r['candidate_white']) for r in rows}
def setup(e,role):
    opts={'EvalMode':'seirawan','OwnBook':False,'Threads':1,'Hash':16,'MaxDepth':12,'Quiescence':True,'AdaptiveTime':True,'InitialTimeMs':60000,'IncrementMs':1000,'LateMoveReductions':True,'AspirationWindows':True,'NullMovePruning':True,'FutilityPruning':False,'ReverseFutilityPruning':False}
    if 'ClockPolicy' in e.options:opts['ClockPolicy']=manifest['policy'] if role=='candidate' else 'legacy'
    e.configure(opts)
def play(o,side):
    b=chess.Board()
    for m in o['prefix']:b.push_uci(m)
    assert b.fen()==o['fen']
    clock={True:o['wtime'],False:o['btime']};moves=[];reason=None;winner=None;err=None;t0=time.monotonic()
    try:
        with chess.engine.SimpleEngine.popen_uci(manifest['binaries']['base'],timeout=20) as base,chess.engine.SimpleEngine.popen_uci(manifest['binaries']['candidate'],timeout=20) as cand:
            setup(base,'base');setup(cand,'candidate');game=object()
            for _ in range(200):
                outcome=b.outcome(claim_draw=True)
                if outcome:reason=outcome.termination.name;winner=outcome.winner;break
                if time.time()>manifest['deadline']-35:reason='WALL_CAP';break
                c=b.turn;t=time.monotonic()
                p=(cand if c==side else base).play(b,chess.engine.Limit(white_clock=clock[True],black_clock=clock[False],white_inc=1,black_inc=1),game=game,info=chess.engine.INFO_ALL,ponder=False)
                wall=time.monotonic()-t;clock[c]-=wall
                if clock[c]<=0:reason='TIME_FORFEIT';winner=not c;break
                assert p.move in b.legal_moves
                clock[c]+=1;moves.append({'move':p.move.uci(),'candidate':c==side,'depth':p.info.get('depth'),'nodes':p.info.get('nodes'),'elapsed':wall,'remaining_after':clock[c]});b.push(p.move)
                if len(moves)%20==0:atomic(D/f'{mode}-progress-{worker}.json',{'game':o,'candidate_white':side,'plies':len(moves),'clocks':clock,'elapsed':time.monotonic()-t0})
            if reason is None:
                outcome=b.outcome(claim_draw=True)
                if outcome:reason=outcome.termination.name;winner=outcome.winner
                else:reason='PLY_CAP'
    except Exception as exc:reason='ENGINE_ERROR';err=repr(exc)
    score=None if reason in ('PLY_CAP','WALL_CAP','ENGINE_ERROR') else .5 if winner is None else float(winner==side)
    return {'opening':o,'candidate_white':side,'score':score,'termination':reason,'error':err,'moves':moves,'clocks':clock,'wall':time.monotonic()-t0}
for i,o in enumerate(manifest['pairs'][worker::2]):
    for side in (i%2==0,i%2!=0):
        if (o['game_id'],side) in seen:continue
        if time.time()>manifest['deadline']-35:sys.exit(0)
        r=play(o,side);rows.append(r);atomic(out,rows);print(len(rows),r['score'],r['termination'],len(r['moves']),flush=True)
        if r['termination']=='ENGINE_ERROR':raise RuntimeError(r['error'])
