#!/usr/bin/env python3
"""Compare UCI chess search binaries with the same position and budget."""
import argparse
import json
import os
import pathlib
import statistics
import time

import chess
import chess.engine
from search_benchmark import OPENINGS


def cpu(pid):
    fields = pathlib.Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def boards(tactical=False):
    result=[]
    for opening in list(OPENINGS) + ["e4 e6 d4"]:
        board=chess.Board()
        for move in opening.split(): board.push_san(move)
        result.append(board)
    result.append(chess.Board("4k3/8/4p3/3pP3/3P4/2K5/8/8 w - - 0 1"))
    if tactical:
        for fen in (
            "6k1/8/2p5/3r4/4Q3/8/8/4K3 w - - 0 1",
            "7k/5Q2/6K1/8/8/8/8/8 w - - 0 1",
            "r3k2r/ppp2ppp/1bn1bn2/3qp3/3P4/2N1BN2/PPP1BPPP/R2QK2R w KQkq - 0 1",
            "rnb3nr/4q2p/p1BN1kp1/2p2P2/1PN5/2QP4/PP1B1P1P/R4RK1 b - - 8 29",
        ): result.append(chess.Board(fen))
    return result


def run(binary, positions, limit, threads):
    rows=[]
    with chess.engine.SimpleEngine.popen_uci([binary]) as eng:
        eng.configure({"EvalMode":"seirawan", "OwnBook":False, "Threads":threads,
                       "Hash":16, "MaxDepth":12, "Quiescence":True})
        pid=eng.transport.get_pid()
        before=cpu(pid)
        started=time.monotonic()
        for b in positions:
            info=eng.analyse(b,limit,game=object())
            move=info["pv"][0]
            assert move in b.legal_moves
            rows.append(dict(fen=b.fen(),score=info["score"].pov(b.turn).score(mate_score=100000),
                             move=move.uci(),nodes=info["nodes"],depth=info["depth"],
                             diagnostics=info.get("string","")))
        return dict(positions=rows,cpu_seconds=cpu(pid)-before,wall_seconds=time.monotonic()-started)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before",required=True)
    parser.add_argument("--after",default="target/release/seirawan-system")
    parser.add_argument("--depth",type=int,default=5)
    parser.add_argument("--seconds",type=float)
    parser.add_argument("--threads",type=int,default=1)
    parser.add_argument("--repeats",type=int,default=3)
    parser.add_argument("--tactical",action="store_true")
    parser.add_argument("--exact",action="store_true",help="Require equal completed fixed-depth scores")
    parser.add_argument("--out",type=pathlib.Path,required=True)
    args=parser.parse_args()
    if args.exact and args.seconds is not None:
        parser.error("--exact requires --depth")
    positions=boards(args.tactical)
    limit=chess.engine.Limit(time=args.seconds) if args.seconds is not None else chess.engine.Limit(depth=args.depth)
    all_rows=[]
    for trial in range(args.repeats):
        row={}
        for version in (("before","after") if trial%2==0 else ("after","before")):
            row[version]=run(getattr(args,version),positions,limit,args.threads)
        for a,b in zip(row["before"]["positions"],row["after"]["positions"]):
            if args.exact:
                assert (a["depth"],a["score"])==(b["depth"],b["score"]),(a,b)
        all_rows.append(row)
        print(json.dumps(row),flush=True)
    summary={}
    for v in ("before","after"):
        summary[v]={
            "median_cpu_seconds":statistics.median(r[v]["cpu_seconds"] for r in all_rows),
            "median_wall_seconds":statistics.median(r[v]["wall_seconds"] for r in all_rows),
            "median_nodes":statistics.median(sum(x["nodes"] for x in r[v]["positions"]) for r in all_rows),
            "median_depth":statistics.median(x["depth"] for r in all_rows for x in r[v]["positions"]),
            "depths":[[x["depth"] for x in r[v]["positions"]] for r in all_rows],
        }
    summary["score_matches"]=sum((a["depth"],a["score"])==(b["depth"],b["score"]) for r in all_rows for a,b in zip(r["before"]["positions"],r["after"]["positions"]))
    summary["positions_total"]=len(all_rows)*len(positions)
    print(json.dumps(summary),flush=True)
    args.out.parent.mkdir(parents=True,exist_ok=True)
    args.out.write_text(json.dumps(dict(summary=summary,rows=all_rows),indent=2)+"\n")

if __name__=="__main__":
    main()
