#!/usr/bin/env python3
"""A small, transparent classical chess engine with transparent evaluation modes."""
from dataclasses import dataclass
import argparse
import threading
import time
import chess

VALUES = {chess.PAWN:100, chess.KNIGHT:320, chess.BISHOP:330,
          chess.ROOK:500, chess.QUEEN:900, chess.KING:0}
MATE = 100000
MODES = ('material', 'four-elements', 'five-elements')
HALVES = {chess.WHITE: chess.BB_RANK_5|chess.BB_RANK_6|chess.BB_RANK_7|chess.BB_RANK_8,
          chess.BLACK: chess.BB_RANK_1|chess.BB_RANK_2|chess.BB_RANK_3|chess.BB_RANK_4}
ADJACENT_FILES = tuple((chess.BB_FILES[f-1] if f else 0)|(chess.BB_FILES[f+1] if f<7 else 0) for f in range(8))
PASSED_MASKS = {color: tuple(
    (ADJACENT_FILES[chess.square_file(s)]|chess.BB_FILES[chess.square_file(s)]) &
    sum(chess.BB_RANKS[r] for r in (range(chess.square_rank(s)+1,8) if color else range(chess.square_rank(s)-1,-1,-1)))
    for s in chess.SQUARES) for color in chess.COLORS}
ATTACK_WEIGHTS = {chess.PAWN:4,chess.KNIGHT:6,chess.BISHOP:6,chess.ROOK:8,chess.QUEEN:10,chess.KING:0}
CACHE_LIMIT = 32768
DEFAULT_TIME_MS = 60000
DEFAULT_UNTIMED_MS = 2000
CLOCK_RESERVE_MS = 120
SEARCH_RESERVE_MS = 20
Q_CAPTURE_PLIES = 6
Q_HARD_PLIES = 8



def pawn_structure_score(board,color):
    pawns = board.pieces_mask(chess.PAWN,color)
    enemy = board.pieces_mask(chess.PAWN,not color)
    files = [chess.popcount(pawns & chess.BB_FILES[f]) for f in range(8)]
    structure = -14*sum(max(0,n-1) for n in files)
    islands = sum(v>0 and (f==0 or files[f-1]==0) for f,v in enumerate(files))
    structure -= 5*max(0,islands-1)
    for s in chess.scan_forward(pawns):
        f,r = chess.square_file(s),chess.square_rank(s)
        adjacent = ADJACENT_FILES[f]
        if not (pawns&adjacent):
            structure -= 12
        if chess.BB_PAWN_ATTACKS[not color][s]&pawns:
            structure += 6
        if not enemy & PASSED_MASKS[color][s]:
            advancement = r if color else 7-r
            structure += 10+3*advancement*advancement
    return structure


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
    structure = pawn_structure_score(board,color)
    return dict(force=force,time=tempo,space=space,pawn_structure=structure)


# V2 deliberately leaves the original four-elements evaluation and search untouched.
# The weights are ours, not numerical recommendations from Seirawan.
def phase_of(board, color):
    return min(12, sum(chess.popcount(board.pieces_mask(p,color))*w for p,w in
                      ((chess.KNIGHT,1),(chess.BISHOP,1),(chess.ROOK,2),(chess.QUEEN,4))))


def space_count(board, color, attacks=None):
    """Seirawan counts attacks into the opposing half, including repeated
    attacks and defended friendly pieces. Occupying a square alone isn't control.
    """
    attack = board.attacks_mask if attacks is None else attacks.__getitem__
    return sum(chess.popcount(attack(s)&HALVES[color])
               for s in chess.scan_forward(board.occupied_co[color]))


def development_count(board, color):
    """Useful deployment proxy, not a count of all moves actually made.

    Count minor pieces brought off the home rank, central pawn development,
    and castling (king and rook deployment in a single move). No credit for a captured piece or repeated knight moves; an early queen
    sortie while minor pieces remain home loses development units.
    """
    rank = 0 if color else 7
    home = chess.BB_RANKS[rank]
    minors = board.pieces_mask(chess.KNIGHT,color)|board.pieces_mask(chess.BISHOP,color)
    units = 2*chess.popcount(minors&~home)
    # A queen excursion before the minor pieces deploy consumes useful time.
    # No penalty once all surviving minors are off the home rank.
    if board.pieces_mask(chess.QUEEN,color)&~home:
        units -= 2*chess.popcount(minors&home)
    # A vacated central starting square only counts if a surviving pawn
    # actually occupies that file farther forward (not simply captured).
    pawn_home = 1 if color else 6
    pawns = board.pieces_mask(chess.PAWN,color)
    for file in (3,4):
        if not pawns & chess.BB_SQUARES[chess.square(file,pawn_home)] and pawns&chess.BB_FILES[file]:
            units += 1
    king = board.king(color)
    if king in (chess.square(2,rank),chess.square(6,rank)):
        rook_file = 3 if chess.square_file(king)==2 else 5
        if board.piece_at(chess.square(rook_file,rank))==chess.Piece(chess.ROOK,color):
            units += 2
    return units


def king_safety(board, color, attacks=None, enemy_phase=None):
    """Pawn cover and enemy pressure near the current king, faded when the
    opponent's attacking pieces disappear. Center pawn development is not
    penalized as strongly as opening the flank shelter of a castled king.
    """
    king=board.king(color)
    if king is None:
        return 0
    phase=phase_of(board,not color) if enemy_phase is None else enemy_phase
    if not phase:
        return 0
    file,rank=chess.square_file(king),chess.square_rank(king)
    step=1 if color else -1
    pawns=board.pieces_mask(chess.PAWN,color)
    shelter=0
    for f in range(max(0,file-1),min(8,file+2)):
        near=chess.BB_SQUARES[chess.square(f,rank+step)] if 0<=rank+step<8 else 0
        far=chess.BB_SQUARES[chess.square(f,rank+2*step)] if 0<=rank+2*step<8 else 0
        if pawns&near:
            continue
        shelter += 10 if pawns&far else 24
        if not pawns&chess.BB_FILES[f]:
            shelter += 10
    if 3<=file<=4 and rank==(0 if color else 7):
        shelter//=2
    zone=chess.BB_KING_ATTACKS[king]|chess.BB_SQUARES[king]
    pressure=0
    attack = board.attacks_mask if attacks is None else attacks.__getitem__
    for square in chess.scan_forward(board.occupied_co[not color]):
        hits=attack(square)&zone
        if hits:
            pressure += ATTACK_WEIGHTS[board.piece_type_at(square)]*chess.popcount(hits)
    return -((shelter+pressure)*phase//12)


def relative_terms(board, color):
    """Signed centipawn contributions: advantage over the opponent.

    Force keeps standard material difference and adds a bounded proportional
    advantage (the same extra pawn matters more after exchanging pieces).
    Space uses the difference as a fraction of total influence with a small
    denominator floor, so tiny endgame counts don't dominate. Time, pawn
    structure and king safety are direct signed differences in useful units.
    """
    own=sum(chess.popcount(board.pieces_mask(p,color))*v for p,v in VALUES.items())
    enemy=sum(chess.popcount(board.pieces_mask(p,not color))*v for p,v in VALUES.items())
    delta=own-enemy
    own_phase,enemy_phase=phase_of(board,color),phase_of(board,not color)
    phase=own_phase+enemy_phase
    attacks={sq:board.attacks_mask(sq) for sq in chess.scan_forward(board.occupied)}
    space,other_space=space_count(board,color,attacks),space_count(board,not color,attacks)
    return dict(
        force=delta+round(100*delta/(own+enemy+100)),
        time=round(7*(development_count(board,color)-development_count(board,not color))*phase/24),
        space=round(100*(space-other_space)/(space+other_space+12)),
        pawn_structure=pawn_structure_score(board,color)-pawn_structure_score(board,not color),
        king_safety=king_safety(board,color,attacks,enemy_phase)-king_safety(board,not color,attacks,own_phase),
    )


def evaluate(board,mode):
    if mode=='material':
        return sum((len(board.pieces(p,board.turn))-len(board.pieces(p,not board.turn)))*v
                   for p,v in VALUES.items())
    if mode=='five-elements':
        return sum(relative_terms(board,board.turn).values())
    a,b=terms(board,board.turn),terms(board,not board.turn)
    return sum(a[k]-b[k] for k in a)


class CheckDetector:
    """Exact checks for legal standard moves, reusing king rays per node.

    Most moves cannot give check: a direct check must land on an appropriate
    king attack ray/mask; a discovered check must move the first friendly
    blocker on a ray with our slider behind it. Only those rare discovered or
    blocked direct checks need hypothetical occupancy. Special two-piece moves
    use python-chess's reference method.
    """
    def __init__(self,board):
        self.board=board
        self.color=board.turn
        self.king=board.king(not self.color)
        self.discovered=0
        if self.king is None:
            return
        k=self.king
        self.own=board.occupied_co[self.color]
        self.rooks=(board.rooks|board.queens)&self.own
        self.bishops=(board.bishops|board.queens)&self.own
        self.orth,self.diag=self.rays(board.occupied)
        self.orth_empty,self.diag_empty=self.rays(0)
        self.visible=self.orth|self.diag
        self.pawn=chess.BB_PAWN_ATTACKS[not self.color][k]
        self.knight=chess.BB_KNIGHT_ATTACKS[k]
        self.king_mask=chess.BB_KING_ATTACKS[k]
        for square in chess.scan_forward(self.visible&self.own):
            origin=chess.BB_SQUARES[square]
            orth,diag=self.rays(board.occupied&~origin)
            if (orth&self.rooks&~origin) or (diag&self.bishops&~origin):
                self.discovered|=origin
    def rays(self,occupied):
        k=self.king
        return (chess.BB_RANK_ATTACKS[k][chess.BB_RANK_MASKS[k]&occupied]|
                chess.BB_FILE_ATTACKS[k][chess.BB_FILE_MASKS[k]&occupied],
                chess.BB_DIAG_ATTACKS[k][chess.BB_DIAG_MASKS[k]&occupied])
    def checks(self,move,piece=None):
        if self.king is None:
            return False
        b=self.board
        piece=b.piece_type_at(move.from_square) if piece is None else piece
        if (piece==chess.KING and b.is_castling(move)) or (piece==chess.PAWN and b.is_en_passant(move)):
            return b.gives_check(move)
        origin=chess.BB_SQUARES[move.from_square]
        dest=chess.BB_SQUARES[move.to_square]
        piece=move.promotion or piece
        if piece==chess.PAWN: direct=self.pawn; empty=direct
        elif piece==chess.KNIGHT: direct=self.knight; empty=direct
        elif piece==chess.BISHOP: direct=self.diag; empty=self.diag_empty
        elif piece==chess.ROOK: direct=self.orth; empty=self.orth_empty
        elif piece==chess.QUEEN: direct=self.visible; empty=self.orth_empty|self.diag_empty
        else: direct=self.king_mask; empty=direct
        if direct&dest:
            return True
        # The moving piece might itself unblock its direct ray, or uncover
        # another piece. Re-test only when that is geometrically possible.
        if not (self.discovered&origin or (self.visible&origin and empty&dest)):
            return False
        orth,diag=self.rays((b.occupied&~origin)|dest)
        if (orth&self.rooks&~origin) or (diag&self.bishops&~origin):
            return True
        return bool((orth if piece==chess.ROOK else diag if piece==chess.BISHOP else orth|diag if piece==chess.QUEEN else 0)&dest)


def gives_check_fast(board,move):
    """Convenient exact detector for a single legal move."""
    return CheckDetector(board).checks(move)


class SearchStopped(Exception): pass


@dataclass
class Result:
    move: chess.Move | None
    score: int
    depth: int
    nodes: int


class Search:
    def __init__(self, mode='four-elements', max_depth=8, nodes=None, seconds=None, stop=None, cache=True, quiescence=True):
        if mode not in MODES: raise ValueError(mode)
        self.mode, self.max_depth, self.node_limit = mode,max_depth,nodes
        self.deadline = time.monotonic()+seconds if seconds is not None else float('inf')
        self.stop = stop or threading.Event()
        self.nodes = 0
        self.cache = cache
        self.use_quiescence = quiescence
        self.qnodes = 0
        self.evaluation_cache = {}
        self.preferred_moves = {}
        self.killers = {}
        self.history = {}

    @staticmethod
    def position_key(board):
        # Every input to the static evaluator is represented here. Castling
        # and en passant state are added separately to move-ordering keys.
        return (board.pawns,board.knights,board.bishops,board.rooks,board.queens,
                board.kings,board.occupied_co[chess.WHITE],board.occupied_co[chess.BLACK],board.turn)

    def static_score(self,board):
        if not self.cache:
            return evaluate(board,self.mode)
        key=self.position_key(board)
        value=self.evaluation_cache.get(key)
        if value is None:
            value=evaluate(board,self.mode)
            if len(self.evaluation_cache)<CACHE_LIMIT:
                self.evaluation_cache[key]=value
        return value

    def tick(self):
        if self.stop.is_set() or (self.node_limit is not None and self.nodes>=self.node_limit) or time.monotonic()>=self.deadline:
            raise SearchStopped
        self.nodes += 1

    def moves(self,board,prefer=None,ply=0,legal_moves=None):
        """Previously preferred move, checks, captures/promotions, killers, history.

        Cutoff knowledge changes only ordering, never the positional score.
        """
        killers=self.killers.get(ply,()) if self.cache else ()
        color=board.turn
        detector=CheckDetector(board)
        def priority(m):
            victim = chess.PAWN if board.is_en_passant(m) else board.piece_type_at(m.to_square)
            piece=board.piece_type_at(m.from_square)
            capture = (10*VALUES[victim]-VALUES[piece]) if victim else 0
            checking=detector.checks(m,piece)
            tactical=bool(checking or victim or m.promotion)
            killer=(len(killers)-killers.index(m)) if not tactical and m in killers else 0
            history=self.history.get((color,m),0) if self.cache and not tactical else 0
            return (m==prefer,checking,tactical,capture+VALUES.get(m.promotion,0),killer,history,m.uci())
        return sorted(board.legal_moves if legal_moves is None else legal_moves,key=priority,reverse=True)

    def remember_cutoff(self,board,move,ply,depth):
        if not self.cache or move.promotion or board.is_capture(move):
            return
        old=self.killers.get(ply,())
        self.killers[ply]=(move,)+tuple(x for x in old if x!=move)[:1]
        key=board.turn,move
        self.history[key]=min(1000000,self.history.get(key,0)+depth*depth)

    def tactical_moves(self,board,ply):
        """Legal captures (including en passant), quiet promotions, or all evasions if checked."""
        if board.is_check():
            return self.moves(board,ply=ply)
        candidates=list(board.generate_legal_captures())
        promotion_rank=chess.BB_RANK_7 if board.turn else chess.BB_RANK_2
        final_rank=chess.BB_RANK_8 if board.turn else chess.BB_RANK_1
        pawns=board.pieces_mask(chess.PAWN,board.turn)&promotion_rank
        if pawns:
            candidates.extend(board.generate_legal_moves(from_mask=pawns,to_mask=final_rank&~board.occupied))
        return self.moves(board,ply=ply,legal_moves=candidates) if candidates else []

    def qsearch(self,board,alpha,beta,ply,qply=0,counted=False):
        """Resolve immediate exchanges before calling the unchanged evaluator.

        Every extra node shares the main time and node limit. Stand pat is
        legal only when not checked. Six tactical plies plus up to two more
        check evasions bound work; the final hard cutoff is a safety guard.
        """
        if not counted:
            self.tick()
            if not any(board.legal_moves):
                return -MATE+ply if board.is_check() else 0
            if board.is_insufficient_material() or board.halfmove_clock>=100 or (board.halfmove_clock>=8 and board.is_repetition(3)):
                return 0
        self.qnodes+=1
        checked=board.is_check()
        if qply>=Q_HARD_PLIES:
            return self.static_score(board)
        if checked:
            best=-MATE
        else:
            best=self.static_score(board)
            if best>=beta or qply>=Q_CAPTURE_PLIES:
                return best
            alpha=max(alpha,best)
        for move in self.tactical_moves(board,ply):
            board.push(move)
            try: score=-self.qsearch(board,-beta,-alpha,ply+1,qply+1)
            finally: board.pop()
            best=max(best,score)
            alpha=max(alpha,score)
            if alpha>=beta:
                break
        return best

    def negamax(self, board, depth, alpha, beta, ply):
        self.tick()
        # The position is terminal before any static evaluator is called.
        # Cache move ordering, not minimax scores: repetition and the
        # fifty-move rule depend on game history, which is checked normally.
        key = self.position_key(board)+(board.castling_rights,board.ep_square) if depth and self.cache else None
        moves = self.moves(board,self.preferred_moves.get(key),ply) if depth else None
        if not (moves if moves is not None else any(board.legal_moves)):
            return -MATE+ply if board.is_check() else 0
        if board.is_insufficient_material() or board.halfmove_clock>=100 or (board.halfmove_clock>=8 and board.is_repetition(3)):
            return 0
        if depth==0:
            return self.qsearch(board,alpha,beta,ply,counted=True) if self.use_quiescence else self.static_score(board)
        best=-MATE
        best_move=None
        for move in moves:
            board.push(move)
            try: score=-self.negamax(board,depth-1,-beta,-alpha,ply+1)
            finally: board.pop()
            if best_move is None or score>best:
                best,best_move=score,move
            alpha=max(alpha,score)
            if alpha>=beta:
                self.remember_cutoff(board,move,ply,depth)
                break
        if key is not None and best_move is not None and (key in self.preferred_moves or len(self.preferred_moves)<CACHE_LIMIT):
            self.preferred_moves[key]=best_move
        return best

    def run(self, board, info=None):
        moves=self.moves(board)
        if not moves: return Result(None,-MATE if board.is_check() else 0,0,0)
        result=Result(moves[0],self.static_score(board),0,0)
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


def clock_budget_ms(initial_ms, increment_ms, move_number, remaining_ms=None,
                    cap_ms=DEFAULT_TIME_MS, explicit_ms=None):
    """Daniel's per-game ceiling: (base + 60 increments)/60 for moves
    1–60; afterward one increment. With no increment, base/100 always.
    UCI movetime, the optional hard cap, and actual remaining clock may
    only lower the ceiling; the final reserve is applied by the caller.
    """
    if initial_ms is None:
        budget=explicit_ms if explicit_ms is not None else DEFAULT_UNTIMED_MS
    elif increment_ms>0:
        budget=initial_ms//60+increment_ms if move_number<=60 else increment_ms
    else:
        budget=initial_ms//100
    budget=min(budget,cap_ms)
    if explicit_ms is not None:
        budget=min(budget,explicit_ms)
    if remaining_ms is not None:
        budget=min(budget,max(0,remaining_ms-CLOCK_RESERVE_MS))
    return max(0,budget)


def uci(default_mode='four-elements'):
    board=chess.Board()
    mode=default_mode
    quiescence=True
    max_depth=8
    max_ms=DEFAULT_TIME_MS
    configured_initial_ms=-1
    configured_increment_ms=-1
    observed_initial_ms=None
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
            r=Search(mode,opts['depth'],opts.get('nodes'),opts.get('seconds'),cancel,quiescence=opts['quiescence']).run(pos,info)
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
            emit('option name EvalMode type combo default '+default_mode+' var material var four-elements var five-elements')
            emit('option name MaxDepth type spin default 8 min 1 max 12')
            emit('option name Quiescence type check default true')
            emit('option name MaxTimeMs type spin default 60000 min 20 max 60000')
            emit('option name InitialTimeMs type spin default -1 min -1 max 86400000')
            emit('option name IncrementMs type spin default -1 min -1 max 3600000')
            emit('uciok')
        elif cmd=='isready': emit('readyok')
        elif cmd=='setoption' and 'name' in parts and 'value' in parts:
            halt()
            k=parts[2:parts.index('value')]
            v=' '.join(parts[parts.index('value')+1:])
            if k==['EvalMode'] and v in MODES: mode=v
            elif k==['MaxDepth'] and v.isdigit(): max_depth=max(1,min(12,int(v)))
            elif k==['Quiescence'] and v.lower() in ('true','false'): quiescence=v.lower()=='true'
            elif k==['MaxTimeMs'] and v.isdigit(): max_ms=max(20,min(60000,int(v)))
            elif k==['InitialTimeMs'] and (v.isdigit() or v=='-1'): configured_initial_ms=max(-1,min(86400000,int(v)))
            elif k==['IncrementMs'] and (v.isdigit() or v=='-1'): configured_increment_ms=max(-1,min(3600000,int(v)))
        elif cmd=='ucinewgame':
            halt();board=chess.Board();observed_initial_ms=None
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
            remaining=vals.get(prefix+'time')
            # Standard UCI does not convey starting time explicitly. The
            # bridge sets InitialTimeMs/IncrementMs from gameFull metadata,
            # including games resumed after move 1. Generic GUIs fall back
            # to the first observed clock (which may be an underestimate).
            if remaining is not None and observed_initial_ms is None:
                observed_initial_ms=remaining
            initial=configured_initial_ms if configured_initial_ms>=0 else observed_initial_ms
            increment=vals.get(prefix+'inc',max(0,configured_increment_ms))
            ms=clock_budget_ms(initial,increment,board.fullmove_number,remaining,max_ms,vals.get('movetime'))
            explicit_depth = 'depth' in vals or 'nodes' in vals
            secs=None if explicit_depth and 'movetime' not in vals and remaining is None else max(0, (ms-SEARCH_RESERVE_MS)/1000)
            if secs is not None:
                emit(f'info string clock budget {ms} ms; move {board.fullmove_number}; base {initial or 0} ms; increment {increment} ms')
            opts=dict(depth=min(max_depth,max(1,vals.get('depth',max_depth))),nodes=vals.get('nodes'),seconds=secs,quiescence=quiescence)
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
