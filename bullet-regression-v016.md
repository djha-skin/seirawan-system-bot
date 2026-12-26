# Futility tactical regression under an actual 1+1 clock

Daniel requested actual bullet thinking-time policy rather than an arbitrary
0.5 s fixed allowance, with single-threaded regressions for reproducibility.
The default corpus mode of lmr_benchmark.py now uses bullet_regression.py
with one worker; --threads 3 is an optional live-like comparison. Explicit
--seconds preserves all previous fixed-time runs. --futility-ab uses the
same v0.16 binary, null-move on both, futility false/true.

Cold independent historical positions retain game move number and history;
UCI receives real wtime/btime/winc/binc values with 60s initial, +1000ms,
nominal geometric remaining clock minus 500ms live bridge overhead.
Adaptive time is enabled but starts with zero saved credit, no opening
book or ponder seed. Every actual soft/hard allowance and bank is checked
against the real engine's 1+1 policy, not set as a fixed movetime.
This is a synthetic historical-position regression, not a live or whole
bullet match. Soft budget range 1051–2546ms, mean 1745ms.

## v0.16 futility off/on, 41 historical positions

Three threads: 40 same assessed quality, 1 better, none worse; 38 ordinary
non-mate positions mean loss 148.39→143.24 cp, one ≥150cp improvement,
no ≥150cp deterioration. 7 deeper, 1 shallower, 33 same; mean actual
own-clock search 1398.2→1421.9ms. Two forced-mate losses both, no new or
avoided forced mates.

One thread (new canonical regression): 35 same, 4 better, 2 worse (9cp
and 34cp). 38 ordinary non-mate positions mean loss 150.50→139.11 cp,
one ≥150cp improvement and zero large deterioration. Ten gained one ply,
one gained two, 30 equal, none lost. Mean actual own-clock search
1393.5→1416.9ms. Two forced-mate losses both; no new or avoided forced
mates. Known historical 1qpT1Z65 ply37, 1985ms soft allowance: both
played Be7 (forced mate); depths 9 and 10 with futility off/on.
This echoes the three-thread result: both reach the losing move at the
longer representative clock, so it is not a new futility-only miss here.

Futility remains opt-in and live v0.16 is null-only at Daniel's direction.
The 1+1 sample is encouraging, not proof of Elo or absence of tactical
regression. Raw JSON and provenance at results/bullet-regression-v016-20261225.
