"""UCI entry point regression for the optional two-clock controller."""
import subprocess,sys,re
p=sys.argv[1]
def run(policy,position,go,maxdepth=3):
    with subprocess.Popen([p],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1) as e:
        def send(x):e.stdin.write(x+'\n');e.stdin.flush()
        def until(marker):
            out=[]
            for l in e.stdout:
                out.append(l.strip())
                if l.startswith(marker):return out
            raise RuntimeError(out)
        send('uci');until('uciok')
        for k,v in {'ClockPolicy':policy,'OwnBook':'false','Threads':1,'MaxDepth':maxdepth,'AdaptiveTime':'true','InitialTimeMs':300000,'IncrementMs':3000}.items():send(f'setoption name {k} value {v}')
        send('isready');until('readyok');send(position);send(go);rows=until('bestmove');send('quit');e.wait(timeout=5)
        budget=next((int(l.split()[4]) for l in rows if l.startswith('info string clock budget ')),None)
        return budget,rows
start='position startpos';black='position startpos moves e2e4'
for pos,go in [(start,'go wtime 209920 btime 18060 winc 3000 binc 3000'),(black,'go btime 209920 wtime 18060 winc 3000 binc 3000')]:
    b,rows=run('surplus15',pos,go);assert b==11351,(b,rows)
    assert any('clock policy surplus15 own 209920 ms opponent 18060 ms' in l for l in rows)
    assert run('current',pos,go)[0]==9435
    assert run('surplus10',pos,go)[0]>b
for pos,go in [(start,'go wtime 120 btime 5 winc 3000 binc 3000'),(black,'go btime 120 wtime 5 winc 3000 binc 3000')]:
    assert run('surplus15',pos,go)[0]==0
for go in ['go movetime 250 wtime 209920 btime 18060','go wtime 209920','go depth 3','go nodes 1000']:
    legacy=run('legacy',start,go);candidate=run('surplus15',start,go)
    assert legacy[0]==candidate[0],(go,legacy,candidate)
    assert not any('clock policy surplus15' in l for l in candidate[1])
    assert [l for l in legacy[1] if l.startswith(('info depth ','bestmove'))]==[l for l in candidate[1] if l.startswith(('info depth ','bestmove'))],go
print('UCI smoke passed: both colors, caps, missing clock, explicit movetime and deterministic depth/nodes.')
