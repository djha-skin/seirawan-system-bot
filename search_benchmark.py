#!/usr/bin/env python3
"""Compare completed depth and nodes at identical time, then the requested clock budget.

Export the reference with `git show <revision>:engine.py > results/reference.py`.
The supplied reference file is executed as Python; only use a trusted local engine.
"""
import argparse, importlib.util, json, pathlib, statistics, sys, time
import chess
import engine

OPENINGS=['','e4 e5 Nf3 Nc6 Bb5 a6 Ba4 Nf6 O-O Be7','d4 d5 c4 e6 Nc3 Nf6 Bg5 Be7 e3 O-O',
          'e4 c5 Nf3 d6 d4 cxd4 Nxd4 Nf6 Nc3 a6','c4 e5 Nc3 Nf6 g3 d5 cxd5 Nxd5 Bg2 Nb6']

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--reference',type=pathlib.Path,required=True);parser.add_argument('--out',type=pathlib.Path,required=True);a=parser.parse_args()
    spec=importlib.util.spec_from_file_location('reference_engine',a.reference);old=importlib.util.module_from_spec(spec);sys.modules[spec.name]=old;spec.loader.exec_module(old)
    boards=[]
    for line in OPENINGS:
        b=chess.Board()
        for m in line.split():b.push_san(m)
        boards.append(b)
    boards.append(chess.Board('4k3/8/4p3/3pP3/3P4/2K5/8/8 w - - 0 1'))
    rows=[]
    for i,b in enumerate(boards):
        exact=[mod.Search('five-elements',max_depth=3).run(b.copy()) for mod in (old,engine)]
        assert (exact[0].score,exact[0].depth)==(exact[1].score,exact[1].depth),exact
        row={'position':i+1,'fen':b.fen(),'fixed_depth_score':exact[0].score}
        # Alternate A/B order to reduce systematic timing bias.
        trials=[('prior_2_5s',old,2.5),('ordered_2_5s',engine,2.5)]
        if i%2: trials.reverse()
        trials.append(('ordered_clock',engine,engine.clock_budget_ms(300000,3000,b.fullmove_number,300000)/1000))
        for label,mod,seconds in trials:
            start=time.monotonic();search=mod.Search('five-elements',max_depth=8,seconds=seconds);r=search.run(b.copy());elapsed=time.monotonic()-start
            assert r.move in b.legal_moves
            row[label]=dict(depth=r.depth,nodes=r.nodes,seconds=elapsed,score=r.score,move=r.move.uci())
        rows.append(row);print(json.dumps(row),flush=True)
        a.out.parent.mkdir(parents=True,exist_ok=True);tmp=a.out.with_suffix('.tmp');tmp.write_text(json.dumps({'rows':rows},indent=2)+'\n');tmp.replace(a.out)
    summary={label:{'median_depth':statistics.median(r[label]['depth'] for r in rows),
                    'nps':round(sum(r[label]['nodes'] for r in rows)/sum(r[label]['seconds'] for r in rows))}
             for label in ('prior_2_5s','ordered_2_5s','ordered_clock')}
    print(json.dumps(summary),flush=True)
    a.out.write_text(json.dumps({'rows':rows,'summary':summary},indent=2)+'\n')

if __name__=='__main__':main()
