//! Original geometric clock allocation plus optional adaptive own-turn targets.
pub const DEFAULT_TIME_MS: u64 = 60000;
pub const DEFAULT_UNTIMED_MS: u64 = 2000;
pub const CLOCK_RESERVE_MS: u64 = 120;
pub const SEARCH_RESERVE_MS: u64 = 20;
pub fn clock_budget_ms(
    initial: Option<u64>,
    increment: u64,
    move_number: u16,
    remaining: Option<u64>,
    cap: u64,
    explicit: Option<u64>,
) -> u64 {
    let mut budget = match initial {
        None => explicit.unwrap_or(DEFAULT_UNTIMED_MS),
        Some(base) => {
            // A geometric series allocates at most 90% of the initial time;
            // the extra component halves every 20 moves and approaches zero.
            let r = 2.0_f64.powf(-1.0 / 20.0);
            let extra =
                (0.9 * base as f64 * (1.0 - r) * r.powi(move_number.saturating_sub(1) as i32))
                    .floor() as u64;
            increment.saturating_add(extra)
        }
    };
    budget = budget.min(cap);
    if let Some(s) = explicit {
        budget = budget.min(s);
    }
    if let Some(r) = remaining {
        budget = budget.min(r.saturating_sub(CLOCK_RESERVE_MS));
    }
    budget
}
/// Alternative clock-controller policies. Board evaluation and search rules
/// are deliberately independent of the clock opponent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClockPolicy {
    Legacy,
    Current,
    #[default]
    Surplus15,
    Surplus12,
    Surplus10,
}
impl ClockPolicy {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "legacy" => Self::Legacy,
            "current" => Self::Current,
            "surplus15" => Self::Surplus15,
            "surplus12" => Self::Surplus12,
            "surplus10" => Self::Surplus10,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Legacy => "legacy",
            Self::Current => "current",
            Self::Surplus15 => "surplus15",
            Self::Surplus12 => "surplus12",
            Self::Surplus10 => "surplus10",
        }
    }
    fn surplus_half_life(self) -> Option<f64> {
        match self {
            Self::Legacy => None,
            Self::Current => Some(20.0),
            Self::Surplus15 => Some(15.0),
            Self::Surplus12 => Some(12.0),
            Self::Surplus10 => Some(10.0),
        }
    }
    /// Recompute from the live clock each turn. Equal/behind clocks use
    /// the slow 20-move fraction; only a positive surplus decays faster.
    /// None retains the original scheduler (including missing opponent clocks).
    pub fn budget(
        self,
        own_ms: Option<u64>,
        opponent_ms: Option<u64>,
        increment: u64,
        cap: u64,
    ) -> Option<u64> {
        let own = own_ms?;
        let opponent = opponent_ms?;
        let half_life = self.surplus_half_life()?;
        let shared = own.min(opponent);
        let surplus = own.saturating_sub(opponent);
        let fraction = |h: f64| 1.0 - 2.0_f64.powf(-1.0 / h);
        let extra = (0.9 * (shared as f64 * fraction(20.0) + surplus as f64 * fraction(half_life)))
            .floor() as u64;
        Some(
            increment
                .saturating_add(extra)
                .min(cap)
                .min(own.saturating_sub(CLOCK_RESERVE_MS)),
        )
    }
}
/// Saved time is never borrowed from a future move. Keep at most ten percent
/// of the game's initial clock (and at most 30 seconds) as explicit credit.
#[derive(Default)]
pub struct TimeBank {
    ms: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdaptivePlan {
    pub soft_ms: u64,
    pub hard_ms: u64,
    pub bank_before_ms: u64,
    bank_limit_ms: u64,
}
impl TimeBank {
    pub fn reset(&mut self) {
        self.ms = 0;
    }
    pub fn plan(
        &mut self,
        soft_ms: u64,
        initial_ms: u64,
        remaining_ms: u64,
        cap: u64,
    ) -> AdaptivePlan {
        let bank_limit_ms = (initial_ms / 10).min(30_000);
        self.ms = self.ms.min(bank_limit_ms);
        let absolute = cap.min(remaining_ms.saturating_sub(CLOCK_RESERVE_MS));
        let soft_ms = soft_ms.min(absolute);
        // Additional effort is capped at 50% of normal allowance, available
        // previously saved time, configured ceiling, and actual clock.
        let extension = (soft_ms / 2).min(self.ms);
        let hard_ms = soft_ms.saturating_add(extension).min(absolute);
        AdaptivePlan {
            soft_ms,
            hard_ms,
            bank_before_ms: self.ms,
            bank_limit_ms,
        }
    }
    /// Charge real own-clock elapsed time plus the existing search reserve.
    /// Externally interrupted searches may spend bank, but may not create it.
    pub fn settle(&mut self, plan: AdaptivePlan, elapsed_ms: u64, allow_credit: bool) -> u64 {
        let charged = elapsed_ms.saturating_add(SEARCH_RESERVE_MS);
        self.ms = if charged > plan.soft_ms {
            self.ms.saturating_sub(charged - plan.soft_ms)
        } else if allow_credit {
            self.ms
                .saturating_add(plan.soft_ms - charged)
                .min(plan.bank_limit_ms)
        } else {
            self.ms
        };
        self.ms
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeReason {
    Normal,
    Stable,
    Unstable,
    Falling,
    Forced,
}
impl TimeReason {
    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Stable => "stable",
            Self::Unstable => "unstable",
            Self::Falling => "falling",
            Self::Forced => "forced",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeTarget {
    pub ms: u64,
    pub reason: TimeReason,
}
/// Search observations are from completed root iterations only. A speculative
/// seed counts as one observation (not a fabricated history of earlier plies).
pub struct MoveStability<M> {
    plan: AdaptivePlan,
    recent: [Option<(usize, M, i32)>; 3],
    target: TimeTarget,
}
impl<M: Copy + Eq> MoveStability<M> {
    pub fn new(plan: AdaptivePlan) -> Self {
        Self {
            plan,
            recent: [None; 3],
            target: TimeTarget {
                ms: plan.soft_ms,
                reason: TimeReason::Normal,
            },
        }
    }
    pub fn target(&self) -> TimeTarget {
        self.target
    }
    pub fn observe(&mut self, depth: usize, mv: M, score: i32) -> TimeTarget {
        if depth == 0 || self.recent[0].is_some_and(|(d, _, _)| depth <= d) {
            return self.target;
        }
        self.recent.rotate_right(1);
        self.recent[0] = Some((depth, mv, score));
        let previous = self.recent[1..].iter().flatten();
        let falling = previous
            .clone()
            .any(|&(_, _, s)| s.saturating_sub(score) >= 40);
        let unstable = previous.clone().any(|&(_, m, _)| m != mv);
        let (low, high) = previous.fold((score, score), |(low, high), &(_, _, s)| {
            (low.min(s), high.max(s))
        });
        let stable = self.recent[2].is_some() && !unstable && high.abs_diff(low) <= 15;
        self.target = if depth < 4 {
            TimeTarget {
                ms: self.plan.soft_ms,
                reason: TimeReason::Normal,
            }
        } else if falling {
            TimeTarget {
                ms: self.plan.hard_ms,
                reason: TimeReason::Falling,
            }
        } else if unstable {
            TimeTarget {
                ms: self.plan.hard_ms,
                reason: TimeReason::Unstable,
            }
        } else if stable {
            TimeTarget {
                ms: (self.plan.soft_ms.saturating_mul(3) / 5)
                    .max(40)
                    .min(self.plan.soft_ms),
                reason: TimeReason::Stable,
            }
        } else {
            TimeTarget {
                ms: self.plan.soft_ms,
                reason: TimeReason::Normal,
            }
        };
        self.target
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_clock_budget_matches_formula_and_bounds() {
        let p = ClockPolicy::Surplus15;
        assert_eq!(
            p.budget(Some(209_920), Some(18_060), 3000, 60_000),
            Some(11_351)
        );
        assert_eq!(p.budget(Some(100), Some(0), 3000, 60_000), Some(0));
        assert_eq!(p.budget(Some(150), Some(0), 3000, 60_000), Some(30));
        assert_eq!(p.budget(Some(300_000), Some(0), 3000, 1000), Some(1000));
        assert_eq!(p.budget(None, Some(100), 0, 60_000), None);
        assert_eq!(p.budget(Some(100), None, 0, 60_000), None);
        assert_eq!(
            ClockPolicy::Legacy.budget(Some(100_000), Some(0), 3000, 60_000),
            None
        );
        for own in [0, 120, 121, 1000, 60_000, 300_000, 86_400_000, u64::MAX] {
            for inc in [0, 1000, 3000, u64::MAX] {
                let current = ClockPolicy::Current
                    .budget(Some(own), Some(own), inc, 60_000)
                    .unwrap();
                let mut previous = current;
                for policy in [
                    ClockPolicy::Surplus15,
                    ClockPolicy::Surplus12,
                    ClockPolicy::Surplus10,
                ] {
                    assert_eq!(
                        policy.budget(Some(own), Some(own), inc, 60_000),
                        Some(current)
                    );
                    assert_eq!(
                        policy.budget(Some(own), Some(u64::MAX), inc, 60_000),
                        Some(current)
                    );
                    let ahead = policy.budget(Some(own), Some(0), inc, 60_000).unwrap();
                    assert!(ahead >= previous);
                    assert!(ahead <= 60_000 && ahead <= own.saturating_sub(CLOCK_RESERVE_MS));
                    previous = ahead;
                }
            }
        }
    }
    #[test]
    fn two_clock_recomputed_budget_reserves_clock() {
        for policy in [
            ClockPolicy::Current,
            ClockPolicy::Surplus15,
            ClockPolicy::Surplus12,
            ClockPolicy::Surplus10,
        ] {
            for initial in [1000u64, 60_000, 300_000] {
                for inc in [0, 1000, 3000] {
                    let mut own = initial;
                    for _ in 0..1000 {
                        let budget = policy
                            .budget(Some(own), Some(own / 10), inc, 60_000)
                            .unwrap();
                        assert!(budget <= own.saturating_sub(CLOCK_RESERVE_MS));
                        own = own - budget + inc;
                    }
                }
            }
        }
    }
    #[test]
    fn decay_is_monotone_and_bounded() {
        for base in [60_000, 300_000, 600_000] {
            for inc in [0, 3000, 5000] {
                let mut last = u64::MAX;
                let mut used = 0;
                for m in 1..=1000 {
                    let t = clock_budget_ms(Some(base), inc, m, None, u64::MAX, None);
                    assert!(t <= last && t >= inc);
                    used += t - inc;
                    last = t;
                }
                assert!(used <= base * 9 / 10);
                assert_eq!(last, inc);
            }
        }
        assert_eq!(
            clock_budget_ms(Some(300000), 3000, 1, None, 60000, None),
            12197
        );
        assert_eq!(
            clock_budget_ms(Some(300000), 3000, 1, None, 60000, Some(10000)),
            10000
        );
        assert_eq!(clock_budget_ms(None, 0, 1, None, 60000, Some(2500)), 2500);
    }
    #[test]
    fn adaptive_clock_uses_only_saved_time_and_respects_caps() {
        let mut bank = TimeBank::default();
        let first = bank.plan(1000, 300_000, 10_000, 60_000);
        assert_eq!(
            (first.soft_ms, first.hard_ms, first.bank_before_ms),
            (1000, 1000, 0)
        );
        assert_eq!(bank.settle(first, 480, true), 500);
        let extra = bank.plan(1000, 300_000, 10_000, 60_000);
        assert_eq!((extra.soft_ms, extra.hard_ms), (1000, 1500));
        assert_eq!(bank.settle(extra, 1480, true), 0);
        let cancel = bank.plan(1000, 300_000, 10_000, 60_000);
        assert_eq!(bank.settle(cancel, 0, false), 0);
        let tiny = bank.plan(1000, 300_000, 110, 60_000);
        assert_eq!((tiny.soft_ms, tiny.hard_ms), (0, 0));
        let mut total_soft = 0;
        let mut total_charge = 0;
        for m in 1..1000 {
            let remaining = 300_000;
            let soft = clock_budget_ms(Some(300_000), 3000, m, Some(remaining), 60000, None);
            let p = bank.plan(soft, 300_000, remaining, 60000);
            assert!(p.hard_ms <= soft + soft / 2 && p.hard_ms <= remaining - CLOCK_RESERVE_MS);
            let use_ms = if m % 2 == 0 { p.hard_ms } else { p.soft_ms / 2 };
            total_soft += p.soft_ms;
            total_charge += use_ms;
            bank.settle(p, use_ms.saturating_sub(SEARCH_RESERVE_MS), true);
            assert!(total_charge <= total_soft);
        }
        bank.reset();
        assert_eq!(bank.plan(1000, 300_000, 10_000, 60_000).bank_before_ms, 0);
        let p = bank.plan(1000, 300_000, 10_000, 1100);
        bank.settle(p, 0, true);
        let p = bank.plan(1000, 300_000, 10_000, 1100);
        assert_eq!(p.hard_ms, 1100);
        let p = bank.plan(1000, 300_000, 1170, 1100);
        assert_eq!(p.hard_ms, 1050);
    }
    #[test]
    fn adaptive_iteration_targets_are_bounded_and_seed_is_one_observation() {
        let mut bank = TimeBank::default();
        let p = bank.plan(1000, 300_000, 10_000, 60_000);
        bank.settle(p, 0, true);
        let p = bank.plan(1000, 300_000, 10_000, 60_000);
        let mut timer = MoveStability::new(p);
        assert_eq!(timer.observe(5, 'a', 50).reason, TimeReason::Normal);
        assert_eq!(timer.observe(5, 'a', 50).reason, TimeReason::Normal);
        assert_eq!(timer.observe(6, 'a', 52).reason, TimeReason::Normal);
        assert_eq!(
            timer.observe(7, 'a', 48),
            TimeTarget {
                ms: 600,
                reason: TimeReason::Stable
            }
        );
        assert_eq!(
            timer.observe(8, 'b', 47),
            TimeTarget {
                ms: 1500,
                reason: TimeReason::Unstable
            }
        );
        assert_eq!(
            timer.observe(9, 'b', 0),
            TimeTarget {
                ms: 1500,
                reason: TimeReason::Falling
            }
        );
        assert_eq!(timer.observe(10, 'b', 1).reason, TimeReason::Falling);
        assert_eq!(
            timer.observe(11, 'b', 0),
            TimeTarget {
                ms: 600,
                reason: TimeReason::Stable
            }
        );
    }
    #[test]
    fn clock() {
        assert_eq!(
            clock_budget_ms(Some(300000), 3000, 60, None, 60000, None),
            4190
        );
        assert_eq!(
            clock_budget_ms(Some(300000), 3000, 61, None, 60000, None),
            4149
        );
        assert_eq!(
            clock_budget_ms(Some(600000), 5000, 1, None, 60000, None),
            23394
        );
        assert_eq!(
            clock_budget_ms(Some(300000), 0, 61, None, 60000, None),
            1149
        );
        assert_eq!(
            clock_budget_ms(Some(300000), 3000, 61, Some(50), 60000, None),
            0
        );
    }
}
