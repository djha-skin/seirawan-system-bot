"""Static Force candidates: fixed lists or occupancy-only x-ray arithmetic.
No legal moves played, no game tree, one cheapest available capture per turn.
"""
import chess
V={chess.PAWN:100,chess.KNIGHT:300,chess.BISHOP:300,chess.ROOK:500,chess.QUEEN:900,chess.KING:100000}
def mask(b,color,target,occ,king_legal=False):
    a=b.attackers_mask(color,target,occ)&occ
    if king_legal:return a
    k=b.king(color)
    if k is None or not occ & chess.BB_SQUARES[k]:return a
    # Pins can disappear or arise when an exchange vacates a square.
    for sq in chess.scan_forward(a & ~chess.BB_SQUARES[k]):
        ray=chess.ray(k,sq)
        if not ray or ray&chess.BB_SQUARES[target]:continue
        sqb=chess.BB_SQUARES[sq]
        # Need an enemy line piece collinear with king/candidate, and only
        # this candidate in the interior. Target occupancy remains a blocker.
        diagonal=abs(chess.square_file(k)-chess.square_file(sq))==abs(chess.square_rank(k)-chess.square_rank(sq))
        snipers=(b.bishops|b.queens) if diagonal else (b.rooks|b.queens)
        for enemy in chess.scan_forward(snipers&b.occupied_co[not color]&occ&ray):
            if chess.between(k,enemy)&occ==sqb:
                a &= ~sqb;break
    return a
def least(b,a):
    for kinds in ((chess.PAWN,),(chess.KNIGHT,chess.BISHOP),(chess.ROOK,),(chess.QUEEN,),(chess.KING,)):
        group=0
        for k in kinds:group|=b.pieces_mask(k,True)|b.pieces_mask(k,False)
        m=a&group
        if m:return next(chess.scan_forward(m))
    return None
def xray_exchange(b,target,allow_promotion=True):
    victim=b.piece_type_at(target); us=b.turn; occ=b.occupied
    if not victim or victim==chess.KING:return 0
    # Neutral piece identities at the target are irrelevant to attacks on it.
    # Its occupancy stays set while participants' origins are vacated.
    scores=[]; first=True
    checked=b.is_check()
    double=checked and len(b.checkers())>1
    while True:
        a=mask(b,us,target,occ)
        if first and double:a &= b.kings
        if not a:break
        sq=least(b,a)
        if sq is None:break
        piece=b.piece_type_at(sq); nxt=occ&~chess.BB_SQUARES[sq]
        if piece==chess.KING:
            # Geometric attacks including pinned pieces make king capture illegal.
            if mask(b,not us,target,nxt,king_legal=True):break
            scores.append(V[victim]);break
        promoted=allow_promotion and piece==chess.PAWN and chess.square_rank(target)==(7 if us else 0)
        scores.append(V[victim]+(800 if promoted else 0))
        victim=chess.QUEEN if promoted else piece
        occ=nxt;us=not us;first=False
    gain=0
    for s in reversed(scores):gain=max(0,s-gain)
    return gain
def xray_gain(b,allow_promotion=True):
    if b.is_game_over():return 0
    if b.is_check():targets=b.checkers()
    else:targets=chess.SquareSet(b.occupied_co[not b.turn]&~b.kings)
    return max((xray_exchange(b,s,allow_promotion) for s in targets if b.attackers_mask(b.turn,s)),default=0)

def king_escape_capture(b):
    """A checked king may escape by capturing a *different* piece.
    Use FIDE geometric attack masks after vacating both squares."""
    if not b.is_check() or b.is_game_over():return 0
    k=b.king(b.turn)
    if k is None:return 0
    targets=chess.BB_KING_ATTACKS[k]&b.occupied_co[not b.turn]&~b.kings
    result=0
    for t in chess.scan_forward(targets):
        occ=b.occupied&~chess.BB_SQUARES[k]&~chess.BB_SQUARES[t]
        if not b.attackers_mask(not b.turn,t,occ)&occ:result=max(result,V[b.piece_type_at(t)])
    return result
