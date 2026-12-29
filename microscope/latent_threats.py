"""Time/Force geometry only: landing masks and simultaneous threats.
No move is made, no reply is generated, no recursive evaluator invocation.
"""
import chess
from force_ledger import V
def attacks_at(p,s,occ,color):
    if p==chess.KNIGHT:return chess.BB_KNIGHT_ATTACKS[s]
    if p==chess.PAWN:return chess.BB_PAWN_ATTACKS[color][s]
    if p==chess.KING:return chess.BB_KING_ATTACKS[s]
    a=0
    if p in (chess.BISHOP,chess.QUEEN):a|=chess.BB_DIAG_ATTACKS[s][chess.BB_DIAG_MASKS[s]&occ]
    if p in (chess.ROOK,chess.QUEEN):a|=chess.BB_RANK_ATTACKS[s][chess.BB_RANK_MASKS[s]&occ]|chess.BB_FILE_ATTACKS[s][chess.BB_FILE_MASKS[s]&occ]
    return a
def landings(b,s,p,side):
    if p!=chess.PAWN:return int(b.attacks(s))&~b.occupied
    dy=8 if side else -8;d=s+dy
    if not 0<=d<64 or b.occupied&chess.BB_SQUARES[d]:return 0
    a=chess.BB_SQUARES[d]; rank=chess.square_rank(s)
    if rank==(1 if side else 6) and not b.occupied&chess.BB_SQUARES[d+dy]:a|=chess.BB_SQUARES[d+dy]
    return a
def defended(b,side,s):
    return any(not b.is_pinned(side,x) or s in b.pin(side,x) for x in b.attackers(side,s))
def safe_escape_count(b,side,s,occupancy,attacker_from,attacker_to,lat):
    # Conservative existing geometric room, not evaluation of any actual reply.
    # Count squares that remain outside enemy attack after the threat's origin
    # is vacated and newly projected landing controls are included.
    p=b.piece_type_at(s)
    if p in (chess.PAWN,chess.KING):return 99
    a=attacks_at(p,s,occupancy,side)&~b.occupied_co[side]
    if b.is_pinned(side,s):a &= int(b.pin(side,s))
    count=0; enemy=not side; origin=chess.BB_SQUARES[attacker_from]
    for d in chess.scan_forward(a):
        if lat&chess.BB_SQUARES[d]:continue
        # Keep removal of the threatened piece from exposing its own x-ray.
        occ2=(occupancy&~chess.BB_SQUARES[s])|chess.BB_SQUARES[d]
        if not b.attackers_mask(enemy,d,occ2)&occ2&~origin:
            count+=1
            if count>1:return count
    return count
def features(b):
    if b.is_game_over() or b.is_check():return dict(promotion=0,fork_np=0,fork_all=0,pawn_time=0,trapped=0,examples={})
    side=b.turn; enemy=not side; promotion=fork_np=fork_all=pawn_time=trapped=0;examples={}
    enemy_targets=b.occupied_co[enemy]
    vals={s:V[b.piece_type_at(s)] for s in chess.scan_forward(enemy_targets)}
    defense={s:defended(b,enemy,s) for s in vals if b.piece_type_at(s)!=chess.KING}
    for s in chess.scan_forward(b.occupied_co[side]&~b.kings):
        p=b.piece_type_at(s); val=V[p]; a=landings(b,s,p,side)
        if b.is_pinned(side,s):a&=int(b.pin(side,s))
        if not a:continue
        old=int(b.attacks(s));occ0=b.occupied&~chess.BB_SQUARES[s]
        for d in chess.scan_forward(a):
            # Raw attack incl pinned enemy pieces. Do not give a threat
            # premium to a hanging landing square.
            if b.attackers_mask(enemy,d,occ0)&occ0:continue
            occ=occ0|chess.BB_SQUARES[d]
            promotes=p==chess.PAWN and chess.square_rank(d)==(7 if side else 0)
            if promotes:
                if promotion<800:promotion=800;examples['promotion']=chess.square_name(s)+chess.square_name(d)
                continue
            lat=attacks_at(p,d,occ,side)
            targets=lat&enemy_targets&~old # new attacks, not an existing one
            valuable=[]; target_info=[]
            for t in chess.scan_forward(targets):
                v=vals[t]
                if b.piece_type_at(t)==chess.KING:valuable.append(V[chess.KING]);continue
                gain=max(0,v-val) if defense[t] else v
                if gain>0:valuable.append(gain)
                if v>val:
                    target_info.append((t,v,gain))
            if len(valuable)>=2:
                x=sorted(valuable,reverse=True)[1]
                if x>fork_all:fork_all=x;examples['fork_all']=chess.square_name(s)+chess.square_name(d)
                if p in (chess.PAWN,chess.KNIGHT) and x>fork_np:fork_np=x;examples['fork_np']=chess.square_name(s)+chess.square_name(d)
            for t,v,gain in target_info:
                if p==chess.PAWN and v-val>pawn_time:
                    pawn_time=v-val;examples['pawn_time']=chess.square_name(s)+chess.square_name(d)
                if gain and gain>trapped and safe_escape_count(b,enemy,t,occ,s,d,lat)==0:
                    trapped=gain;examples['trapped']=chess.square_name(s)+chess.square_name(d)
    return dict(promotion=promotion,fork_np=fork_np,fork_all=fork_all,pawn_time=pawn_time,trapped=trapped,examples=examples)
