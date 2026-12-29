"""A safe capture with check may earn a second material threat in the gained
tempo. No Board move or reply is made; use projected attack geometry."""
import chess
from force_ledger import V
from latent_threats_protected import attacks_at,defended,king_escape_room
def capture_tempo(b):
    if b.is_game_over() or b.is_check():return {'tempo_capture':0,'example':None}
    us=b.turn;them=not us; enemy=b.occupied_co[them];king=b.king(them);best=0;example=None
    defense={s:defended(b,them,s) for s in chess.scan_forward(enemy&~b.kings)}
    for s in chess.scan_forward(b.occupied_co[us]&~b.kings):
        p=b.piece_type_at(s);a=int(b.attacks(s))&enemy&~b.kings
        if b.is_pinned(us,s):a&=int(b.pin(us,s))
        occ0=b.occupied&~chess.BB_SQUARES[s]
        for d in chess.scan_forward(a):
            occ=(occ0&~chess.BB_SQUARES[d])|chess.BB_SQUARES[d]
            victim=b.piece_type_at(d)
            if p==chess.PAWN and chess.square_rank(d)==(7 if us else 0):continue # promotion handled elsewhere
            projected=attacks_at(p,d,occ,us)
            if not projected&chess.BB_SQUARES[king]:continue
            threats=b.attackers_mask(them,d,occ0)&occ0
            if threats and (threats&~b.kings or not b.attackers_mask(us,d,occ0)&occ0):continue
            remaining=projected&enemy&~b.kings&~chess.BB_SQUARES[d]
            additional=max((max(0,V[b.piece_type_at(t)]-V[p]) if defense[t] else V[b.piece_type_at(t)] for t in chess.scan_forward(remaining)),default=0)
            val=.75*V[victim]+.375*additional
            if additional and val>best:best=val;example=chess.square_name(s)+chess.square_name(d)
    return {'tempo_capture':best,'example':example}
