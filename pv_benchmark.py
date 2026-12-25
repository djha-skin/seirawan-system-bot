#!/usr/bin/env python3
"""Verify actual UCI principal variation paths and count completed main lines."""
import argparse
import collections
import json
import chess
import chess.engine
from optimization_benchmark import boards


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary", default="target/release/seirawan-system")
    args = p.parse_args()
    positions = boards(tactical=True) + [
        chess.Board("3r2k1/5r2/p1N1pq2/P5pp/1PP1R3/R2P2P1/5P1P/2Q3K1 w - - 3 62"),
        chess.Board("r1bq1rk1/2p2ppp/p1n1p3/1p1nP1N1/2pPN3/6P1/PP3PBP/R2Q1RK1 b - - 0 12"),
    ]
    for workers in (1, 3):
        for hash_size in (0, 16):
            totals = collections.Counter()
            with chess.engine.SimpleEngine.popen_uci([args.binary]) as eng:
                eng.configure({"Threads": workers, "Hash": hash_size, "OwnBook": False,
                               "AdaptiveTime": False, "MaxDepth": 12})
                for board in positions:
                    with eng.analysis(board, chess.engine.Limit(depth=4), game=object()) as analysis:
                        for info in analysis:
                            if "pv" not in info or "depth" not in info:
                                continue
                            pv = info["pv"]
                            assert pv and pv[0] in board.legal_moves
                            path = board.copy()
                            for move in pv:
                                assert move in path.legal_moves, (board.fen(), pv)
                                path.push(move)
                            depth = info["depth"]
                            assert len(pv) <= depth
                            totals["lines"] += 1
                            if len(pv) == depth:
                                totals["full"] += 1
                            elif path.is_game_over(claim_draw=True):
                                totals["terminal"] += 1
                            else:
                                totals["short"] += 1
                        best = analysis.wait()
                        assert best.move in board.legal_moves
            print(json.dumps(dict(workers=workers, hash=hash_size, **totals)), flush=True)


if __name__ == "__main__":
    main()
