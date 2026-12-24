#!/usr/bin/env python3
"""Paired-color fixed-node match for the two evaluation functions."""
import argparse,json,math,time
from pathlib import Path
import chess
import chess.pgn
from engine import Search, MODES

OPENINGS=("e4 e5 Nf3 Nc6","d4 d5 c4 e6","e4 c5 Nf3 d6",
          "c4 e5 Nc3 Nf6","Nf3 d5 g3 c5","d4 Nf6 c4 g6")

def play(opening,white_mode,nodes,max_plies,reference="material",candidate="four-elements"):
    b=chess.Board()
    g=chess.pgn.Game()
    g.headers["White"]=white_mode
    g.headers["Black"]=reference if white_mode==candidate else candidate
    node=g
    for text in opening.split():
        m=b.parse_san(text);b.push(m);node=node.add_variation(m)
    totals={mode:dict(nodes=0,seconds=0.,plies=0) for mode in (g.headers["White"],g.headers["Black"])}
    while len(b.move_stack)<max_plies and not b.is_game_over(claim_draw=True):
        mode=g.headers["White" if b.turn else "Black"]
        start=time.monotonic()
        r=Search(mode,max_depth=6,nodes=nodes).run(b)
        dt=time.monotonic()-start
        totals[mode]["nodes"]+=r.nodes;totals[mode]["seconds"]+=dt;totals[mode]["plies"]+=1
        if r.move is None: break
        b.push(r.move);node=node.add_variation(r.move)
    result=b.result(claim_draw=True)
    g.headers["Result"]=result
    candidate_score=None if result=="*" else 0.5 if result=="1/2-1/2" else float((result=="1-0")== (white_mode==candidate))
    return dict(opening=opening,white_mode=white_mode,result=result,candidate_score=candidate_score,totals=totals,plies=len(b.move_stack)),g

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--out",type=Path,required=True)
    p.add_argument("--pairs",type=int,default=6,choices=range(1,len(OPENINGS)+1))
    p.add_argument("--nodes",type=int,default=1800);p.add_argument("--max-plies",type=int,default=180)
    p.add_argument("--reference",choices=MODES,default="material")
    p.add_argument("--candidate",choices=MODES,default="four-elements")
    a=p.parse_args();a.out.mkdir(parents=True,exist_ok=True)
    if a.reference==a.candidate: p.error("Choose distinct evaluation modes.")
    path=a.out/'progress.json';settings=dict(nodes=a.nodes,max_plies=a.max_plies,pairs=a.pairs,reference=a.reference,candidate=a.candidate)
    if path.exists():
        state=json.loads(path.read_text());assert state['settings']==settings
    else: state=dict(settings=settings,games=[])
    matches=[(opening,color) for opening in OPENINGS[:a.pairs] for color in (a.reference,a.candidate)]
    for i,(opening,color) in enumerate(matches[len(state['games']):],len(state['games'])):
        r,g=play(opening,color,a.nodes,a.max_plies,a.reference,a.candidate)
        (a.out/f'game-{i+1:02}.pgn').write_text(str(g)+'\n')
        state['games'].append(r)
        scores=[x['candidate_score'] for x in state['games'] if x['candidate_score'] is not None]
        state.update(completed=len(state['games']),decided=len(scores),wins=scores.count(1.),draws=scores.count(.5),losses=scores.count(0.),unfinished=len(state['games'])-len(scores))
        state['score']=sum(scores)/len(scores) if scores else None
        if scores and 0<state['score']<1:
            state['relative_elo']=400*math.log10(state['score']/(1-state['score']))
        else: state['relative_elo']=None
        tmp=path.with_suffix('.tmp');tmp.write_text(json.dumps(state,indent=2)+'\n');tmp.replace(path)
        print(f"game {i+1}/{len(matches)}: {color} white {r['result']}; {a.candidate} {state['wins']}W {state['draws']}D {state['losses']}L, {state['unfinished']} unfinished",flush=True)

if __name__=='__main__': main()
