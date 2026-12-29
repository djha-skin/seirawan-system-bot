#!/usr/bin/env python3
"""Build a small, bounded Seirawan repertoire from a development-only game set."""
import argparse,collections,hashlib,json,pathlib
import chess,chess.engine
MAX_PLIES=16; MIN_COUNT=3; MIN_SHARE=.5; MAX_CHECKS=80; NODES=25000; MAX_LOSS=40; MIN_SCORE=-80

def key(board):return (board.epd(),board.fullmove_number)
def old_book(path):
 book={}
 for line in path.read_text().splitlines():
  if not line or line.startswith('#'):continue
  name,moves=line.split('\t'); b=chess.Board()
  for m in moves.split():
   book.setdefault(key(b),m);b.push_uci(m)
 return book

def records(path):
 x=json.loads(path.read_text()); assert x['split']=='development'
 games={}
 for f in x['fixtures']:
  moves=f['moves_from_start']+[f['actual']];gid=f['game_id']
  if len(moves)>len(games.get(gid,([],None))[0]):games[gid]=(moves,f['seirawan_color']=='white')
 return games

def split(games):
 # Stable game-disjoint internal holdout, never open reserved validation data.
 out=[[],[]]
 for gid,(moves,side) in sorted(games.items()):out[int(int(hashlib.sha256(('opening-book-v1:'+gid).encode()).hexdigest(),16)%5==0)].extend([(gid,moves,True),(gid,moves,False)])
 return out

def coverage(games,book):
 total=collections.Counter()
 for gid,moves,side in games:
  b=chess.Board(); prefix=True; replies=0
  for m in moves[:MAX_PLIES]:
   if b.turn==side:
    total['own_positions']+=1;choice=book.get(key(b));total['lookup_positions']+=bool(choice)
    if prefix:
     if choice:
      replies+=1;total['reachable_replies']+=1
      if choice!=m:prefix=False;total['divergent_last_reply']+=1
     else:prefix=False
   b.push_uci(m)
  total['games']+=1;total['games_with_reply']+=bool(replies);total['games_with_four_replies']+=replies>=4;total['games_with_six_replies']+=replies>=6
 return dict(total)

def score(info,side):return info['score'].pov(side).score(mate_score=100000)
def main():
 p=argparse.ArgumentParser();p.add_argument('development',type=pathlib.Path);p.add_argument('--stockfish',default='/usr/sbin/stockfish');p.add_argument('--out',type=pathlib.Path,default=pathlib.Path('src/openings-expanded.tsv'));p.add_argument('--report',type=pathlib.Path,default=pathlib.Path('opening-book-study.json'));args=p.parse_args()
 g=records(args.development);train,held=split(g);base=old_book(pathlib.Path('src/openings.tsv'));book=base.copy();states=[(gid,moves,side,chess.Board()) for gid,moves,side in train];rows=[];rejected=[];checks=0
 with chess.engine.SimpleEngine.popen_uci(args.stockfish) as sf:
  sf.configure({'Threads':1,'Hash':16,'SyzygyPath':'','SyzygyProbeLimit':0})
  for ply in range(MAX_PLIES):
   candidates=collections.defaultdict(list)
   for gid,moves,side,b in states:
    if ply<len(moves) and b.turn==side and key(b) not in book:candidates[key(b)].append((moves[ply],moves[:ply],b,gid))
   ordered=[]
   for k,options in candidates.items():
    counts=collections.Counter(o[0] for o in options);m,n=sorted(counts.items(),key=lambda kv:(-kv[1],kv[0]))[0]
    if n>=MIN_COUNT and n/len(options)>=MIN_SHARE:ordered.append((k,m,n,len(options),min((o[1] for o in options if o[0]==m)),options[0][2],sum(o[0]==m and g[o[3]][1]==o[2].turn for o in options)))
   for k,m,n,total,prefix,b,author_count in sorted(ordered,key=lambda o:(-o[2],o[0])):
    if checks>=MAX_CHECKS:break
    candidate=chess.Move.from_uci(m);assert candidate in b.legal_moves
    # A single bounded search for best and recorded move. Reject clearly poor choices, not a proof of theory.
    best=sf.analyse(b,chess.engine.Limit(nodes=NODES),game=object());chosen=best if best['pv'][0]==candidate else sf.analyse(b,chess.engine.Limit(nodes=NODES),root_moves=[candidate],game=object());v,z=score(best,b.turn),score(chosen,b.turn);checks+=1
    row={'ply':ply,'side':'white' if b.turn else 'black','move':m,'count':n,'total':total,'seirawan_count':author_count,'opponent_count':n-author_count,'prefix':prefix,'fen':b.fen(),'best':best['pv'][0].uci(),'best_cp':v,'choice_cp':z,'loss_cp':max(0,v-z)}
    if z>=MIN_SCORE and v-z<=MAX_LOSS:
     book[k]=m;rows.append(row)
    else:rejected.append(row)
   following=[]
   for gid,moves,side,b in states:
    if ply>=len(moves):continue
    m=moves[ply]
    if b.turn==side and book.get(key(b))!=m:continue
    b.push_uci(m);following.append((gid,moves,side,b))
   states=following
   print('ply',ply,'accepted',len(rows),'screened',checks,'matching game prefixes',len(states),flush=True)
 args.out.write_text('# Development-only Seirawan move frequency; explicit final choices, not whole-line choices.\n# Existing standard book always wins; see docs/opening-repertoire.md.\n'+''.join(f'Seirawan games (Yasser {r["seirawan_count"]}, opponents {r["opponent_count"]}; {r["count"]}/{r["total"]})\t'+ ' '.join(r['prefix']+[r['move']])+'\n' for r in rows))
 report={'source_sha256':hashlib.sha256(args.development.read_bytes()).hexdigest(),'train_games':len(train)//2,'heldout_games':len(held)//2,'both_sides_sampled':True,'old_positions':len(base),'new_positions':len(rows),'checks':checks,'training_before':coverage(train,base),'training_after':coverage(train,book),'heldout_before':coverage(held,base),'heldout_after':coverage(held,book),'accepted':rows,'rejected':rejected,'config':{'max_plies':MAX_PLIES,'min_count':MIN_COUNT,'min_share':MIN_SHARE,'max_checks':MAX_CHECKS,'nodes':NODES,'max_loss':MAX_LOSS,'min_score':MIN_SCORE}}
 args.report.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({k:v for k,v in report.items() if k not in ('accepted','rejected')},indent=2))
if __name__=='__main__':main()
