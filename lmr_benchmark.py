#!/usr/bin/env python3
"""Paired equal-time LMR audit: historical tactics and color-swapped games."""
import argparse, json, pathlib, time
import chess, chess.engine, chess.pgn
from search_benchmark import OPENINGS

def save(path, rows):
    temp=path.with_suffix('.tmp')
    temp.write_text(json.dumps(rows, indent=2)+'\n')
    temp.replace(path)

def configure(e):
    e.configure(dict(EvalMode="seirawan",OwnBook=False,Threads=1,Hash=16,MaxDepth=12,Quiescence=True,AdaptiveTime=False))

def tactical(control,candidate,corpus,out,seconds):
    records=[json.loads(line) for line in corpus.read_text().splitlines()]
    # Historical PGNs preserve repetition context; no train/tune on these records.
    rows=[]
    with chess.engine.SimpleEngine.popen_uci([control]) as a, chess.engine.SimpleEngine.popen_uci([candidate]) as b, chess.engine.SimpleEngine.popen_uci(['/usr/bin/stockfish']) as sf:
        for x in (a,b):configure(x)
        sf.configure(dict(Threads=1,Hash=32))
        for i,r in enumerate(records):
            with (corpus.parent/(r['id']+'.pgn')).open() as f:g=chess.pgn.read_game(f)
            board=g.board()
            for m in list(g.mainline_moves())[:r['ply']]:board.push(m)
            assert board.fen()==r['fen']
            row=dict(fen=board.fen(),historic_loss=r['deeploss'],game=r['id'],ply=r['ply'])
            infos={}
            for name,eng in ([('control',a),('lmr',b)] if i%2==0 else [('lmr',b),('control',a)]):
                info=eng.analyse(board,chess.engine.Limit(time=seconds),game=object())
                move=info['pv'][0]; assert move in board.legal_moves
                infos[name]=(move,info)
            # Joint search of the two candidate moves and the unrestricted best,
            # to judge both moves using the same Stockfish analysis budget.
            best=sf.analyse(board,chess.engine.Limit(nodes=100000),game=object())
            moves=list(dict.fromkeys([best['pv'][0]]+[m for m,_ in infos.values()]))
            ref=sf.analyse(board,chess.engine.Limit(nodes=250000),multipv=len(moves),root_moves=moves,game=object())
            scores={x['pv'][0]:x['score'].pov(board.turn).score(mate_score=100000) for x in ref}
            ceiling=max(scores.values())
            for name,(m,x) in infos.items():
                row[name]=dict(move=m.uci(),depth=x['depth'],nodes=x['nodes'],oracle=scores[m],loss=ceiling-scores[m],diagnostics=x.get('string',''))
            rows.append(row);save(out,rows);print(json.dumps(row),flush=True)

def match(control,candidate,out,seconds,pairs):
    openings=list(OPENINGS[1:])+['e4 c6 d4 d5 Nc3 dxe4 Nxe4 Bf5 Nf3 Nd7','d4 Nf6 c4 g6 Nc3 Bg7 e4 d6 Nf3 O-O','e4 e6 d4 d5 Nc3 Bb4 e5 c5 a3 Bxc3+']
    rows=[]
    for pair,opening in enumerate(openings[:pairs]):
        for candidate_white in (pair%2==0,pair%2==1):
            board=chess.Board()
            game=chess.pgn.Game();node=game
            for san in opening.split():
                m=board.parse_san(san);board.push(m);node=node.add_variation(m)
            game.headers.update(White="LMR" if candidate_white else "Control",Black="Control" if candidate_white else "LMR",Event="Local LMR experiment",Round=f"{pair+1}.{int(candidate_white)}")
            moves=0;gid=object();start=time.monotonic();depths={'control':[],'lmr':[]}
            with chess.engine.SimpleEngine.popen_uci([control]) as a,chess.engine.SimpleEngine.popen_uci([candidate]) as b:
                for e in (a,b):configure(e)
                while not board.is_game_over(claim_draw=True) and board.ply()<240:
                    is_lmr=board.turn==candidate_white
                    eng=b if is_lmr else a
                    r=eng.play(board,chess.engine.Limit(time=seconds),game=gid,info=chess.engine.INFO_ALL)
                    assert r.move in board.legal_moves
                    depths['lmr' if is_lmr else 'control'].append(r.info.get('depth',0))
                    board.push(r.move);node=node.add_variation(r.move);moves+=1
            outcome=board.outcome(claim_draw=True)
            result=outcome.result() if outcome else '*'
            score=None if outcome is None else .5 if outcome.winner is None else int(outcome.winner==candidate_white)
            game.headers['Result']=result
            (out.parent/f"match-{pair+1}-{int(candidate_white)}.pgn").write_text(str(game)+'\n')
            row=dict(pair=pair+1,candidate_white=candidate_white,result=result,score=score,termination=outcome.termination.name if outcome else 'PLY_CAP',moves=moves,seconds=time.monotonic()-start,depths=depths)
            rows.append(row);save(out,rows);print(json.dumps({k:v for k,v in row.items() if k!='depths'}),flush=True)

def main():
    p=argparse.ArgumentParser();p.add_argument('--before',required=True);p.add_argument('--after',required=True)
    p.add_argument('--out',required=True,type=pathlib.Path);p.add_argument('--corpus',type=pathlib.Path);p.add_argument('--seconds',type=float,help="Legacy fixed thinking time. Tactical regression defaults to real 1+1 clocks.");p.add_argument('--pairs',type=int,default=6);p.add_argument('--futility-ab',action='store_true');p.add_argument('--threads',type=int,default=1,choices=range(1,65),help='1+1 tactical regression workers');a=p.parse_args()
    if a.corpus:
        if a.seconds is None:
            from bullet_regression import tactical as bullet_tactical
            bullet_tactical(a.before,a.after,a.corpus,a.out,
                           {'NullMovePruning':True,'FutilityPruning':False} if a.futility_ab else {},
                           {'NullMovePruning':True,'FutilityPruning':True} if a.futility_ab else {},threads=a.threads)
        else:
            if a.futility_ab: p.error('--futility-ab uses real 1+1 tactical clocks')
            tactical(a.before,a.after,a.corpus,a.out,a.seconds)
    else:
        if a.seconds is None: p.error('--seconds is required for fixed-time match games')
        match(a.before,a.after,a.out,a.seconds,a.pairs)

if __name__=='__main__':main()
