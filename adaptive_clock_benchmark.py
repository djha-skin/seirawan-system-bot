#!/usr/bin/env python3
"""Exercise real UCI clocks, credit accounting and ponder transitions."""
import argparse
import json
import re
import time

import chess
import chess.engine

from ponder_benchmark import UCI, board_for, validate

INITIAL = 12000
REMAINING = 20000
CLOCK = "wtime 20000 btime 20000 winc 500 binc 500"
FORCED = "rnb3nr/4q2p/p1BN1kp1/2p2P2/1PN5/2QP4/PP1B1P1P/R4RK1 b - - 8 29"
PLAN_RE = re.compile(r"info string adaptive clock soft (\d+) ms hard (\d+) ms bank (\d+) ms")
SETTLE_RE = re.compile(r"info string adaptive time target (\d+) ms reason (\w+) used (\d+) ms bank (\d+) ms")


def configure(u, adaptive=True):
    u.send(f"setoption name InitialTimeMs value {INITIAL}")
    if adaptive is not None:
        u.send(f"setoption name AdaptiveTime value {'true' if adaptive else 'false'}")
    u.send("isready")
    u.until("readyok")


def parse(lines, board, elapsed, adaptive=True, remaining=REMAINING):
    result = validate(lines, board)
    result["elapsed_ms"] = round(elapsed * 1000, 2)
    plan = [PLAN_RE.fullmatch(line) for line in lines if PLAN_RE.fullmatch(line)]
    settle = [SETTLE_RE.fullmatch(line) for line in lines if SETTLE_RE.fullmatch(line)]
    if not adaptive:
        assert not plan and not settle, lines
        return result
    assert len(plan) == len(settle) == 1, lines
    soft, hard, bank_before = map(int, plan[0].groups())
    target, reason, used, bank_after = settle[0].groups()
    target, used, bank_after = map(int, (target, used, bank_after))
    assert soft <= hard <= min(soft + soft // 2, soft + bank_before, max(0, remaining - 120), 60000), lines
    assert target <= hard and 0 <= bank_before <= 1200, lines
    # Every completed own move is charged measured time plus 20ms reserve.
    assert bank_after == min(1200, max(0, bank_before + soft - used - 20)), lines
    # Process scheduling/I/O can delay wall response; hard deadline itself
    # excludes 20ms and is verified above without any wall tolerance.
    assert used <= hard + 150 and elapsed * 1000 <= hard + 200, lines
    result.update(soft_ms=soft, hard_ms=hard, bank_before_ms=bank_before,
                  target_ms=target, reason=reason, used_ms=used, bank_after_ms=bank_after)
    return result


def go(u, board, label, *, adaptive=True, command=CLOCK,
       remaining=REMAINING, set_position=True):
    if set_position:
        u.send("position fen " + board.fen())
    started = time.monotonic()
    u.send("go " + command)
    lines = u.until("bestmove")
    result = parse(lines, board, time.monotonic() - started, adaptive, remaining)
    result["case"] = label
    print(json.dumps(result), flush=True)
    return result


def default_matches_explicit_false(binary):
    # Exercise real clock commands, not explicit depth limits (which bypass
    # adaptation). A small MaxDepth option makes the result deterministic.
    rows = []
    for adaptive in (None, False, True):
        u = UCI(binary, 1)
        try:
            u.send("uci")
            options = u.until("uciok")
            assert "option name AdaptiveTime type check default false" in options
            configure(u, adaptive)
            u.send("setoption name MaxDepth value 3")
            u.send("position startpos")
            started = time.monotonic()
            u.send("go " + CLOCK)
            lines = u.until("bestmove")
            row = parse(lines, chess.Board(), time.monotonic()-started,
                        adaptive=adaptive is True)
            row["clock_budget"] = next(line for line in lines
                                       if line.startswith("info string clock budget "))
            row["iterations"] = [line for line in lines if line.startswith("info depth ")]
            row["case"] = "default" if adaptive is None else str(adaptive).lower()
            rows.append(row)
            print(json.dumps(row), flush=True)
        finally:
            u.close()
    for key in ("move", "depth", "clock_budget", "iterations"):
        assert rows[0][key] == rows[1][key], rows
    assert rows[2]["bank_after_ms"] > 0, rows
    return rows


def stable_demo(binary, expect_demo):
    rows = []
    for adaptive in (False, True):
        u = UCI(binary, 1)
        try:
            configure(u, adaptive)
            rows.append(go(u, chess.Board(), "stable-adaptive" if adaptive else "stable-control",
                           adaptive=adaptive))
        finally:
            u.close()
    if expect_demo:
        assert rows[1]["reason"] == "stable" and rows[1]["bank_after_ms"] >= 150, rows
        assert rows[1]["elapsed_ms"] + 100 < rows[0]["elapsed_ms"], rows
    return rows


def forced_and_extension(binary, expect_demo):
    u = UCI(binary, 1)
    base = chess.Board(FORCED)
    assert base.legal_moves.count() == 1
    try:
        configure(u)
        first = go(u, base, "forced")
        assert first["reason"] == "forced" and first["used_ms"] < 100 and first["bank_after_ms"] > 0
        repeated = go(u, base, "repeat-reset")
        assert repeated["bank_before_ms"] == 0, repeated
        nextb = base.copy()
        nextb.push_uci(first["move"])
        nextb.push_uci("d6f7")
        extended = go(u, nextb, "banked-extension")
        assert extended["bank_before_ms"] == repeated["bank_after_ms"], extended
        if expect_demo:
            assert extended["reason"] in ("falling", "unstable")
            assert extended["used_ms"] > extended["soft_ms"] + 100, extended
            assert extended["bank_after_ms"] < extended["bank_before_ms"], extended
        # A new game resets accumulated credit even if positioned at a
        # board that could otherwise represent a continuation.
        u.send("ucinewgame")
        reset = go(u, nextb, "new-game-reset")
        assert reset["bank_before_ms"] == 0 and reset["soft_ms"] == reset["hard_ms"], reset
        u.send("ucinewgame")
        low = go(u, nextb, "low-clock", command="wtime 100 btime 100 winc 500 binc 500",
                 remaining=100)
        assert low["soft_ms"] == low["hard_ms"] == 0, low
    finally:
        u.close()

    u = UCI(binary, 1)
    try:
        configure(u, False)
        control = go(u, nextb, "extension-control", adaptive=False)
        if expect_demo:
            assert extended["elapsed_ms"] > control["elapsed_ms"] + 100, (extended, control)
    finally:
        u.close()


def explicit_limits(binary):
    u = UCI(binary, 1)
    b = board_for("e2e4 e7e5 g1f3 b8c6 f1b5 a7a6".split())
    try:
        configure(u)
        fixed = go(u, b, "explicit-movetime", adaptive=False, command=CLOCK+" movetime 350")
        assert 280 <= fixed["elapsed_ms"] <= 600, fixed
        fixed_depth = go(u, b, "explicit-depth", adaptive=False, command="depth 3")
        assert fixed_depth["depth"] == 3, fixed_depth
        go(u, b, "explicit-nodes", adaptive=False, command="nodes 1000")
        normal = go(u, b, "no-credit-from-analysis")
        assert normal["bank_before_ms"] == 0, normal
    finally:
        u.close()


def stopped_search(binary):
    u = UCI(binary, 1)
    try:
        configure(u)
        board = chess.Board()
        u.send("position startpos")
        u.send("go " + CLOCK)
        u.until("info string adaptive clock")
        u.send("stop")
        lines = u.until("bestmove")
        validate(lines, board)
        settle = next(SETTLE_RE.fullmatch(line) for line in lines if SETTLE_RE.fullmatch(line))
        assert int(settle.group(4)) == 0, lines
        print(json.dumps({"case":"externally-stopped-no-credit","used_ms":int(settle.group(3))}),flush=True)
    finally:
        u.close()


def raw_ponder(binary, mode):
    u = UCI(binary, 3)
    moves = "e2e4 e7e5 g1f3 b8c6 f1b5".split()
    primary = "a7a6"
    try:
        configure(u)
        u.position(moves + [primary])
        u.send("go ponder " + CLOCK)
        lines = u.until("info string ponder branches")
        replies = lines[-1].split()[8:]
        assert len(set(replies)) == 3
        assert not any("adaptive" in line for line in lines)
        time.sleep(0.8)
        assert u.q.empty(), "Ponder emitted a move or clock settlement"
        actual = primary if mode == "primary" else replies[1] if mode == "alternate" else next(
            m.uci() for m in board_for(moves).legal_moves if m.uci() not in replies)
        if mode == "primary":
            started = time.monotonic()
            u.send("ponderhit")
            result = parse(u.until("bestmove"), board_for(moves+[actual]), time.monotonic()-started)
            result["case"] = "adaptive-ponderhit"
            print(json.dumps(result), flush=True)
        else:
            u.send("stop")
            discarded = u.until("bestmove")
            assert not any("adaptive" in line for line in discarded)
            validate(discarded, board_for(moves+[primary]))
            u.position(moves+[actual])
            result = go(u, board_for(moves+[actual]), "adaptive-ponder-"+mode, set_position=False)
        assert result["bank_before_ms"] == 0, result
        assert (result["seed_depth"] > 0) == (mode != "miss"), result
    finally:
        u.close()


def python_chess_game(binary, hit, adaptive=True):
    board = board_for("e2e4 e7e5 g1f3 b8c6".split())
    game = object()
    limit = chess.engine.Limit(white_clock=20, black_clock=20, white_inc=.5, black_inc=.5)
    with chess.engine.SimpleEngine.popen_uci([binary]) as engine:
        options = {"Threads":3, "Hash":16, "OwnBook":False, "InitialTimeMs":INITIAL}
        if adaptive is not None:
            options["AdaptiveTime"] = adaptive
        engine.configure(options)
        first = engine.play(board, limit, game=game, ponder=True, info=chess.engine.INFO_ALL)
        assert first.move in board.legal_moves
        board.push(first.move)
        assert first.ponder in board.legal_moves
        time.sleep(.8)
        reply = first.ponder if hit else next(m for m in board.legal_moves if m != first.ponder)
        board.push(reply)
        started = time.monotonic()
        response = engine.play(board, limit, game=game, ponder=True, info=chess.engine.INFO_ALL)
        elapsed = time.monotonic()-started
        assert response.move in board.legal_moves
        assert elapsed < 1.6, elapsed
        message = response.info.get("string", "")
        assert message.startswith("adaptive time target ") == (adaptive is True), response.info
        print(json.dumps({"case":"python-chess-clock-ponderhit" if hit else "python-chess-clock-miss",
                          "elapsed_ms":round(elapsed*1000,2),"depth":response.info.get("depth"),
                          "adaptive_enabled": adaptive is True, "info_string":message}),flush=True)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",default="target/release/seirawan-system")
    parser.add_argument("--expect-demo",action="store_true",
                        help="Require the laptop early-stop and extension examples, not portable to very different speeds")
    args=parser.parse_args()
    default_matches_explicit_false(args.binary)
    stable_demo(args.binary,args.expect_demo)
    forced_and_extension(args.binary,args.expect_demo)
    explicit_limits(args.binary)
    stopped_search(args.binary)
    for mode in ("primary","alternate","miss"):
        raw_ponder(args.binary,mode)
    for hit in (True,False):
        python_chess_game(args.binary,hit)
        python_chess_game(args.binary,hit,adaptive=None)
