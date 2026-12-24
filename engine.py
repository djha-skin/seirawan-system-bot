#!/usr/bin/env python3
"""A small, transparent classical chess engine with two evaluation modes."""
from dataclasses import dataclass
import argparse
import threading
import time
import chess

VALUES = {chess.PAWN:100, chess.KNIGHT:320, chess.BISHOP:330,
          chess.ROOK:500, chess.QUEEN:900, chess.KING:0}
MATE = 100000
MODES = ('material', 'four-elements')
HALVES = {chess.WHITE: chess.BB_RANK_5|chess.BB_RANK_6|chess.BB_RANK_7|chess.BB_RANK_8,
          chess.BLACK: chess.BB_RANK_1|chess.BB_RANK_2|chess.BB_RANK_3|chess.BB_RANK_4}


def terms(board, color):
    """Centipawn heuristics, scored independently for either side."""
    force = sum(len(board.pieces(p,color))*v for p,v in VALUES.items())
    # Development matters less after the major/minor pieces disappear.
    phase = min(24, sum(len(board.pieces(p,c))*w
                        for c in chess.COLORS for p,w in
                        ((chess.KNIGHT,1),(chess.BISHOP,1),(chess.ROOK,2),(chess.QUEEN,4))))
    rank = 0 if color else 7
    home = (chess.square(1,rank),chess.square(2,rank),
            chess.square(5,rank),chess.square(6,rank))
    undeveloped = sum(board.piece_type_at(s) in (chess.KNIGHT,chess.BISHOP)
                      and board.color_at(s)==color for s in home)
    king = board.king(color)
    castled = king in (chess.square(2,rank),chess.square(6,rank))
    tempo = (-14*undeveloped+18*int(castled))*phase//24
    # Count influence across the midline, with each piece counted separately.
    space = 3*sum(chess.popcount(board.attacks_mask(s)&HALVES[color]&~board.occupied_co[color])
                  for s in chess.scan_forward(board.occupied_co[color]))
    pawns = board.pieces_mask(chess.PAWN,color)
    enemy = board.pieces_mask(chess.PAWN,not color)
    files = [chess.popcount(pawns & chess.BB_FILES[f]) for f in range(8)]
    structure = -14*sum(max(0,n-1) for n in files)
    islands = sum(v>0 and (f==0 or files[f-1]==0) for f,v in enumerate(files))
    structure -= 5*max(0,islands-1)
    for s in chess.scan_forward(pawns):
        f,r = chess.square_file(s),chess.square_rank(s)
        adjacent = (chess.BB_FILES[f-1] if f else 0)|(chess.BB_FILES[f+1] if f<7 else 0)
        if not (pawns&adjacent):
            structure -= 12
        if chess.BB_PAWN_ATTACKS[not color][s]&pawns:
            structure += 6
        forward = 0
        for rr in (range(r+1,8) if color else range(r-1,-1,-1)):
            forward |= chess.BB_RANKS[rr]
        if not enemy & forward & (adjacent|chess.BB_FILES[f]):
            advancement = r if color else 7-r
            structure += 10+3*advancement*advancement
    return dict(force=force,time=tempo,space=space,pawn_structure=structure)


def evaluate(board,mode):
    if mode=='material':
        return sum((len(board.pieces(p,board.turn))-len(board.pieces(p,not board.turn)))*v
                   for p,v in VALUES.items())
    a,b=terms(board,board.turn),terms(board,not board.turn)
    return sum(a[k]-b[k] for k in a)


class SearchStopped(Exception): pass


@dataclass
class Result:
    move: chess.Move | None
    score: int
    depth: int
    nodes: int


class Search:
    def __init__(self, mode='four-elements', max_depth=8, nodes=None, seconds=None, stop=None):
        if mode not in MODES: raise ValueError(mode)
        self.mode, self.max_depth, self.node_limit = mode,max_depth,nodes
        self.deadline = time.monotonic()+seconds if seconds is not None else float('inf')
        self.stop = stop or threading.Event()
        self.nodes = 0

    def tick(self):
        if self.stop.is_set() or (self.node_limit is not None and self.nodes>=self.node_limit) or time.monotonic()>=self.deadline:
            raise SearchStopped
        self.nodes += 1

    @staticmethod
    def moves(board, prefer=None):
        def priority(m):
            victim = chess.PAWN if board.is_en_passant(m) else board.piece_type_at(m.to_square)
            attacker = board.piece_type_at(m.from_square)
            capture = (10*VALUES[victim]-VALUES[attacker]) if victim else 0
            return (m==prefer, bool(victim or m.promotion), capture+VALUES.get(m.promotion,0), m.uci())
        return sorted(board.legal_moves,key=priority,reverse=True)

    def negamax(self, board, depth, alpha, beta, ply):
        self.tick()
        # The position is terminal before any static evaluator is called.
        moves = self.moves(board) if depth else None
        if not (moves if moves is not None else any(board.legal_moves)):
            return -MATE+ply if board.is_check() else 0
        if board.is_insufficient_material() or board.halfmove_clock>=100 or (board.halfmove_clock>=8 and board.is_repetition(3)):
            return 0
        if depth==0:
            return evaluate(board,self.mode)
        best=-MATE
        for move in moves:
            board.push(move)
            try: score=-self.negamax(board,depth-1,-beta,-alpha,ply+1)
            finally: board.pop()
            best=max(best,score)
            alpha=max(alpha,score)
            if alpha>=beta: break
        return best

    def run(self, board, info=None):
        moves=self.moves(board)
        if not moves: return Result(None,-MATE if board.is_check() else 0,0,0)
        result=Result(moves[0],evaluate(board,self.mode),0,0)
        for depth in range(1,self.max_depth+1):
            try:
                alpha=-MATE
                best=None
                for move in self.moves(board,result.move):
                    board.push(move)
                    try: score=-self.negamax(board,depth-1,-MATE,-alpha,1)
                    finally: board.pop()
                    if best is None or score>alpha:
                        alpha,best=score,move
                result=Result(best,alpha,depth,self.nodes)
                if info: info(result)
                if abs(alpha)>MATE-1000: break
            except SearchStopped:
                break
        return Result(result.move,result.score,result.depth,self.nodes)


def uci(default_mode='four-elements'):
    board=chess.Board()
    mode=default_mode
    max_depth=8
    max_ms=2000
    worker=None
    stop=threading.Event()
    def emit(text): print(text,flush=True)
    def halt():
        nonlocal worker
        if worker is not None:
            stop.set()
            worker.join()
            worker=None
    def think(pos,opts,cancel):
        def info(r):
            score=(f'mate {(MATE-abs(r.score)+1)//2 * (1 if r.score>0 else -1)}'
                   if abs(r.score)>MATE-1000 else f'cp {r.score}')
            emit(f'info depth {r.depth} score {score} nodes {r.nodes} pv {r.move.uci()}')
        try:
            r=Search(mode,opts['depth'],opts.get('nodes'),opts.get('seconds'),cancel).run(pos,info)
            emit('bestmove '+(r.move.uci() if r.move else '0000'))
        except Exception:
            # A valid emergency move is preferable to a crashed protocol.
            move=next(iter(pos.legal_moves),None)
            emit('bestmove '+(move.uci() if move else '0000'))
    for line in iter(input_line,''):
        parts=line.strip().split()
        if not parts: continue
        cmd=parts[0]
        if cmd=='uci':
            emit('id name Seirawan System')
            emit('id author Daniel Haskin')
            emit('option name EvalMode type combo default '+default_mode+' var material var four-elements')
            emit('option name MaxDepth type spin default 8 min 1 max 12')
            emit('option name MaxTimeMs type spin default 2000 min 20 max 60000')
            emit('uciok')
        elif cmd=='isready': emit('readyok')
        elif cmd=='setoption' and 'name' in parts and 'value' in parts:
            halt()
            k=parts[2:parts.index('value')]
            v=' '.join(parts[parts.index('value')+1:])
            if k==['EvalMode'] and v in MODES: mode=v
            elif k==['MaxDepth'] and v.isdigit(): max_depth=max(1,min(12,int(v)))
            elif k==['MaxTimeMs'] and v.isdigit(): max_ms=max(20,min(60000,int(v)))
        elif cmd=='ucinewgame':
            halt();board=chess.Board()
        elif cmd=='position':
            halt()
            try:
                j=parts.index('moves') if 'moves' in parts else len(parts)
                p=chess.Board() if parts[1]=='startpos' else chess.Board(' '.join(parts[2:j]))
                for m in parts[j+1:]: p.push_uci(m)
                board=p
            except (ValueError,IndexError): emit('info string invalid position')
        elif cmd=='go':
            halt()
            vals={parts[i]:int(parts[i+1]) for i in range(1,len(parts)-1) if parts[i+1].isdigit()}
            prefix='w' if board.turn else 'b'
            ms=max_ms
            if 'movetime' in vals: ms=min(ms,vals['movetime'])
            elif prefix+'time' in vals:
                remaining=vals[prefix+'time']
                ms=min(ms,max(20,remaining//25+vals.get(prefix+'inc',0)//2),max(20,remaining-120))
            explicit_depth = 'depth' in vals or 'nodes' in vals
            secs=None if explicit_depth and 'movetime' not in vals and prefix+'time' not in vals else max(0.01,ms/1000-0.02)
            opts=dict(depth=min(max_depth,max(1,vals.get('depth',max_depth))),nodes=vals.get('nodes'),seconds=secs)
            stop=threading.Event()
            worker=threading.Thread(target=think,args=(board.copy(),opts,stop),daemon=True);worker.start()
        elif cmd=='stop': halt()
        elif cmd=='quit': halt();break
    halt()


def input_line():
    try: return input()
    except EOFError: return ''


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--eval',choices=MODES,default='four-elements')
    uci(parser.parse_args().eval)
