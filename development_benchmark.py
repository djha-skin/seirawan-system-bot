#!/usr/bin/env python3
"""Compare queenless development Time debt on completed-game holdout positions."""
import argparse
import json
import pathlib
import subprocess
import time

import chess
import chess.engine
import chess.pgn

from development_time_fixtures import delta, home_debt
from rookie_audit import groups, load


def terms(binary, board):
    return {k: int(v) for k, v in (
        t.split("=") for t in subprocess.check_output(
            [binary, "--terms", "seirawan", board.fen()], text=True
        ).split()
    )}


def positions():
    # Select one midpoint of asymmetrical debt positions from every completed
    # game in the frozen sample. No tuning on a particular chosen move.
    for version, ids in groups.items():
        for id in ids.split():
            game, _ = load(id)
            b = game.board()
            candidates = []
            for move in game.mainline_moves():
                if home_debt(b, chess.WHITE) != home_debt(b, chess.BLACK) and b.legal_moves.count() > 1:
                    candidates.append(b.copy())
                b.push(move)
            if candidates:
                yield (version, id, candidates[len(candidates)//2])


def evaluate(engine, board, limit):
    started = time.monotonic()
    info = engine.analyse(board, limit, game=object())
    move = info["pv"][0]
    assert move in board.legal_moves
    child = board.copy()
    child.push(move)
    c = board.turn
    return dict(move=board.san(move), uci=move.uci(),
                score=info["score"].pov(c).score(mate_score=100000),
                depth=info["depth"], nodes=info["nodes"],
                wall=time.monotonic()-started,
                debt_before=home_debt(board,c), debt_after=home_debt(child,c))


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--before", required=True)
    p.add_argument("--after", default="target/release/seirawan-system")
    p.add_argument("--out", type=pathlib.Path, required=True)
    args=p.parse_args()
    rows=[]
    with chess.engine.SimpleEngine.popen_uci([args.before]) as before,          chess.engine.SimpleEngine.popen_uci([args.after]) as after:
        engines={"before":before,"after":after}
        for engine in engines.values():
            engine.configure({"Threads":1,"Hash":16,"OwnBook":False,
                              "AdaptiveTime":False,"MaxDepth":12})
        for i,(version,id,b) in enumerate(positions()):
            prior=terms(args.before,b)
            proposed=terms(args.after,b)
            expected=delta(b)*(1 if b.turn else -1)
            assert prior["time"]+expected==proposed["time"], (b.fen(),prior,proposed,expected)
            for key in ("force","space","pawn_structure","king_position"):
                assert prior[key]==proposed[key], (b.fen(),key)
            r=dict(id=id,version=version,fen=b.fen(),prior=prior,proposed=proposed,
                   white_debt=home_debt(b,chess.WHITE),black_debt=home_debt(b,chess.BLACK))
            for label,limit in (("fixed",chess.engine.Limit(depth=5)),("timed",chess.engine.Limit(time=.8))):
                r[label]={}
                for key in (("before","after") if i%2==0 else ("after","before")):
                    r[label][key]=evaluate(engines[key],b,limit)
            rows.append(r)
            print(json.dumps(r),flush=True)
    args.out.parent.mkdir(exist_ok=True, parents=True)
    args.out.write_text(json.dumps(rows, indent=2)+"\n")


if __name__=="__main__":
    main()
