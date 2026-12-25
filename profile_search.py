#!/usr/bin/env python3
"""Match exact search work on two binaries; measure whole-engine CPU and time."""
import argparse
import json
import pathlib
import os
import statistics
import time

import chess
import chess.engine
from search_benchmark import OPENINGS


def cpu(pid):
    # Observe the still-running engine directly; child reaping is asynchronous.
    fields = pathlib.Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def run(binary, boards, mode, depth, seconds=None):
    rows = []
    with chess.engine.SimpleEngine.popen_uci([binary]) as engine:
        engine.configure({"EvalMode": mode, "OwnBook": False, "Threads": 1,
                          "Hash": 16, "MaxDepth": 12, "Quiescence": True})
        pid = engine.transport.get_pid()
        before = cpu(pid)
        start = time.monotonic()
        for board in boards:
            limit = chess.engine.Limit(time=seconds) if seconds is not None else chess.engine.Limit(depth=depth)
            info = engine.analyse(board, limit, game=object())
            rows.append({"score": info["score"].pov(board.turn).score(mate_score=100000),
                         "move": info["pv"][0].uci(), "nodes": info["nodes"],
                         "depth": info["depth"]})
        elapsed = time.monotonic() - start
        used = cpu(pid) - before
    return {"positions": rows, "cpu_seconds": used, "wall_seconds": elapsed}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--before", required=True)
    p.add_argument("--after", default="target/release/seirawan-system")
    p.add_argument("--depth", type=int, default=5)
    p.add_argument("--repeats", type=int, default=3)
    p.add_argument("--seconds", type=float, help="Use equal wall-clock budgets instead of verifying identical fixed-depth work")
    p.add_argument("--out", type=pathlib.Path, required=True)
    args = p.parse_args()
    boards = []
    for opening in list(OPENINGS) + ["e4 e6 d4"]:
        board = chess.Board()
        for move in opening.split():
            board.push_san(move)
        boards.append(board)
    boards.append(chess.Board("4k3/8/4p3/3pP3/3P4/2K5/8/8 w - - 0 1"))
    rows = []
    for trial in range(args.repeats):
        row = {}
        for name in (("before", "after") if trial % 2 == 0 else ("after", "before")):
            row[name] = run(getattr(args, name), boards, "seirawan", args.depth, args.seconds)
        if args.seconds is None:
            assert row["before"]["positions"] == row["after"]["positions"], row
        rows.append(row)
        print(json.dumps(row), flush=True)
    summary = {name: {"median_cpu_seconds": statistics.median(r[name]["cpu_seconds"] for r in rows),
                      "median_wall_seconds": statistics.median(r[name]["wall_seconds"] for r in rows),
                      "nodes": sum(p["nodes"] for p in rows[0][name]["positions"])}
               for name in ("before", "after")}
    print(json.dumps(summary), flush=True)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps({"depth": args.depth if args.seconds is None else None, "seconds": args.seconds, "rows": rows, "summary": summary}, indent=2)+"\n")


if __name__ == "__main__":
    main()
