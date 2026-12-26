"""Protocol smoke against the real UCI executable. Python standard library only."""
import argparse
import queue
import re
import subprocess
import threading
import time

class Engine:
    def __init__(self, binary, *args):
        self.p = subprocess.Popen([binary, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  text=True, bufsize=1)
        self.events = queue.Queue()
        threading.Thread(target=lambda: [self.events.put(l.strip()) for l in self.p.stdout],
                         daemon=True).start()
    def send(self, command):
        self.p.stdin.write(command + "\n")
        self.p.stdin.flush()
    def until(self, prefix, timeout=30):
        lines = []
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            line = self.events.get(timeout=max(0.001, end - time.monotonic()))
            lines.append(line)
            if line.startswith(prefix):
                return lines
        raise AssertionError((prefix, lines))
    def go(self, command):
        self.send(command)
        return self.until("bestmove ")
    def close(self):
        self.send("quit")
        self.p.wait(timeout=30)

def last_score(lines):
    return [line.split(" score ")[1].split(" nodes ")[0] for line in lines
            if line.startswith("info depth ")][-1]

def test_launch_modes(binary):
    normal, analysis = Engine(binary), Engine(binary, "analysis")
    legacy = Engine(binary, "--eval", "seirawan")
    try:
        for e, expected in ((normal, "false"), (analysis, "true"), (legacy, "false")):
            e.send("uci")
            info = e.until("uciok")
            assert f"option name UCI_AnalyseMode type check default {expected}" in info, info
            assert "option name EvalTrace type check default false" in info
            assert "option name MultiPV type spin default 1 min 1 max 218" in info
            e.send("position startpos")
            lines = e.go("go depth 2")
            assert any(l.startswith("info depth 2 ") for l in lines), lines
            assert any(l.startswith("info depth 2 multipv 1 ") for l in lines) == (expected == "true"), lines
            assert not any(l.startswith("info string eval") for l in lines), lines
        analysis.send("setoption name UCI_AnalyseMode value false")
        lines = analysis.go("go depth 2")
        assert any(l.startswith("info depth 2 ") for l in lines), lines
        assert not any(l.startswith("info depth 2 multipv ") for l in lines), lines
        fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"
        for flag in ("--score", "--terms"):
            out = subprocess.check_output([binary, flag, "seirawan", fen], text=True)
            assert out.strip(), (flag, out)
        print("Single binary CLI analysis subcommand, mutable option, legacy flags and ordinary defaults passed")
    finally:
        normal.close(); analysis.close(); legacy.close()

def run(binary, baseline):
    test_launch_modes(binary)
    e = Engine(binary)
    try:
        e.send("uci")
        assert "option name MultiPV type spin default 1 min 1 max 218" in e.until("uciok")
        e.send("isready")
        e.until("readyok")
        e.send("position startpos")
        e.send("eval")
        line = e.until("info string eval static-root")[-1]
        values = [int(v) for v in re.findall(r"=(-?\d+)", line)]
        assert sum(values[:5]) == values[-1], line
        e.send("setoption name MultiPV value 3")
        e.send("setoption name EvalTrace value true")
        lines = e.go("go depth 3")
        final = [l for l in lines if l.startswith("info depth 3 multipv ")]
        assert len(final) == 3, lines
        assert len({l.split(" pv ")[1].split()[0] for l in final}) == 3
        assert len([l for l in lines if l.startswith("info string eval depth 3")]) == 3
        assert lines[-1].split()[1] == final[0].split(" pv ")[1].split()[0]
        e.send("setoption name MultiPV value 5")
        lines = e.go("go searchmoves e2e4 d2d4 depth 2")
        assert lines[-1].split()[1] in {"e2e4","d2d4"}
        assert {l.split(" pv ")[1].split()[0] for l in lines if l.startswith("info depth 2 multipv ")} == {"e2e4","d2d4"}
        assert e.go("go depth 2 searchmoves e2e5")[-1] == "bestmove 0000"
        e.send("position fen r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1")
        assert e.go("go depth 2 searchmoves e1h1")[-1] == "bestmove e1g1"
        e.send("position startpos")
        e.send("setoption name MultiPV value 1")
        e.send("setoption name MaxDepth value 2")
        e.send("go infinite")
        e.until("info depth 2 multipv 1")
        time.sleep(.15)
        pending = []
        while not e.events.empty():
            pending.append(e.events.get_nowait())
        assert not any(l.startswith("bestmove ") for l in pending), pending
        e.send("stop")
        e.until("bestmove ")
        e.send("setoption name UCI_AnalyseMode value true")
        assert e.go("go movetime 50")[-1].startswith("bestmove ")
        assert e.go("go nodes 120")[-1].startswith("bestmove ")
        e.send("position fen 7k/6Q1/6K1/8/8/8/8/8 b - - 0 1")
        assert e.go("go depth 2")[-1] == "bestmove 0000"
        print("UCI analysis protocol smoke passed")
    finally:
        e.close()
    if baseline:
        a, b = Engine(binary), Engine(baseline)
        try:
            for fen in ("startpos", "fen r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
                        "startpos moves e2e4 e7e5 g1f3"):
                for x in (a,b):
                    x.send("ucinewgame")
                    x.send("position " + fen)
                aa, bb = a.go("go depth 4"), b.go("go depth 4")
                assert aa[-1] == bb[-1] and last_score(aa) == last_score(bb), (aa,bb)
            print("Unchanged ordinary search vs v0.19 on three positions")
        finally:
            a.close(); b.close()

if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("binary", nargs="?", default="target/release/seirawan-system")
    p.add_argument("--baseline")
    args = p.parse_args()
    run(args.binary, args.baseline)
