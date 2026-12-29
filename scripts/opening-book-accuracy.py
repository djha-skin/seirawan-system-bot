#!/usr/bin/env python3
"""Paired cold-clock UCI accuracy test at all added keys; no model tuning."""
import argparse, collections, hashlib, json, math, pathlib, runpy, statistics, time
import chess, chess.engine
Engine=runpy.run_path(str(pathlib.Path(__file__).with_name('analysis-smoke.py')))['Engine']
study=runpy.run_path(str(pathlib.Path(__file__).with_name('expand-opening-book.py')))
def wp(cp): return 50+50*(2/(1+math.exp(-.00368208*cp))-1)
def metric(best,chosen):
    loss=max(0,best-chosen)
    w=max(0,wp(best)-wp(chosen))
    return dict(cpl=loss,win_loss=w,accuracy=max(0,min(100,103.1668*math.exp(-.04354*w)-3.1669)))
def play(binary,prefix,base,inc):
    e=Engine(binary)
    try:
        e.send('uci'); e.until('uciok')
        for k,v in {'OwnBook':'true','Threads':1,'Hash':16,'AdaptiveTime':'false','Ponder':'false','InitialTimeMs':base,'IncrementMs':inc}.items():
            e.send(f'setoption name {k} value {v}')
        e.send('ucinewgame');e.send('isready');e.until('readyok')
        e.send('position startpos moves '+' '.join(prefix))
        start=time.monotonic()
        r=e.go(f'go wtime {base} btime {base} winc {inc} binc {inc}')
        return dict(move=r[-1].split()[1],book_hit=any('opening book ' in x for x in r),wall_ms=round((time.monotonic()-start)*1000,2),uci=r)
    finally:e.close()
def sfscore(sf,b,move,nodes):
    r=sf.analyse(b,chess.engine.Limit(nodes=nodes),root_moves=None if move is None else [chess.Move.from_uci(move)],game=object())
    s=r['score'].pov(b.turn)
    assert not s.is_mate(),(b.fen(),s)
    return dict(move=r['pv'][0].uci(),cp=s.score(),nodes=r.get('nodes'),depth=r.get('depth'))
def main():
    p=argparse.ArgumentParser();p.add_argument('--old',required=True);p.add_argument('--new',required=True);p.add_argument('--development',type=pathlib.Path,required=True);p.add_argument('--out',type=pathlib.Path,required=True);p.add_argument('--nodes',type=int,default=500000);a=p.parse_args()
    rows=[]
    with chess.engine.SimpleEngine.popen_uci('/usr/sbin/stockfish') as sf:
        sf.configure(dict(Threads=1,Hash=16,SyzygyPath='',SyzygyProbeLimit=0))
        print(sf.id,flush=True)
        for i,line in enumerate(l for l in pathlib.Path('src/openings-expanded.tsv').read_text().splitlines() if l and not l.startswith('#')):
            label,path=line.split('\t');*prefix,expected=path.split();b=chess.Board()
            for m in prefix:b.push_uci(m)
            row=dict(index=i+1,prefix=prefix,fen=b.fen(),label=label,clocks={})
            for tag,base,inc in [('1+1',60000,1000),('5+3',300000,3000)]:
                pair={}
                for key,binary in [('old',a.old),('new',a.new)] if i%2==0 else [('new',a.new),('old',a.old)]:
                    pair[key]=play(binary,prefix,base,inc)
                assert pair['new']['book_hit'] and pair['new']['move']==expected
                assert not pair['old']['book_hit']
                row['clocks'][tag]=pair
            ref=sfscore(sf,b,None,a.nodes)
            conditioned={}
            for move in sorted({x['move'] for pair in row['clocks'].values() for x in pair.values()}|{ref['move']}):
                conditioned[move]=sfscore(sf,b,move,a.nodes)
            # Independent conditioned scores for every played move. Use the best
            # observed reference (including unrestricted and conditioned best).
            best=max(ref['cp'],*(v['cp'] for v in conditioned.values()))
            row.update(reference=ref,conditioned=conditioned,best_cp=best)
            for pair in row['clocks'].values():
                for x in pair.values():x.update(metric(best,conditioned[x['move']]['cp']))
            rows.append(row);print(i+1,[(t,[(k,x['move'],round(x['accuracy'],2)) for k,x in pair.items()]) for t,pair in row['clocks'].items()],flush=True)
            a.out.write_text(json.dumps(dict(rows=rows),indent=2)+'\n')
    old=study['old_book'](pathlib.Path('src/openings.tsv'));new=old.copy();newkeys={}
    for row in rows:
        b=chess.Board()
        for m in row['prefix']:b.push_uci(m)
        k=study['key'](b);newkeys[k]=row['index'];new[k]=row['clocks']['1+1']['new']['move']
    _,held=study['split'](study['records'](a.development))
    hits=collections.Counter();trajectories=0;affected_games=set()
    # First new reply only: old would exit book here, and subsequent search
    # moves become counterfactual, rather than historical path coverage.
    for gid,moves,side in held:
        b=chess.Board()
        for m in moves[:16]:
            if b.turn==side:
                k=study['key'](b)
                if k in newkeys:
                    hits[newkeys[k]]+=1;trajectories+=1;affected_games.add(gid);break
                if old.get(k)!=m:break
            b.push_uci(m)
    result={'nodes':a.nodes,'rows':rows,'heldout_games':len(held)//2,'heldout_trajectories':len(held),'first_new_reply_by_key':dict(hits),'first_new_reply_trajectories':trajectories,'affected_distinct_games':len(affected_games),'coverage_old':study['coverage'](held,old),'coverage_new':study['coverage'](held,new),'summary':{}}
    for tag in ('1+1','5+3'):
        result['summary'][tag]={}
        for label,rs in [('all',rows),('meaningful',[r for r in rows if abs(r['reference']['cp'])<=250]),('empirical_first_hit',[r for r in rows for j in range(hits[r['index']])])]:
            if not rs:continue
            s={'n':len(rs)}
            for k in ('old','new'):
                xs=[r['clocks'][tag][k] for r in rs]
                s[k]={f:statistics.mean(x[f] for x in xs) for f in ('accuracy','cpl','win_loss','wall_ms','book_hit')}
            ds=[r['clocks'][tag]['new']['accuracy']-r['clocks'][tag]['old']['accuracy'] for r in rs]
            s.update(same_moves=sum(r['clocks'][tag]['old']['move']==r['clocks'][tag]['new']['move'] for r in rs),accuracy_delta=statistics.mean(ds),better=sum(d>1e-6 for d in ds),worse=sum(d< -1e-6 for d in ds),equal=sum(abs(d)<=1e-6 for d in ds))
            result['summary'][tag][label]=s
    a.out.write_text(json.dumps(result,indent=2)+'\n')
    print(json.dumps({k:v for k,v in result.items() if k!='rows'},indent=2),flush=True)
if __name__=='__main__':main()
