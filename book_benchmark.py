#!/usr/bin/env python3
"""Verify UCI book legality, instantaneous play and deferred clock accounting."""
import argparse
import json
import pathlib
import re
import time

import chess
import chess.engine

from engine import clock_budget_ms


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/seirawan-system")
    parser.add_argument("--out", type=pathlib.Path, required=True)
    args = parser.parse_args()
    rows = []
    with chess.engine.SimpleEngine.popen_uci([args.binary]) as eng:
        eng.configure({"OwnBook": True, "Threads": 3, "MaxDepth": 1,
                       "InitialTimeMs": 300000, "IncrementMs": 3000})
        game = object()
        b = chess.Board()
        white = ["e4", "Nf3", "Bc4", "O-O", "d3", "c3"]
        black = ["e5", "Nc6", "Bc5", "Nf6", "d6", "O-O"]
        def play(board, clock, game):
            start = time.monotonic()
            result = eng.play(board, chess.engine.Limit(white_clock=clock / 1000,
                black_clock=300, white_inc=3, black_inc=3), game=game,
                info=chess.engine.INFO_ALL)
            return result, time.monotonic()-start
        for i, (own, reply) in enumerate(zip(white, black)):
            result, elapsed = play(b, 300000+i*3000, game)
            assert b.san(result.move) == own, (i, result)
            assert "opening book" in result.info.get("string", ""), result.info
            assert elapsed < 0.5, elapsed
            rows.append({"fullmove": i+1, "book": own, "elapsed_ms": round(elapsed*1000,2)})
            b.push(result.move); b.push_san(reply)
        # The curated repertoire ended. Clock starts fresh with saved increments.
        result, elapsed = play(b, 317000, game)
        info = result.info.get("string", "")
        # Last info string after a completed search may be TT stats; extract
        # clock messages with raw UCI separately below.
        assert "opening book" not in info
        assert b.is_legal(result.move)
        rows.append({"fullmove": 7, "searched": b.san(result.move), "elapsed_ms": round(elapsed*1000,2)})
        result, _ = play(chess.Board(), 300000, object())
        assert result.move == chess.Move.from_uci("e2e4")
        assert "opening book" in result.info.get("string", "")
        result, _ = play(chess.Board("rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq d3 0 1"), 300000, object())
        assert result.move == chess.Move.from_uci("d7d5")
        assert "opening book" in result.info.get("string", "")
    # Raw UCI verifies exact clock information which python-chess's final
    # aggregated info can overwrite with the later transposition stats.
    import subprocess
    proc = subprocess.Popen([args.binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
    def send(line):
        proc.stdin.write(line+"\n");proc.stdin.flush()
    def until(prefix):
        lines=[]
        for line in proc.stdout:
            lines.append(line.strip())
            if line.startswith(prefix):return lines
        raise RuntimeError("engine exited")
    try:
        send("uci");until("uciok")
        send("setoption name OwnBook value true")
        send("setoption name MaxDepth value 1")
        send("setoption name InitialTimeMs value 300000")
        send("setoption name IncrementMs value 3000")
        send("position startpos")
        send("go depth 1"); assert not any("opening book" in s for s in until("bestmove"))
        send("go wtime 300000 btime 300000 winc 3000 binc 3000")
        assert any("opening book" in s for s in until("bestmove"))
        send("position fen "+b.fen())
        send("go wtime 317000 btime 300000 winc 3000 binc 3000")
        output=until("bestmove")
        clock_line=next(l for l in output if "clock budget" in l)
        expected=clock_budget_ms(317000,3000,1,317000)
        assert f"clock budget {expected} ms" in clock_line and "search move 1" in clock_line,clock_line
        rows.append({"first_search_budget":expected,"base":317000})
        move=chess.Move.from_uci(output[-1].split()[1]);b.push(move);b.push(next(iter(b.legal_moves)))
        send("position fen "+b.fen())
        send("go wtime 310000 btime 300000 winc 3000 binc 3000")
        clock_line=next(l for l in until("bestmove") if "clock budget" in l)
        expected=clock_budget_ms(317000,3000,2,310000)
        assert f"clock budget {expected} ms" in clock_line and "search move 2" in clock_line,clock_line
        rows.append({"second_search_budget":expected,"base":317000})
        send("position startpos")
        send("go wtime 310000 btime 300000 winc 3000 binc 3000")
        assert not any("opening book" in s for s in until("bestmove"))
        send("ucinewgame");send("position startpos")
        send("go wtime 300000 btime 300000 winc 3000 binc 3000")
        assert any("opening book" in s for s in until("bestmove"))
        send("setoption name OwnBook value false")
        send("go wtime 300000 btime 300000 winc 3000 binc 3000")
        assert not any("opening book" in s for s in until("bestmove"))
    finally:
        send("quit");proc.wait(timeout=10)
    print(json.dumps(rows,indent=2))
    args.out.parent.mkdir(parents=True,exist_ok=True)
    args.out.write_text(json.dumps(rows,indent=2)+"\n")

if __name__ == "__main__":
    main()
