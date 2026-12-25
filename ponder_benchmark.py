#!/usr/bin/env python3
"""Black-box UCI ponder hit, alternate hit, miss, and clock benchmark."""
import argparse
import json
import queue
import subprocess
import threading
import time
import chess
import chess.engine


class UCI:
    def __init__(self, binary, threads=3):
        self.p = subprocess.Popen([binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, text=True, bufsize=1)
        self.q = queue.Queue()
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()
        self.send("uci")
        self.until("uciok")
        self.send(f"setoption name Threads value {threads}")
        self.send("setoption name Ponder value true")
        self.send("setoption name OwnBook value false")
        self.send("setoption name Hash value 16")
        self.send("isready")
        self.until("readyok")

    def read(self):
        for line in self.p.stdout:
            self.q.put(line.strip())

    def send(self, command):
        self.p.stdin.write(command+"\n")
        self.p.stdin.flush()

    def until(self, prefix, timeout=10):
        deadline=time.monotonic()+timeout
        lines=[]
        while True:
            line=self.q.get(timeout=max(0.001,deadline-time.monotonic()))
            lines.append(line)
            if line.startswith(prefix):
                return lines

    def close(self):
        self.send("quit")
        self.p.wait(timeout=10)

    def position(self, moves):
        self.send("position startpos moves "+" ".join(moves))


def validate(lines, board):
    line=lines[-1].split()
    assert line[0]=="bestmove"
    move=board.parse_uci(line[1])
    assert move in board.legal_moves
    if len(line)>2:
        assert line[2]=="ponder"
        child=board.copy()
        child.push(move)
        assert child.parse_uci(line[3]) in child.legal_moves
    depths=[int(l.split()[2]) for l in lines if l.startswith("info depth ")]
    reused=[int(l.split()[5]) for l in lines if l.startswith("info string ponder reuse depth ")]
    return {"move":move.uci(),"depth":max(depths,default=0),"seed_depth":max(reused,default=0)}


def board_for(moves):
    b=chess.Board()
    for m in moves: b.push_uci(m)
    return b


def run(binary, mode, wait, ms, threads):
    u=UCI(binary,threads)
    moves=["e2e4","e7e5","g1f3","b8c6","f1b5"]
    primary="a7a6"
    limits=f"wtime 300000 btime 300000 winc 3000 binc 3000 movetime {ms}"
    try:
        if mode=="baseline":
            actual=primary
        else:
            u.position(moves+[primary]);u.send("go ponder "+limits)
            lines=u.until("info string ponder branches")
            words=lines[-1].split()
            assert int(words[4])==threads and int(words[6])==threads,lines
            replies=words[8:]
            assert len(set(replies))==threads and replies[0]==primary,lines
            time.sleep(wait)
            assert u.q.empty(), "Engine emitted output without ponderhit/stop"
            if mode=="primary":
                actual=primary
            elif mode=="alternate":
                actual=replies[1]
            else:
                actual=next(m.uci() for m in board_for(moves).legal_moves if m.uci() not in replies)
            if mode!="primary":
                u.send("stop")
                validate(u.until("bestmove"),board_for(moves+[primary]))
        start=time.monotonic()
        if mode=="primary":
            u.send("ponderhit")
        else:
            u.position(moves+[actual]);u.send("go "+limits)
        lines=u.until("bestmove")
        elapsed=time.monotonic()-start
        result=validate(lines,board_for(moves+[actual]))
        assert any(l.startswith(f"info string clock budget {ms} ms") for l in lines), lines
        assert elapsed>=(ms-70)/1000 and elapsed<(ms+250)/1000, (elapsed,lines)
        if mode in ("primary","alternate"): assert result["seed_depth"]>0, lines
        else: assert result["seed_depth"]==0, lines
        result.update(mode=mode,reply=actual,seconds=round(elapsed,4))
        print(json.dumps(result),flush=True)
        return result
    finally:
        u.close()


def forced_reply(binary):
    u=UCI(binary,3)
    try:
        fen="rnb3nr/4q2p/p1BN1kp1/2p2P2/1PN5/2QP4/PP1B1P1P/R4RK1 b - - 8 29"
        board=chess.Board(fen)
        assert board.legal_moves.count()==1
        reply=next(iter(board.legal_moves))
        board.push(reply)
        u.send("setoption name MaxDepth value 1")
        u.send("position fen "+fen+" moves "+reply.uci())
        u.send("go ponder wtime 300000 btime 300000 movetime 350")
        line=u.until("info string ponder branches")[-1]
        assert "branches 1 workers 3" in line, line
        time.sleep(0.15)
        assert u.q.empty(), "Depth-limited ponder returned bestmove prematurely"
        u.send("stop")
        validate(u.until("bestmove"),board)
        print(json.dumps({"forced_reply":reply.uci(),"branches":1,"workers":3}),flush=True)
    finally:
        u.close()


def python_chess_roundtrip(binary,wait,ms):
    # Same integration path as lichess-bot: automatic go ponder, then
    # pondering hit or stop/new position selected by python-chess.
    b=board_for(["e2e4","e7e5","g1f3","b8c6"])
    game=object()
    with chess.engine.SimpleEngine.popen_uci([binary]) as engine:
        engine.configure({"Threads":3,"Hash":16,"OwnBook":False})
        limit=chess.engine.Limit(time=ms/1000)
        first=engine.play(b,limit,game=game,ponder=True)
        assert first.move in b.legal_moves
        b.push(first.move)
        assert first.ponder in b.legal_moves
        time.sleep(wait)
        b.push(first.ponder)
        start=time.monotonic()
        second=engine.play(b,limit,game=game,ponder=True,info=chess.engine.INFO_BASIC)
        elapsed=time.monotonic()-start
        assert second.move in b.legal_moves
        assert elapsed>=(ms-70)/1000 and elapsed<(ms+250)/1000,(elapsed,second)
        print(json.dumps({"python_chess":"ponderhit","seconds":round(elapsed,4),"depth":second.info.get("depth")}),flush=True)


if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary",default="target/release/seirawan-system")
    p.add_argument("--wait",type=float,default=1.0)
    p.add_argument("--ms",type=int,default=350)
    args=p.parse_args()
    for mode in ("baseline","primary","alternate","miss"):
        run(args.binary,mode,args.wait,args.ms,3)
    run(args.binary,"primary",args.wait,args.ms,1)
    forced_reply(args.binary)
    python_chess_roundtrip(args.binary,args.wait,args.ms)
