"""Static two-target guard obligations (Force/Time). No Board moves, reply
generation, or game-tree search; a conservative expected credit, not a proof.
"""
import chess
from force_ledger import V
from latent_threats_protected import attacks_at
def pin_attackers(b,color,t):
 return [s for s in b.attackers(color,t) if not b.is_pinned(color,s) or t in b.pin(color,s)]
def val(b,s):return V[b.piece_type_at(s)]
def dependencies(b):
 if b.is_game_over() or b.is_check():return {'overload':0,'removal':0,'relative_pin':0,'examples':{}}
 us=b.turn;them=not us;occ=b.occupied; enemy=b.occupied_co[them]&~b.kings
 attacked={};defenders={}; guarded={}
 for t in chess.scan_forward(enemy):
  a=[s for s in pin_attackers(b,us,t) if b.piece_type_at(s)!=chess.KING]
  if not a:continue
  a.sort(key=lambda s:(val(b,s),s));attacked[t]=a
  ds=pin_attackers(b,them,t);defenders[t]=ds
  if len(ds)==1 and b.piece_type_at(ds[0])!=chess.KING:guarded.setdefault(ds[0],[]).append(t)
 result={'overload':0,'removal':0,'relative_pin':0,'examples':{}}
 def credit(kind,first,first_a,defender_origin,second):
  # First capture and hypothetical only recapture are represented purely
  # by vacated origins; geometric targets remain occupied.
  if first==second or first_a==second or defender_origin==second:return
  after=occ&~chess.BB_SQUARES[first_a]&~chess.BB_SQUARES[defender_origin]
  # First target's previous unit is gone; the recapturing defender lands
  # there. Conservatively count all other geometric defenders, even pinned.
  current=b.attackers_mask(them,second,after)&after&~chess.BB_SQUARES[first]
  projected=attacks_at(b.piece_type_at(defender_origin),first,after,them)&chess.BB_SQUARES[second]
  if projected:return
  a=b.attackers_mask(us,second,after)&after&~b.kings&~chess.BB_SQUARES[first_a]
  if not a:return
  orig=[s for s in chess.scan_forward(a) if not b.is_pinned(us,s) or second in b.pin(us,s)]
  if not orig:return
  gain2=max(0,val(b,second)-min(val(b,s) for s in orig)) if current else val(b,second)
  if not gain2:return
  # If the guard declines the recapture, the first victim is lost; if
  # it recaptures, our cheapest attacker is lost but the other is exposed.
  # The lesser of those nominal outcomes is the static obligation credit.
  g=max(0,min(val(b,first),val(b,first)-val(b,first_a)+gain2))
  if g>result[kind]:
   result[kind]=g;result['examples'][kind]={'first':chess.square_name(first_a)+chess.square_name(first),'guard':chess.square_name(defender_origin),'exposed':chess.square_name(second),'gain':g}
 for d,ts in guarded.items():
  # One defender is the sole guard for two currently under-attack units.
  for t in ts:
   a=attacked[t][0]
   for u in ts:
    if u!=t:credit('overload',t,a,d,u)
  # Attack on the guard itself, with one possible nominal recapture.
  if d in attacked and len(defenders[d])==1 and b.piece_type_at(defenders[d][0])!=chess.KING:
   a=attacked[d][0]; e=defenders[d][0]
   for u in ts:credit('removal',d,a,e,u)
  # A defender has an additional duty to shield a more valuable piece
  # behind it on a slider ray. Recapturing off that ray can reveal it.
  for a0 in attacked.get(d,[]):
   p=b.piece_type_at(a0)
   if p not in (chess.ROOK,chess.BISHOP,chess.QUEEN):continue
   after=occ&~chess.BB_SQUARES[d]
   revealed=attacks_at(p,a0,after,us)&enemy&~chess.BB_SQUARES[d]
   for rear in chess.scan_forward(revealed):
    if not chess.between(a0,rear)&chess.BB_SQUARES[d] or val(b,rear)<=val(b,d):continue
    for t in ts:
     a=attacked[t][0]
     if a==a0 or chess.ray(a0,d)&chess.BB_SQUARES[t]:continue
     credit('relative_pin',t,a,d,rear)
 return result
