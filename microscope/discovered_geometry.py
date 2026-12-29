"""Conservative cross-square discoveries and adjacent-check skewers.
Projected occupancy and attack masks only; no Board move or reply tree.
"""
import chess
from force_ledger import V,king_escape_capture
from latent_threats_protected import attacks_at,landings,defended
def pinattack(b,side,t):
 return [s for s in b.attackers(side,t) if not b.is_pinned(side,s) or t in b.pin(side,s)]
def gain(b,side,target,piece):
 v=V[b.piece_type_at(target)]
 if b.piece_type_at(target)==chess.KING:return v
 return max(0,v-V[piece]) if defended(b,not side,target) else v
def features(b):
 result={'discovery':0,'skewer':0,'examples':{}}
 if b.is_game_over():return result
 side=b.turn;them=not side;occ=b.occupied;enemy=b.occupied_co[them]; own=b.occupied_co[side]
 if b.is_check():
  # Only adjacent slider checks (no possible interpose), and neither the
  # king nor a pin-compatible nonking can take the checking piece.
  cs=b.checkers();king=b.king(side)
  if len(cs)!=1:return result
  checker=next(iter(cs));p=b.piece_type_at(checker)
  if p not in (chess.BISHOP,chess.ROOK,chess.QUEEN) or chess.between(checker,king):return result
  if any(b.piece_type_at(s)!=chess.KING for s in pinattack(b,side,checker)):return result
  if king_escape_capture(b):return result
  after=occ&~chess.BB_SQUARES[king]
  revealed=attacks_at(p,checker,after,them)&own&~b.kings&chess.ray(checker,king)
  for rear in chess.scan_forward(revealed):
   if not chess.between(checker,rear)&chess.BB_SQUARES[king]:continue
   # The checked king can move to defend the rear piece; count this
   # conservatively as defended if nearby.
   v=max(0,V[b.piece_type_at(rear)]-V[p]) if defended(b,side,rear) or chess.square_distance(king,rear)<=2 else V[b.piece_type_at(rear)]
   if v>result['skewer']:
    result['skewer']=v;result['examples']['skewer']={'checker':chess.square_name(checker),'rear':chess.square_name(rear)}
  return result
 sliders=(b.bishops|b.rooks|b.queens)&own
 for s in chess.scan_forward(sliders):
  p=b.piece_type_at(s); old=int(b.attacks(s))
  for blocker in chess.scan_forward(old&own):
   bp=b.piece_type_at(blocker)
   if bp==chess.KING:continue
   occ0=occ&~chess.BB_SQUARES[blocker]
   revealed=attacks_at(p,s,occ0,side)&enemy&~old
   for rear in chess.scan_forward(revealed):
    if not chess.between(s,rear)&chess.BB_SQUARES[blocker]:continue
    first=gain(b,side,rear,p)
    if not first:continue
    a=landings(b,blocker,bp,side)|int(b.attacks(blocker))&enemy&~b.kings
    a&=~chess.ray(s,rear)
    if b.is_pinned(side,blocker):a&=int(b.pin(side,blocker))
    for d in chess.scan_forward(a):
     # The landing must survive a direct capture; a protected adjacent
     # checker is safe from the king, but not from other attackers.
     raw=b.attackers_mask(them,d,occ0)&occ0
     if raw and (raw&~b.kings or not b.attackers_mask(side,d,occ0)&occ0):continue
     projected=attacks_at(bp,d,occ0|chess.BB_SQUARES[d],side)
     second=max((gain(b,side,t,bp) for t in chess.scan_forward(projected&enemy&~chess.BB_SQUARES[rear]&~chess.BB_SQUARES[d])),default=0)
     v=min(first,second)
     if v>result['discovery']:
      result['discovery']=v;result['examples']['discovery']={'move':chess.square_name(blocker)+chess.square_name(d),'slider':chess.square_name(s),'rear':chess.square_name(rear)}
 return result
