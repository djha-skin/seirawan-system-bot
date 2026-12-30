use cozy_chess::util::parse_uci_move;
use cozy_chess::{Board, Color, Move};
use seirawan_system::{
    book::{Book, DeferredClock},
    clock::{
        clock_budget_ms, AdaptivePlan, ClockPolicy, TimeBank, TimeReason, TimeTarget,
        DEFAULT_TIME_MS, SEARCH_RESERVE_MS,
    },
    eval::{evaluate, legacy_terms, relative_terms, seirawan_terms, Mode},
    ponder::{predicted_reply, BranchResult, PonderJob},
    search::{legal_moves, uci_move, Search, SearchResult, MATE},
    tt::Table,
};
use std::{
    io::{self, BufRead, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// Bank continuity requires a real legal opponent reply after the last
/// issued move. Repeated or unrelated analysis positions cannot accumulate
/// credits even if a GUI omitted ucinewgame.
#[derive(Default)]
struct GameClock {
    bank: TimeBank,
    expected: Option<Board>,
}
impl GameClock {
    fn reset(&mut self) {
        self.bank.reset();
        self.expected = None;
    }
    fn plan(
        &mut self,
        b: &Board,
        soft: u64,
        initial: u64,
        remaining: u64,
        cap: u64,
    ) -> AdaptivePlan {
        let continuing = self.expected.take().is_some_and(|after| {
            if after.side_to_move() == b.side_to_move() {
                return false;
            }
            after.generate_moves(|moves| {
                moves.into_iter().any(|m| {
                    let mut next = after.clone();
                    next.play_unchecked(m);
                    next == *b
                })
            })
        });
        if !continuing {
            self.bank.reset();
        }
        self.bank.plan(soft, initial, remaining, cap)
    }
    fn settle(
        &mut self,
        b: &Board,
        mv: Option<Move>,
        plan: AdaptivePlan,
        elapsed: u64,
        allow_credit: bool,
    ) -> u64 {
        if let Some(m) = mv.filter(|&m| b.is_legal(m)) {
            let mut after = b.clone();
            after.play_unchecked(m);
            self.expected = Some(after);
            self.bank.settle(plan, elapsed, allow_credit)
        } else {
            self.reset();
            0
        }
    }
}
fn elapsed_ms(start: Instant) -> u64 {
    (start.elapsed().as_micros().saturating_add(999) / 1000).min(u64::MAX as u128) as u64
}
fn settle_clock(
    clock: &Mutex<GameClock>,
    b: &Board,
    mv: Option<Move>,
    plan: AdaptivePlan,
    started: Instant,
    target: TimeTarget,
    allow_credit: bool,
) {
    let elapsed = elapsed_ms(started);
    let bank = clock
        .lock()
        .unwrap()
        .settle(b, mv, plan, elapsed, allow_credit);
    emit(&format!(
        "info string adaptive time target {} ms reason {} used {} ms bank {} ms",
        target.ms,
        target.reason.name(),
        elapsed,
        bank
    ));
}
fn emit(s: &str) {
    let mut o = io::stdout().lock();
    let _ = writeln!(o, "{}", s);
    let _ = o.flush();
}
fn halt(worker: &mut Option<JoinHandle<()>>, stop: &Arc<AtomicBool>) {
    if let Some(w) = worker.take() {
        stop.store(true, Ordering::Relaxed);
        let _ = w.join();
    }
}
fn finish_ponder(job: PonderJob, reply: bool) -> Vec<BranchResult> {
    let b = job.predicted.clone();
    let h = job.history.clone();
    let results = job.finish();
    if reply {
        // UCI stop requires exactly one bestmove for the predicted position.
        // Python-chess discards this move on a prediction miss.
        let mv = results
            .iter()
            .find(|r| r.matches(&b, &h))
            .and_then(|r| r.result.mv)
            .filter(|&m| b.is_legal(m))
            .or_else(|| legal_moves(&b).first().copied());
        emit(&format!(
            "bestmove {}",
            mv.map(|m| uci_move(&b, m)).unwrap_or("0000".into())
        ));
    }
    results
}
fn emit_move(
    b: &Board,
    hist: &[Board],
    m: Option<cozy_chess::Move>,
    ponder: bool,
    mode: Mode,
    q: bool,
    table: Option<&Table>,
    book_reply: Option<cozy_chess::Move>,
) {
    let Some(m) = m else {
        emit("bestmove 0000");
        return;
    };
    let mut response = format!("bestmove {}", uci_move(b, m));
    if ponder {
        if let Some(reply) = book_reply.or_else(|| predicted_reply(b, hist, m, mode, q, table)) {
            let mut child = b.clone();
            child.play_unchecked(m);
            if child.is_legal(reply) {
                response.push_str(&format!(" ponder {}", uci_move(&child, reply)));
            }
        }
    }
    emit(&response);
}
fn pos(tokens: &[&str]) -> Result<(Board, Vec<Board>), String> {
    if tokens.len() < 2 {
        return Err("position requires arguments".into());
    }
    let m = tokens
        .iter()
        .position(|&s| s == "moves")
        .unwrap_or(tokens.len());
    let mut b = match tokens[1] {
        "startpos" => Board::default(),
        "fen" => tokens[2..m].join(" ").parse().map_err(|_| "invalid FEN")?,
        _ => return Err("invalid position".into()),
    };
    let mut hist = vec![b.clone()];
    if m < tokens.len() {
        for &v in &tokens[m + 1..] {
            let mv = parse_uci_move(&b, v).map_err(|_| "invalid UCI move")?;
            b.try_play(mv).map_err(|_| "illegal move")?;
            hist.push(b.clone());
        }
    }
    Ok((b, hist))
}
fn value(t: &[&str], name: &str) -> Option<u64> {
    t.windows(2)
        .find(|x| x[0] == name)
        .and_then(|x| x[1].parse().ok())
}
fn score_string(r: SearchResult) -> String {
    if r.score.abs() > MATE - 1000 {
        format!(
            "mate {}",
            ((MATE - r.score.abs() + 1) / 2) * r.score.signum()
        )
    } else {
        format!(
            "cp {}{}",
            r.score,
            if r.upper_bound { " upperbound" } else { "" }
        )
    }
}
fn eval_trace(b: &Board, pov: Color) -> String {
    let values = seirawan_terms(b, pov).values();
    format!(
        "pov={} force={} time={} space={} pawn_structure={} king_position={} total={}",
        if pov == Color::White {
            "white"
        } else {
            "black"
        },
        values[0],
        values[1],
        values[2],
        values[3],
        values[4],
        values.iter().sum::<i32>()
    )
}
fn emit_analysis(b: &Board, r: SearchResult, rank: usize, start: Instant, trace: bool) {
    let Some(m) = r.mv else { return };
    let mut board = b.clone();
    let mut moves = Vec::new();
    for mv in r.pv.iter() {
        if !board.is_legal(mv) {
            break;
        }
        moves.push(uci_move(&board, mv));
        board.play_unchecked(mv);
    }
    if moves.first().map_or(true, |first| first != &uci_move(b, m)) {
        moves = vec![uci_move(b, m)];
        board = b.clone();
        board.play_unchecked(m);
    }
    let ms = start.elapsed().as_millis().max(1) as u64;
    emit(&format!(
        "info depth {} multipv {} score {} nodes {} time {} nps {} pv {}",
        r.depth,
        rank,
        score_string(r),
        r.nodes,
        ms,
        r.nodes.saturating_mul(1000) / ms,
        moves.join(" ")
    ));
    if trace {
        let mut child = b.clone();
        child.play_unchecked(m);
        emit(&format!(
            "info string eval depth {} multipv {} move {} static-after-move {} static-pv-end {}",
            r.depth,
            rank,
            uci_move(b, m),
            eval_trace(&child, b.side_to_move()),
            eval_trace(&board, b.side_to_move())
        ));
    }
}
fn root_restrictions(t: &[&str], b: &Board) -> Result<Option<Vec<Move>>, String> {
    let Some(start) = t.iter().position(|&s| s == "searchmoves") else {
        return Ok(None);
    };
    let mut moves = Vec::new();
    for token in &t[start + 1..] {
        if matches!(
            *token,
            "ponder"
                | "wtime"
                | "btime"
                | "winc"
                | "binc"
                | "movestogo"
                | "depth"
                | "nodes"
                | "mate"
                | "movetime"
                | "infinite"
        ) {
            break;
        }
        let m = parse_uci_move(b, token).map_err(|_| format!("invalid searchmove {token}"))?;
        if !b.is_legal(m) {
            return Err(format!("illegal searchmove {token}"));
        }
        if !moves.contains(&m) {
            moves.push(m);
        }
    }
    if moves.is_empty() {
        return Err("searchmoves requires a legal move".into());
    }
    Ok(Some(moves))
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mode = Mode::Seirawan;
    // The subcommand changes only the startup UCI analysis preference;
    // the evaluator, binary, search flags and other options are shared.
    let analysis_at_launch = args.get(1).map(String::as_str) == Some("analysis");
    if args.get(1).map(String::as_str) == Some("--eval") {
        assert_eq!(
            args.get(2).map(String::as_str),
            Some("seirawan"),
            "Only the Seirawan evaluator is supported for play"
        );
    }
    if args.get(1).map(String::as_str) == Some("--score") && args.len() == 4 {
        let m = Mode::parse(&args[2]).expect("mode");
        let b: Board = args[3].parse().expect("FEN");
        println!("{}", evaluate(&b, m));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--terms") && args.len() == 4 {
        let m = Mode::parse(&args[2]).expect("mode");
        let b: Board = args[3].parse().expect("FEN");
        let c = b.side_to_move();
        let values = match m {
            Mode::Material => [evaluate(&b, m), 0, 0, 0, 0],
            Mode::Four => {
                let a = legacy_terms(&b, c).values();
                let z = legacy_terms(&b, !c).values();
                std::array::from_fn(|i| a[i] - z[i])
            }
            Mode::Five => relative_terms(&b, c).values(),
            Mode::Seirawan => seirawan_terms(&b, c).values(),
        };
        println!(
            "force={} time={} space={} pawn_structure={} king_position={} total={}",
            values[0],
            values[1],
            values[2],
            values[3],
            values[4],
            values.iter().sum::<i32>()
        );
        return;
    }
    let mut b = Board::default();
    let mut hist = vec![b.clone()];
    let mut worker: Option<JoinHandle<()>> = None;
    let mut ponder_job: Option<PonderJob> = None;
    let mut saved: Vec<BranchResult> = Vec::new();
    let mut ponder_enabled = false;
    let mut stop = Arc::new(AtomicBool::new(false));
    let mut own_book = false;
    let book = Book::new();
    let mut opening_clock = DeferredClock::default();
    let game_clock = Arc::new(Mutex::new(GameClock::default()));
    let mut adaptive_enabled = false;
    let mut clock_policy = ClockPolicy::default();
    let mut lmr = cfg!(feature = "lmr-experiment");
    let mut aspiration = cfg!(feature = "aspiration-experiment");
    let mut null_pruning = cfg!(feature = "null-pruning");
    let mut futility = cfg!(feature = "futility-pruning");
    let mut reverse_futility = cfg!(feature = "reverse-futility-experiment");
    let mut depth = 12usize;
    let mut threads = 1usize;
    let mut table = Some(Arc::new(Table::new(16)));
    let mut cap = DEFAULT_TIME_MS;
    let mut initial: Option<u64> = None;
    let mut observed: Option<u64> = None;
    let mut inc: Option<u64> = None;
    let mut q = true;
    let mut analysis_mode = analysis_at_launch;
    let mut eval_trace_enabled = false;
    let mut multipv = 1usize;
    for line in io::stdin().lock().lines() {
        let Ok(mut line) = line else {
            break;
        };
        let mut ponder_hit = None;
        if line.trim() == "ponderhit" {
            let Some(job) = ponder_job.take() else {
                continue;
            };
            ponder_hit = Some(Instant::now());
            line = job.command.clone();
            saved = finish_ponder(job, false);
            emit("info string ponderhit; starting normal clock budget");
        }
        let t: Vec<_> = line.split_whitespace().collect();
        if t.is_empty() {
            continue;
        }
        match t[0] {
            "uci" => {
                emit(concat!(
                    "id name Seirawan System Rust ",
                    env!("CARGO_PKG_VERSION")
                ));
                emit("id author Daniel Haskin");
                emit("option name EvalMode type combo default seirawan var seirawan");
                emit("option name MultiPV type spin default 1 min 1 max 218");
                emit(&format!(
                    "option name UCI_AnalyseMode type check default {}",
                    analysis_at_launch
                ));
                emit("option name EvalTrace type check default false");
                emit("option name Ponder type check default false");
                emit("option name OwnBook type check default false");
                emit("option name Hash type spin default 16 min 0 max 128");
                emit("option name Threads type spin default 1 min 1 max 64");
                emit("option name MaxDepth type spin default 12 min 1 max 24");
                emit("option name Quiescence type check default true");
                emit(&format!(
                    "option name LateMoveReductions type check default {}",
                    cfg!(feature = "lmr-experiment")
                ));
                emit(&format!(
                    "option name AspirationWindows type check default {}",
                    cfg!(feature = "aspiration-experiment")
                ));
                emit(&format!(
                    "option name NullMovePruning type check default {}",
                    cfg!(feature = "null-pruning")
                ));
                emit(&format!(
                    "option name FutilityPruning type check default {}",
                    cfg!(feature = "futility-pruning")
                ));
                emit(&format!(
                    "option name ReverseFutilityPruning type check default {}",
                    cfg!(feature = "reverse-futility-experiment")
                ));
                emit("option name MaxTimeMs type spin default 60000 min 20 max 60000");
                emit("option name AdaptiveTime type check default false");
                emit("option name ClockPolicy type combo default surplus15 var legacy var current var surplus15 var surplus12 var surplus10");
                emit("option name InitialTimeMs type spin default -1 min -1 max 86400000");
                emit("option name IncrementMs type spin default -1 min -1 max 3600000");
                emit("uciok");
            }
            "isready" => emit("readyok"),
            "setoption" => {
                halt(&mut worker, &stop);
                if let Some(job) = ponder_job.take() {
                    finish_ponder(job, true);
                }
                saved.clear();
                if let (Some(n), Some(v)) = (
                    t.iter().position(|&s| s == "name"),
                    t.iter().position(|&s| s == "value"),
                ) {
                    if n + 1 < v && v + 1 < t.len() {
                        let k = t[n + 1..v].join(" ");
                        let val = t[v + 1..].join(" ");
                        match k.as_str() {
                            "EvalMode" => {
                                if val != "seirawan" {
                                    emit("info string Only the source-aligned Seirawan evaluator is supported");
                                }
                            }
                            "MultiPV" => {
                                if let Ok(x) = val.parse::<usize>() {
                                    multipv = x.clamp(1, 218);
                                }
                            }
                            "UCI_AnalyseMode" => {
                                analysis_mode = val == "true";
                            }
                            "EvalTrace" => {
                                eval_trace_enabled = val == "true";
                            }
                            "Ponder" => {
                                ponder_enabled = val == "true";
                            }
                            "ClockPolicy" => {
                                if let Some(policy) = ClockPolicy::parse(&val) {
                                    if clock_policy != policy {
                                        game_clock.lock().unwrap().reset();
                                        clock_policy = policy;
                                    }
                                }
                            }
                            "AdaptiveTime" => {
                                if val == "true" || val == "false" {
                                    let enable = val == "true";
                                    if adaptive_enabled != enable {
                                        game_clock.lock().unwrap().reset();
                                    }
                                    adaptive_enabled = enable;
                                }
                            }
                            "LateMoveReductions"
                            | "AspirationWindows"
                            | "NullMovePruning"
                            | "FutilityPruning"
                            | "ReverseFutilityPruning" => {
                                if val == "true" || val == "false" {
                                    let enabled = val == "true";
                                    let option = match k.as_str() {
                                        "LateMoveReductions" => &mut lmr,
                                        "AspirationWindows" => &mut aspiration,
                                        "NullMovePruning" => &mut null_pruning,
                                        "ReverseFutilityPruning" => &mut reverse_futility,
                                        _ => &mut futility,
                                    };
                                    if *option != enabled {
                                        *option = enabled;
                                        // Earlier bounds and ponder seeds may
                                        // reflect a different selective policy.
                                        if let Some(t) = &table {
                                            t.clear();
                                        }
                                    }
                                }
                            }
                            "OwnBook" => {
                                if val == "true" || val == "false" {
                                    let enabled = val == "true";
                                    if own_book != enabled {
                                        opening_clock = DeferredClock::default();
                                        game_clock.lock().unwrap().reset();
                                    }
                                    own_book = enabled;
                                }
                            }
                            "Hash" => {
                                if let Ok(x) = val.parse::<usize>() {
                                    table = if x == 0 {
                                        None
                                    } else {
                                        Some(Arc::new(Table::new(x.min(128))))
                                    };
                                }
                            }
                            "Threads" => {
                                if let Ok(x) = val.parse::<usize>() {
                                    threads = x.clamp(1, 64);
                                }
                            }
                            "MaxDepth" => {
                                if let Ok(x) = val.parse::<usize>() {
                                    depth = x.clamp(1, 24);
                                }
                            }
                            "MaxTimeMs" => {
                                if let Ok(x) = val.parse::<u64>() {
                                    cap = x.clamp(20, 60000);
                                }
                            }
                            "InitialTimeMs" => {
                                if let Ok(x) = val.parse::<i64>() {
                                    let next = if x < 0 {
                                        None
                                    } else {
                                        Some((x as u64).min(86400000))
                                    };
                                    if next != initial {
                                        game_clock.lock().unwrap().reset();
                                    }
                                    initial = next;
                                }
                            }
                            "IncrementMs" => {
                                if let Ok(x) = val.parse::<i64>() {
                                    let next = if x < 0 {
                                        None
                                    } else {
                                        Some((x as u64).min(3600000))
                                    };
                                    if next != inc {
                                        game_clock.lock().unwrap().reset();
                                    }
                                    inc = next;
                                }
                            }
                            "Quiescence" => {
                                if val == "true" || val == "false" {
                                    if q != (val == "true") {
                                        if let Some(t) = &table {
                                            t.clear();
                                        }
                                    }
                                    q = val == "true";
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            "ucinewgame" => {
                halt(&mut worker, &stop);
                if let Some(job) = ponder_job.take() {
                    finish_ponder(job, true);
                }
                saved.clear();
                b = Board::default();
                hist = vec![b.clone()];
                observed = None;
                opening_clock = DeferredClock::default();
                game_clock.lock().unwrap().reset();
                if let Some(t) = &table {
                    t.clear();
                }
            }
            "position" => {
                halt(&mut worker, &stop);
                if let Some(job) = ponder_job.take() {
                    saved = finish_ponder(job, true);
                }
                match pos(&t) {
                    Ok((p, h)) => {
                        b = p;
                        hist = h;
                    }
                    Err(_) => emit("info string invalid position"),
                }
            }
            "eval" => {
                emit(&format!(
                    "info string eval static-root {}",
                    eval_trace(&b, b.side_to_move())
                ));
            }
            "go" => {
                let own_started = ponder_hit.unwrap_or_else(Instant::now);
                halt(&mut worker, &stop);
                if let Some(job) = ponder_job.take() {
                    saved = finish_ponder(job, true);
                }
                if t.contains(&"ponder") {
                    let command = t
                        .iter()
                        .filter(|&&x| x != "ponder")
                        .copied()
                        .collect::<Vec<_>>()
                        .join(" ");
                    saved.clear();
                    ponder_job = Some(PonderJob::start(
                        command,
                        b.clone(),
                        hist.clone(),
                        mode,
                        depth,
                        threads,
                        q,
                        (lmr, aspiration),
                        (null_pruning, futility, reverse_futility),
                        table.clone(),
                    ));
                    continue;
                }
                #[cfg(any(feature = "minor-fortress-experiment", feature = "kpk-draw-experiment"))]
                if let Some(rule) = seirawan_system::endgame::EndgameContext::new(&b).proved_draw()
                {
                    emit(&format!("info string endgame draw proof: {}", rule.trace()));
                }
                let restrictions = match root_restrictions(&t, &b) {
                    Ok(v) => v,
                    Err(e) => {
                        emit(&format!("info string {e}"));
                        emit("bestmove 0000");
                        continue;
                    }
                };
                let infinite = t.contains(&"infinite");
                let sweep = multipv > 1 || restrictions.is_some();
                let analyse = analysis_mode
                    || infinite
                    || sweep
                    || (eval_trace_enabled
                        && value(&t, "wtime").is_none()
                        && value(&t, "btime").is_none());
                if analyse {
                    saved.clear();
                    stop = Arc::new(AtomicBool::new(false));
                    let cancel = Arc::clone(&stop);
                    let p = b.clone();
                    let h = hist.clone();
                    let table = table.clone();
                    let nodes = value(&t, "nodes");
                    let limit = value(&t, "depth")
                        .map(|x| (x as usize).clamp(1, depth))
                        .unwrap_or(depth);
                    let time = value(&t, "movetime").map(Duration::from_millis);
                    let allowed = restrictions.unwrap_or_else(|| legal_moves(&p));
                    let trace = eval_trace_enabled;
                    worker = Some(thread::spawn(move || {
                        let start = Instant::now();
                        if trace {
                            emit(&format!(
                                "info string eval static-root {}",
                                eval_trace(&p, p.side_to_move())
                            ));
                        }
                        let mut s =
                            Search::new(mode, limit, nodes, time, Arc::clone(&cancel), q, true)
                                .with_threads(threads)
                                .with_search_options(lmr, aspiration)
                                .with_pruning_options(null_pruning, futility)
                                .with_reverse_futility(reverse_futility)
                                .with_table(table);
                        let result = if sweep {
                            s.run_analysis(&p, &h, &allowed, multipv, |lines| {
                                for (i, r) in lines.iter().enumerate() {
                                    emit_analysis(&p, *r, i + 1, start, trace);
                                }
                            })
                        } else {
                            s.run(&p, &h, |r| emit_analysis(&p, r, 1, start, trace))
                        };
                        // UCI infinite never emits bestmove before stop, even at depth cap/mate.
                        while infinite && !cancel.load(Ordering::Relaxed) {
                            thread::sleep(Duration::from_millis(10));
                        }
                        emit_move(&p, &h, result.mv, false, mode, q, None, None);
                    }));
                    continue;
                }
                let prefix = if b.side_to_move() == Color::White {
                    "w"
                } else {
                    "b"
                };
                let remaining = value(&t, &format!("{}time", prefix));
                if observed.is_none() {
                    observed = remaining;
                }
                let initial_base = initial.or(observed);
                let increment = value(&t, &format!("{}inc", prefix)).or(inc).unwrap_or(0);
                let explicit = value(&t, "movetime");
                let nodes = value(&t, "nodes");
                let requested_depth = value(&t, "depth");
                // Explicit depth/node/infinite analysis always uses the real engine.
                let timed_game = nodes.is_none()
                    && requested_depth.is_none()
                    && !t.contains(&"infinite")
                    && !t.contains(&"ponder")
                    && !t.contains(&"searchmoves");
                if own_book && timed_game && !opening_clock.started() {
                    if let Some((mv, name)) = book.lookup(&b) {
                        emit(&format!(
                            "info string opening book {}; clock decay deferred",
                            name
                        ));
                        let mut child = b.clone();
                        child.play_unchecked(mv);
                        emit_move(
                            &b,
                            &hist,
                            Some(mv),
                            ponder_enabled,
                            mode,
                            q,
                            table.as_deref(),
                            book.lookup(&child).map(|x| x.0),
                        );
                        saved.clear();
                        continue;
                    }
                }
                let (base, decay_move) = if own_book && timed_game {
                    opening_clock.start_or_continue(b.fullmove_number(), remaining, initial_base)
                } else {
                    (initial_base, b.fullmove_number())
                };
                let maxdepth = requested_depth
                    .map(|x| (x as usize).clamp(1, depth))
                    .unwrap_or(depth);
                let opponent_remaining = value(&t, if prefix == "w" { "btime" } else { "wtime" });
                let two_clock = if timed_game && explicit.is_none() {
                    clock_policy.budget(remaining, opponent_remaining, increment, cap)
                } else {
                    None
                };
                let ms = two_clock.unwrap_or_else(|| {
                    clock_budget_ms(base, increment, decay_move, remaining, cap, explicit)
                });
                if two_clock.is_some() {
                    emit(&format!(
                        "info string clock policy {} own {} ms opponent {} ms",
                        clock_policy.name(),
                        remaining.unwrap(),
                        opponent_remaining.unwrap()
                    ));
                }
                let handoff_ms = ponder_hit.map_or(0, |t| t.elapsed().as_millis() as u64);
                let time = if (nodes.is_some() || requested_depth.is_some())
                    && explicit.is_none()
                    && remaining.is_none()
                {
                    None
                } else {
                    Some(Duration::from_millis(
                        ms.saturating_sub(SEARCH_RESERVE_MS)
                            .saturating_sub(handoff_ms),
                    ))
                };
                if time.is_some() {
                    emit(&format!(
                        "info string clock budget {} ms; move {}; base {} ms; increment {} ms; search move {}",
                        ms,
                        b.fullmove_number(),
                        base.unwrap_or(0),
                        increment,
                        decay_move
                    ));
                }
                // Only ordinary real game-clock commands accrue or spend
                // credit. Explicit movetime, depth and node searches retain
                // their previous semantics and never touch the bank.
                let adaptive_plan = if adaptive_enabled && timed_game && explicit.is_none() {
                    remaining.map(|remaining| {
                        game_clock.lock().unwrap().plan(
                            &b,
                            ms,
                            base.unwrap_or(remaining),
                            remaining,
                            cap,
                        )
                    })
                } else {
                    None
                };
                if let Some(plan) = adaptive_plan {
                    emit(&format!(
                        "info string adaptive clock soft {} ms hard {} ms bank {} ms",
                        plan.soft_ms, plan.hard_ms, plan.bank_before_ms
                    ));
                    let legal = legal_moves(&b);
                    if legal.len() == 1 {
                        let mv = Some(legal[0]);
                        settle_clock(
                            &game_clock,
                            &b,
                            mv,
                            plan,
                            own_started,
                            TimeTarget {
                                ms: 0,
                                reason: TimeReason::Forced,
                            },
                            true,
                        );
                        emit_move(
                            &b,
                            &hist,
                            mv,
                            ponder_enabled,
                            mode,
                            q,
                            table.as_deref(),
                            None,
                        );
                        saved.clear();
                        continue;
                    }
                }
                // Fixed depth/node analysis remains independent and reproducible.
                let seed = if timed_game {
                    saved
                        .iter()
                        .find(|r| r.matches(&b, &hist) && r.result.depth > 0)
                        .map(|r| r.result)
                } else {
                    None
                };
                if let Some(seed) = seed {
                    emit(&format!(
                        "info string ponder reuse depth {} on actual position",
                        seed.depth
                    ));
                } else if !saved.is_empty() {
                    emit("info string ponder miss; shared table retained");
                }
                saved.clear();
                stop = Arc::new(AtomicBool::new(false));
                let cancel = Arc::clone(&stop);
                let cancelled = Arc::clone(&cancel);
                let clock = Arc::clone(&game_clock);
                let p = b.clone();
                let h = hist.clone();
                let current_mode = mode;
                let qq = q;
                let shared_table = table.clone();
                let return_ponder = ponder_enabled && timed_game;
                worker = Some(thread::spawn(move || {
                    let mut s = Search::new(current_mode, maxdepth, nodes, time, cancel, qq, true)
                        .with_threads(threads)
                        .with_search_options(lmr, aspiration)
                        .with_pruning_options(null_pruning, futility)
                        .with_reverse_futility(reverse_futility)
                        .with_table(shared_table.clone())
                        .with_seed(seed);
                    if let Some(plan) = adaptive_plan {
                        s = s.with_adaptive_time(own_started, plan);
                    }
                    let r = s.run(&p, &h, |r| {
                        if let Some(m) = r.mv {
                            let mut board = p.clone();
                            let mut moves = Vec::new();
                            for mv in r.pv.iter() {
                                if !board.is_legal(mv) {
                                    break;
                                }
                                moves.push(uci_move(&board, mv));
                                board.play_unchecked(mv);
                            }
                            if moves
                                .first()
                                .map_or(true, |first| first != &uci_move(&p, m))
                            {
                                moves = vec![uci_move(&p, m)];
                            }
                            emit(&format!(
                                "info depth {} score {} nodes {} pv {}",
                                r.depth,
                                score_string(r),
                                r.nodes,
                                moves.join(" ")
                            ));
                        }
                    });
                    emit(&format!(
                        "info string tt hits {} cutoffs {} prior-search hits {} prior-search cutoffs {} lazy preferred tried {} cutoffs {} lmr tried {} double {} researched {} aspiration tried {} low {} high {} null tried {} cutoffs {} futile skipped {} reverse futile {} candidates {} children built {} check fallbacks {} eval hits {} misses {} quiet staged {} unsorted {}",
                        s.tt_hits, s.tt_cutoffs, s.tt_prior_hits, s.tt_prior_cutoffs,
                        s.lazy_preferred_tried, s.lazy_preferred_cutoffs, s.lmr_tried, s.lmr_double, s.lmr_researched, s.aspiration_tries, s.aspiration_low, s.aspiration_high, s.null_tries, s.null_cutoffs, s.futility_skipped, s.reverse_futility_cutoffs, s.candidates_generated.get(), s.children_built.get(), s.check_fallbacks.get(), s.eval_hits, s.eval_misses, s.picker_quiets_staged, s.picker_quiets_unsorted
                    ));
                    if let (Some(plan), Some(target)) = (adaptive_plan, s.adaptive_target()) {
                        settle_clock(
                            &clock,
                            &p,
                            r.mv,
                            plan,
                            own_started,
                            target,
                            !cancelled.load(Ordering::Relaxed),
                        );
                    }
                    emit_move(
                        &p,
                        &h,
                        r.mv,
                        return_ponder,
                        current_mode,
                        qq,
                        shared_table.as_deref(),
                        None,
                    );
                }));
            }
            "stop" => {
                halt(&mut worker, &stop);
                if let Some(job) = ponder_job.take() {
                    saved = finish_ponder(job, true);
                }
            }
            "quit" => {
                halt(&mut worker, &stop);
                if let Some(job) = ponder_job.take() {
                    finish_ponder(job, false);
                }
                break;
            }
            _ => {}
        }
    }
    halt(&mut worker, &stop);
    if let Some(job) = ponder_job.take() {
        finish_ponder(job, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn game_bank_continuity_and_restart() {
        let mut c = GameClock::default();
        let start = Board::default();
        let p = c.plan(&start, 1000, 300_000, 300_000, 60_000);
        let m = parse_uci_move(&start, "e2e4").unwrap();
        assert_eq!(c.settle(&start, Some(m), p, 480, true), 500);
        let mut next = start.clone();
        next.play_unchecked(m);
        next.play_unchecked(parse_uci_move(&next, "e7e5").unwrap());
        let p = c.plan(&next, 1000, 300_000, 300_000, 60_000);
        assert_eq!((p.bank_before_ms, p.hard_ms), (500, 1500));
        let m = parse_uci_move(&next, "g1f3").unwrap();
        c.settle(&next, Some(m), p, 480, true);
        let repeat = c.plan(&next, 1000, 300_000, 300_000, 60_000);
        assert_eq!(repeat.bank_before_ms, 0);
        c.settle(&next, Some(m), repeat, 0, true);
        c.reset();
        assert_eq!(
            c.plan(&start, 1000, 300_000, 300_000, 60_000)
                .bank_before_ms,
            0
        );
    }
}
