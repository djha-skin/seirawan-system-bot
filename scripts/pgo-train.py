#!/usr/bin/env python3
"""Train the instrumented chess engine on a deterministic sample of completed PGNs."""
import argparse
import pathlib
import random

import chess
import chess.engine
import chess.pgn

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("binary", type=pathlib.Path)
p.add_argument("pgns", type=pathlib.Path, nargs="+")
p.add_argument("--positions", type=int, default=48)
p.add_argument("--nodes", type=int, default=100000)
p.add_argument("--seed", type=int, default=21761)
a = p.parse_args()
if a.positions <= 0 or a.nodes <= 0:
    p.error("position and node counts must be positive")
positions = []
seen = set()
for path in sorted(a.pgns):
    with path.open(encoding="utf-8", errors="replace") as f:
        while (game := chess.pgn.read_game(f)) is not None:
            if game.errors or game.headers.get("Result") not in ("1-0", "0-1", "1/2-1/2"):
                continue
            moves = tuple(game.mainline_moves())
            board = game.board()
            key = (board.fen(), moves)
            if key in seen:
                continue
            seen.add(key)
            for i, mv in enumerate(moves, 1):
                board.push(mv)
                if i in (12, 30, 48, 72, 100) and not board.is_game_over():
                    positions.append(board.copy())
random.Random(a.seed).shuffle(positions)
positions = positions[:a.positions]
if len(positions) < min(a.positions, 24):
    p.error("not enough completed PGN positions; supply more representative games")
with chess.engine.SimpleEngine.popen_uci([str(a.binary.resolve())], timeout=120) as e:
    e.configure(dict(Threads=1, OwnBook=False, Hash=16, MaxDepth=12,
                     EvalMode="seirawan", Quiescence=True))
    for i, board in enumerate(positions):
        e.configure({"Threads": 3 if i % 4 == 0 else 1})
        info = e.analyse(board, chess.engine.Limit(nodes=a.nodes), game=object())
        assert info["pv"][0] in board.legal_moves
        print(f"trained {i + 1}/{len(positions)} nodes {info['nodes']}", flush=True)
    # Explicit quit, not just the context manager: LLVM writes counters at exit.
    e.quit()
