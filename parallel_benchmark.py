#!/usr/bin/env python3
"""Paired UCI checks and matched-clock benchmarks for configurable root workers."""
import argparse
import json
import pathlib
import statistics
import time

import chess
import chess.engine
from search_benchmark import OPENINGS


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary", default="target/release/seirawan-system")
    p.add_argument("--seconds", type=float, default=2.5)
    p.add_argument("--threads", type=int, nargs="+", default=[1, 2, 3])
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
        eng.configure({"EvalMode": "five-elements", "MaxDepth": 12, "Quiescence": True})
        if "Hash" in eng.options:
            eng.configure({"Hash": 0})
        for i, b in enumerate(boards):
            row = {"position": i + 1, "fen": b.fen(), "fixed3": {}, "timed": {}}
            for t in a.threads:
                eng.configure({"Threads": t})
                score = eng.analyse(b, chess.engine.Limit(depth=3))
                row["fixed3"][str(t)] = {
                    "score": score["score"].pov(b.turn).score(mate_score=100000),
                    "move": score["pv"][0].uci(),
                    "nodes": score["nodes"],
                }
            assert len({r["score"] for r in row["fixed3"].values()}) == 1, row
            # Rotate run order to reduce warm-up and thermal bias.
            order = a.threads[i % len(a.threads):] + a.threads[:i % len(a.threads)]
            for t in order:
                eng.configure({"Threads": t})
                now = time.monotonic()
                info = eng.analyse(b, chess.engine.Limit(time=a.seconds))
                elapsed = time.monotonic() - now
                assert b.is_legal(info["pv"][0])
                row["timed"][str(t)] = {
                    "depth": info["depth"], "completed_nodes": info["nodes"],
                    "seconds": round(elapsed, 3), "move": info["pv"][0].uci(),
                    "score": info["score"].pov(b.turn).score(mate_score=100000),
                }
            print(json.dumps(row), flush=True)
            rows.append(row)
        # UCI node budget and stop responsiveness for every configuration.
        for t in a.threads:
            eng.configure({"Threads": t})
            with eng.analysis(chess.Board(), chess.engine.Limit(nodes=1000)) as analysis:
                best = analysis.wait()
                assert chess.Board().is_legal(best.move)
                assert analysis.info["nodes"] <= 1000
            now = time.monotonic()
            with eng.analysis(chess.Board()) as analysis:
                time.sleep(0.05)
                analysis.stop()
                assert chess.Board().is_legal(analysis.wait().move)
            assert time.monotonic() - now < 1.0
    summary = {
        str(t): {
            "depths": [r["timed"][str(t)]["depth"] for r in rows],
            "median_depth": statistics.median(r["timed"][str(t)]["depth"] for r in rows),
            "completed_nodes": sum(r["timed"][str(t)]["completed_nodes"] for r in rows),
            "seconds": sum(r["timed"][str(t)]["seconds"] for r in rows),
        }
        for t in a.threads
    }
    print(json.dumps(summary), flush=True)
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text(json.dumps({"rows": rows, "summary": summary}, indent=2) + "\n")


if __name__ == "__main__":
    main()
