#!/usr/bin/env python3
"""Compare disabled vs persistent TT under identical three-worker budgets."""
import argparse
import json
import pathlib
import re
import statistics
import time

import chess
import chess.engine
from search_benchmark import OPENINGS


def measure(eng, board, limit, game):
    start = time.monotonic()
    info = eng.analyse(board, limit, game=game)
    elapsed = time.monotonic() - start
    match = re.search(r"tt hits (\d+) cutoffs (\d+) prior-search hits (\d+) prior-search cutoffs (\d+)",
                      info.get("string", ""))
    assert match, info
    return dict(depth=info["depth"], nodes=info["nodes"], seconds=round(elapsed, 3),
                move=info["pv"][0].uci(), score=info["score"].pov(board.turn).score(mate_score=100000),
                hits=int(match[1]), cutoffs=int(match[2]), prior_hits=int(match[3]), prior_cutoffs=int(match[4]))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary", default="target/release/seirawan-system")
    p.add_argument("--seconds", type=float, default=2.5)
    p.add_argument("--threads", type=int, default=3)
    p.add_argument("--out", type=pathlib.Path, required=True)
    a = p.parse_args()
    boards = []
    for line in OPENINGS:
        b = chess.Board()
        for m in line.split():
            b.push_san(m)
        boards.append(b)
    b = chess.Board()
    for m in ("e4", "e6", "d4"):
        b.push_san(m)
    boards.append(b)
    boards.append(chess.Board("4k3/8/4p3/3pP3/3P4/2K5/8/8 w - - 0 1"))
    rows = []
    with chess.engine.SimpleEngine.popen_uci([a.binary]) as eng:
        eng.configure({"Threads": a.threads, "EvalMode": "five-elements", "MaxDepth": 12, "Quiescence": True})
        for i, b in enumerate(boards):
            row = {"position": i+1, "fen": b.fen(), "fixed4": {}, "timed": {}}
            for cache in (0,16):
                eng.configure({"Hash": cache})
                row["fixed4"][str(cache)] = measure(eng,b,chess.engine.Limit(depth=4),object())
            assert row["fixed4"]["0"]["score"] == row["fixed4"]["16"]["score"], row
            for cache in ((0,16) if i%2==0 else (16,0)):
                eng.configure({"Hash": cache})
                row["timed"][str(cache)] = measure(eng,b,chess.engine.Limit(time=a.seconds),object())
            rows.append(row)
            print(json.dumps(row),flush=True)
        # Keep one game identity and full board history across successive go commands.
        game = object()
        eng.configure({"Hash": 16})
        b = chess.Board()
        warm = []
        for first, reply in (("e4","e5"),("Nf3","Nc6"),("Bb5","a6"),("Ba4","Nf6")):
            r = measure(eng,b,chess.engine.Limit(depth=5),game)
            warm.append(r)
            for m in (first,reply):
                b.push_san(m)
        warm.append(measure(eng,b,chess.engine.Limit(depth=5),game))
        assert warm[0]["prior_hits"] == 0
        assert sum(r["prior_cutoffs"] for r in warm[1:]) > 0, warm
        reset = measure(eng,b,chess.engine.Limit(depth=3),object())
        assert reset["prior_hits"] == 0, reset
        for cache in (0,16):
            eng.configure({"Hash":cache})
            with eng.analysis(b,chess.engine.Limit(nodes=1000),game=object()) as analysis:
                assert b.is_legal(analysis.wait().move)
                assert analysis.info["nodes"] <= 1000
    summary = {str(cache):{"depths":[r["timed"][str(cache)]["depth"] for r in rows],
                          "median_depth":statistics.median(r["timed"][str(cache)]["depth"] for r in rows),
                          "completed_nodes":sum(r["timed"][str(cache)]["nodes"] for r in rows),
                          "fixed4_nodes":sum(r["fixed4"][str(cache)]["nodes"] for r in rows),
                          "seconds":sum(r["timed"][str(cache)]["seconds"] for r in rows)}
               for cache in (0,16)}
    result = {"rows":rows,"summary":summary,"consecutive_turns":warm,"reset":reset}
    print(json.dumps({"summary":summary,"consecutive_turns":warm,"reset":reset}),flush=True)
    a.out.parent.mkdir(parents=True,exist_ok=True)
    a.out.write_text(json.dumps(result,indent=2)+"\n")

if __name__ == "__main__":
    main()
