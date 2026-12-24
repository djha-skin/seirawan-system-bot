//! Daniel's game time policy, identical to the Python reference.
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
#[cfg(test)]
mod tests {
    use super::*;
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
