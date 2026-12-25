#!/usr/bin/env python3
"""Compare static and UCI search choices in the Tomasdfgh queenless ending."""
import argparse,json,pathlib,time
import chess,chess.engine
from subprocess import check_output

# Black-to-move snapshots from https://lichess.org/game/87Tk1lti.
GAME = [
 (24,"1k2r3/ppp1np2/2p3p1/r3P1Bp/5P2/3B3R/PPP2K2/R7 b - - 0 24","Nd5"),
 (25,"1k2r3/ppp2p2/2p3p1/r2nP1Bp/5P2/P2B3R/1PP2K2/R7 b - - 0 25","Ra4"),
 (27,"1k2r3/ppp2p2/2p3p1/3nP1Bp/3r1P1R/P2B4/1PP2K2/4R3 b - - 4 27","a6"),
 (29,"1k2r3/1pp2p2/p1p3p1/3nP1Bp/4BP1R/P7/1PP2K2/8 b - - 0 29","Ka8"),
 (30,"k3r3/1pp2p2/p1p3p1/3nP1Bp/4BP2/P7/1PP2K2/7R b - - 2 30","Nb6"),
 (31,"k3r3/1pp2p2/pnp3p1/4P1Bp/4BP2/PP6/2P2K2/7R b - - 0 31","Nd5"),
 (32,"k3r3/1pp2p2/p1p3p1/3nP1Bp/2P1BP2/PP6/5K2/7R b - - 0 32","Nc3"),
 (33,"k3r3/1pp2p2/p1p3p1/4P1Bp/2P2P2/PPn2B2/5K2/7R b - - 2 33","f5"),
 (34,"k3r3/1pp5/p1p3p1/4PpBp/2P2P2/PPn1KB2/8/7R b - - 1 34","Re6"),
 (35,"k7/1pp5/p1p1r1p1/4PpBp/2P2P2/PPnK1B2/8/7R b - - 3 35","Ne4"),
 (37,"k7/1pp5/p1p1r1p1/4P1Bp/2P1KP2/PP6/8/7R b - - 0 37","Re8"),
 (39,"k3r3/1pp5/p1p5/4PKBp/2P5/PP6/8/7R b - - 0 39","Rf8+"),
 (41,"k3r3/1pp5/p1p2B2/4PK1R/2P5/PP6/8/8 b - - 0 41","Kb8"),
]

def score_terms(binary, board):
    line=check_output([binary,"--terms","seirawan",board.fen()],text=True).strip()
    # Our positions are black-to-move. Scores of a child are for White, so
    # show all alternatives consistently from Black's perspective.
    return {k:(int(v) if board.turn==chess.BLACK else -int(v)) for k,v in (x.split("=") for x in line.split())}

def run(args):
    rows=[]
    binaries={"before":args.before,"after":args.after}
    with chess.engine.SimpleEngine.popen_uci([args.before]) as old,chess.engine.SimpleEngine.popen_uci([args.after]) as new:
        engines={"before":old,"after":new}
        for eng in engines.values():
            eng.configure({"Threads":args.threads,"Hash":16,"OwnBook":False,"AdaptiveTime":False,"MaxDepth":12})
        for move,fen,played in GAME:
            if args.moves and move not in args.moves: continue
            b=chess.Board(fen)
            row={"move":move,"fen":fen,"actual":played,"static_king_alternatives":{}}
            for m in b.legal_moves:
                if b.piece_type_at(m.from_square)!=chess.KING and b.san(m)!=played: continue
                child=b.copy();child.push(m)
                row["static_king_alternatives"][b.san(m)]={k:score_terms(v,child) for k,v in binaries.items()}
            for k in (("before","after") if move%2 else ("after","before")):
                eng=engines[k];started=time.monotonic()
                lim=chess.engine.Limit(time=args.seconds) if args.seconds is not None else chess.engine.Limit(depth=args.depth)
                info=eng.analyse(b,lim,game=object())
                m=info["pv"][0]
                assert m in b.legal_moves
                row[k]={"chosen":b.san(m),"score":info["score"].black().score(mate_score=100000),
                        "depth":info["depth"],"nodes":info["nodes"],"wall":round(time.monotonic()-started,3)}
            rows.append(row)
            print(json.dumps(row),flush=True)
    args.out.parent.mkdir(parents=True,exist_ok=True)
    args.out.write_text(json.dumps(rows,indent=2)+"\n")
if __name__=="__main__":
 p=argparse.ArgumentParser(description=__doc__)
 p.add_argument("--before",required=True)
 p.add_argument("--after",default="target/release/seirawan-system")
 p.add_argument("--moves",type=int,nargs="*")
 p.add_argument("--depth",type=int,default=7)
 p.add_argument("--seconds",type=float)
 p.add_argument("--threads",type=int,default=1)
 p.add_argument("--out",type=pathlib.Path,required=True)
 run(p.parse_args())
