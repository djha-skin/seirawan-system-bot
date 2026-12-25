#!/usr/bin/env python3
"""Paired-opening comparison; only actual terminal results count."""
import argparse
import json
import pathlib
import statistics
import time
import chess
import chess.engine
import chess.pgn
from search_benchmark import OPENINGS


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary",default="target/release/seirawan-system")
    p.add_argument("--reference-binary",required=True,help="Path to v0.7.0 binary")
    p.add_argument("--nodes",type=int,default=12000)
    p.add_argument("--seconds",type=float,help="Use equal wall-clock budgets instead of node limits")
    p.add_argument("--max-plies",type=int,default=180)
    p.add_argument("--out",type=pathlib.Path,required=True)
    a=p.parse_args()
    a.out.mkdir(parents=True,exist_ok=True)
    rows=[]
    openings=list(OPENINGS)+["e4 e6 d4 d5 Nc3 Nf6"]
    with chess.engine.SimpleEngine.popen_uci([a.reference_binary]) as old, chess.engine.SimpleEngine.popen_uci([a.binary]) as new:
        for eng,mode in [(old,"five-elements"),(new,"seirawan")]:
            eng.configure({"Threads":1,"Hash":16,"MaxDepth":12,"Quiescence":True,
                           "OwnBook":False,"EvalMode":mode})
        for i, opening in enumerate(openings):
            for new_white in (True,False):
                board=chess.Board()
                for m in opening.split():board.push_san(m)
                game=object(); started=time.monotonic()
                depth={"new":[],"old":[]};elapsed={"new":0.0,"old":0.0}
                while not board.is_game_over(claim_draw=True) and len(board.move_stack)<a.max_plies:
                    candidate=(board.turn==new_white)
                    label="new" if candidate else "old"
                    eng=new if candidate else old
                    start=time.monotonic()
                    limit=chess.engine.Limit(time=a.seconds) if a.seconds is not None else chess.engine.Limit(nodes=a.nodes)
                    r=eng.play(board,limit,game=game,info=chess.engine.INFO_BASIC)
                    elapsed[label]+=time.monotonic()-start
                    assert r.move and board.is_legal(r.move)
                    depth[label].append(r.info.get("depth",0))
                    board.push(r.move)
                outcome=board.outcome(claim_draw=True)
                result=outcome.result() if outcome else "*"
                score="unfinished" if not outcome else "draw" if outcome.winner is None else "win" if outcome.winner==new_white else "loss"
                row={"opening":opening,"new_white":new_white,
                     "result":result,"candidate":score,"plies":len(board.move_stack),
                     "seconds":round(time.monotonic()-started,2),
                     "new_median_depth":statistics.median(depth["new"]) if depth["new"] else 0,
                     "old_median_depth":statistics.median(depth["old"]) if depth["old"] else 0,
                     "new_seconds":round(elapsed["new"],2),"old_seconds":round(elapsed["old"],2)}
                rows.append(row);print(json.dumps(row),flush=True)
                pgn=chess.pgn.Game.from_board(board)
                pgn.headers["White"]="seirawan" if new_white else "five-elements"
                pgn.headers["Black"]="five-elements" if new_white else "seirawan"
                pgn.headers["Result"]=result
                (a.out/f"pair-{i+1}-{'white' if new_white else 'black'}.pgn").write_text(str(pgn)+"\n")
    summary={k:sum(r["candidate"]==k for r in rows) for k in ["win","draw","loss","unfinished"]}
    summary["new_seconds"]=round(sum(r["new_seconds"] for r in rows),2)
    summary["old_seconds"]=round(sum(r["old_seconds"] for r in rows),2)
    print(json.dumps(summary),flush=True)
    (a.out/"results.json").write_text(json.dumps({"rows":rows,"summary":summary,"nodes":None if a.seconds is not None else a.nodes,"seconds_per_move":a.seconds},indent=2)+"\n")


if __name__=="__main__":
    main()
