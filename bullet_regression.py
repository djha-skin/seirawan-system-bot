#!/usr/bin/env python3
"""Cold-position 1+1 UCI clock tactical regression. No network or live play.

Every case uses real wtime/btime/winc/binc, the engine's own geometric
budget, adaptive time policy, and one worker by default (configurable). Historical move number is
retained; simulated clocks are the nominal geometric remaining balance
minus the live bridge's 500 ms overhead. Each case has a cold bank/no
ponder/book, deliberately not claiming exact clocks from a real bullet game.
"""
import argparse
import json
import math
import pathlib
import re
import time
import chess
import chess.engine
import chess.pgn

BASE_MS = 60_000
INCREMENT_MS = 1_000
BRIDGE_OVERHEAD_MS = 500
CLOCK_RESERVE_MS = 120
DECAY = 2 ** (-1 / 20)

def clock_for(board, remaining_ms=None):
    m = board.fullmove_number
    # Increment compensates for its own nominal spend, leaving the base
    # clock depleted only by the geometric extra allowance.
    own_turns = m - 1
    opponent_turns = m - 1 + (board.turn == chess.BLACK)
    def remaining(turns):
        return max(0, int(BASE_MS - .9 * BASE_MS * (1 - DECAY ** turns)) - BRIDGE_OVERHEAD_MS)
    own, opp = remaining(own_turns), remaining(opponent_turns)
    if remaining_ms is not None:
        own = opp = remaining_ms
    white, black = (own, opp) if board.turn else (opp, own)
    budget = min(INCREMENT_MS + math.floor(.9 * BASE_MS * (1 - DECAY) * DECAY ** (m-1)),
                 max(0, own - CLOCK_RESERVE_MS))
    return white, black, budget

def atomic(path, rows):
    temp = path.with_suffix('.tmp')
    temp.write_text(json.dumps(rows, indent=2)+'\n')
    temp.replace(path)

def setup(engine, options, threads=1):
    config=dict(EvalMode='seirawan', OwnBook=False, Threads=threads, Hash=16,
                MaxDepth=12, Quiescence=True, AdaptiveTime=True,
                InitialTimeMs=BASE_MS, IncrementMs=INCREMENT_MS)
    config.update(options)
    engine.configure(config)

def one(engine, board, remaining_ms=None):
    white, black, expected=clock_for(board, remaining_ms)
    limit=chess.engine.Limit(white_clock=white/1000, black_clock=black/1000,
                            white_inc=INCREMENT_MS/1000, black_inc=INCREMENT_MS/1000)
    strings=[]
    started=time.monotonic()
    with engine.analysis(board, limit, game=object(), info=chess.engine.INFO_ALL) as analysis:
        for info in analysis:
            if 'string' in info: strings.append(info['string'])
        result=analysis.wait()
        info=analysis.info
    elapsed=round(1000*(time.monotonic()-started),1)
    m=result.move
    assert m is not None and m in board.legal_moves
    budget=[re.search(r'clock budget (\d+) ms',s) for s in strings]
    observed=next((int(x[1]) for x in budget if x),None)
    assert observed==expected,(board.fen(),expected,observed,strings)
    plan=next((re.search(r'adaptive clock soft (\d+) ms hard (\d+) ms bank (\d+) ms',s) for s in strings if s.startswith('adaptive clock soft')),None)
    assert plan and int(plan[1])==expected and int(plan[2])==expected and int(plan[3])==0,(strings,expected)
    target=next((re.search(r'adaptive time target (\d+) ms reason (\w+) used (\d+) ms',s) for s in strings if s.startswith('adaptive time target')),None)
    return m,dict(move=m.uci(),san=board.san(m),depth=info.get('depth',0),nodes=info.get('nodes',0),
                  score=info['score'].pov(board.turn).score(mate_score=100000) if 'score' in info else None,
                  budget_ms=observed,target_ms=int(target[1]) if target else None,
                  reason=target[2] if target else None,used_ms=int(target[3]) if target else None,
                  wall_ms=elapsed,diagnostics=strings)

def tactical(before, after, corpus, out, before_options=None, after_options=None, threads=1, low_clock=False):
    records=[json.loads(line) for line in corpus.read_text().splitlines()]
    if low_clock:
        # Fixed subset spanning opening, endgame, previous mate-loss and
        # differing tactical choices; run each at both residual clocks.
        selected={('oHvpqE20',13),('a4nUFMNT',48),('rLGoPNDj',85),
                  ('4dv0KLAL',61),('1qpT1Z65',33),('1qpT1Z65',37),
                  ('7pOC9A4p',46),('dHhjt0gd',91)}
        records=[r for r in records if (r['id'],r['ply']) in selected]
        assert len(records)==len(selected), 'low-clock fixtures missing'
        records=[(r,ms) for r in records for ms in (700,350)]
    else:
        records=[(r,None) for r in records]
    rows=[];out.parent.mkdir(parents=True,exist_ok=True)
    with chess.engine.SimpleEngine.popen_uci([before]) as a, chess.engine.SimpleEngine.popen_uci([after]) as b, chess.engine.SimpleEngine.popen_uci(['/usr/bin/stockfish']) as sf:
        setup(a,before_options or {},threads);setup(b,after_options or {},threads)
        sf.configure(dict(Threads=1,Hash=32))
        for i,(r,remaining_ms) in enumerate(records):
            with (corpus.parent/(r['id']+'.pgn')).open() as f:g=chess.pgn.read_game(f)
            board=g.board()
            for m in list(g.mainline_moves())[:r['ply']]:board.push(m)
            assert board.fen()==r['fen']
            white,black,budget=clock_for(board, remaining_ms)
            row=dict(fen=board.fen(),game=r['id'],ply=r['ply'],clock='1+1',threads=threads,wtime_ms=white,btime_ms=black,soft_budget_ms=budget)
            infos={}
            for name,e in ([('control',a),('candidate',b)] if i%2==0 else [('candidate',b),('control',a)]):
                infos[name]=one(e,board,remaining_ms)
            best=sf.analyse(board,chess.engine.Limit(nodes=100000),game=object())
            moves=list(dict.fromkeys([best['pv'][0]]+[m for m,_ in infos.values()]))
            ref=sf.analyse(board,chess.engine.Limit(nodes=250000),multipv=len(moves),root_moves=moves,game=object())
            scores={x['pv'][0]:x['score'].pov(board.turn).score(mate_score=100000) for x in ref}
            ceiling=max(scores.values())
            for name,(m,info) in infos.items():
                info.update(oracle=scores[m],loss=ceiling-scores[m])
                row[name]=info
            rows.append(row);atomic(out,rows);print(json.dumps(row),flush=True)
    return rows

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--before',required=True);p.add_argument('--after',required=True)
    p.add_argument('--corpus',required=True,type=pathlib.Path);p.add_argument('--out',required=True,type=pathlib.Path)
    p.add_argument('--futility-ab',action='store_true',help='Hold null move on, toggle futility off/on')
    p.add_argument('--low-clock',action='store_true',help='Run eight fixed tactical fixtures at 700 and 350 ms remaining with 1 s increments')
    p.add_argument('--threads',type=int,default=1,choices=range(1,65))
    a=p.parse_args()
    tactical(a.before,a.after,a.corpus,a.out,
             {'NullMovePruning':True,'FutilityPruning':False} if a.futility_ab else {},
             {'NullMovePruning':True,'FutilityPruning':True} if a.futility_ab else {},threads=a.threads,low_clock=a.low_clock)
