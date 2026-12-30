#!/usr/bin/env python3
"""Release entry point: correct new default, policy override, retained book."""
import pathlib,runpy,sys
Engine=runpy.run_path('scripts/analysis-smoke.py')['Engine']
binary=sys.argv[1] if len(sys.argv)>1 else 'target/release/seirawan-system'
e=Engine(binary)
try:
    e.send('uci');opts=e.until('uciok');assert 'id name Seirawan System Rust 0.23.0' in opts
    assert 'option name ClockPolicy type combo default surplus15 var legacy var current var surplus15 var surplus12 var surplus10' in opts
    e.send('setoption name MaxDepth value 3')
    e.send('setoption name InitialTimeMs value 300000')
    e.send('position startpos moves e2e4')
    rows=e.go('go btime 209920 wtime 18060 binc 3000 winc 3000')
    assert 'info string clock policy surplus15 own 209920 ms opponent 18060 ms' in rows
    assert any(x.startswith('info string clock budget 11351 ms;') for x in rows)
    e.send('setoption name ClockPolicy value legacy')
    e.send('position startpos moves e2e4')
    rows=e.go('go btime 209920 wtime 18060 binc 3000 winc 3000')
    assert not any(x.startswith('info string clock policy') for x in rows)
    e.send('setoption name ClockPolicy value surplus15')
    e.send('position startpos moves e2e4')
    rows=e.go('go depth 3')
    assert not any(x.startswith('info string clock policy') for x in rows)
    print('UCI v0.23 default surplus15, legacy override, fixed-depth independence verified.')
finally:e.close()
runpy.run_path('scripts/release-v022-smoke.py',run_name='__main__')
