#!/usr/bin/env python3
"""Supplementary completed PeachFruit game, independent of the frozen sample."""
import json
import os
import pathlib
import urllib.request

import chess
import chess.engine
import chess.pgn

root = pathlib.Path("results/rookie-audit")
root.mkdir(parents=True, exist_ok=True)
path = root / "DQg3azNt.pgn"
if not path.exists():
    request = urllib.request.Request(
        "https://lichess.org/game/export/DQg3azNt?clocks=true&opening=true",
        headers={"Accept": "application/x-chess-pgn"},
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        path.write_bytes(response.read())
with path.open() as f:
    game = chess.pgn.read_game(f)
assert not game.errors and game.headers["Result"] == "0-1"
assert game.headers["Event"] == "rated blitz game" and game.headers["TimeControl"] == "300+3"
assert game.headers["White"] == "Seirawan-System-Bot"
board = game.board()
with chess.engine.SimpleEngine.popen_uci(
    [os.environ.get("STOCKFISH", "/usr/sbin/stockfish")]
) as engine:
    engine.configure({"Threads": 1, "Hash": 32})
    token = object()
    for move in game.mainline_moves():
        if board.turn and 7 <= board.fullmove_number <= 35:
            best = engine.analyse(board, chess.engine.Limit(nodes=180000), game=token)
            played = (
                engine.analyse(board, chess.engine.Limit(nodes=180000), game=token, root_moves=[move])
                if best["pv"][0] != move
                else best
            )
            score = lambda info: info["score"].white().score(mate_score=100000)
            print(json.dumps(dict(
                move=str(board.fullmove_number) + "." + board.san(move), fen=board.fen(),
                best=score(best), played=score(played),
                bestpv=board.variation_san(best["pv"]), playedpv=board.variation_san(played["pv"]),
            )), flush=True)
        board.push(move)
