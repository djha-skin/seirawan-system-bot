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
        Some(base) if increment == 0 => base / 100,
        Some(base) if move_number <= 60 => base / 60 + increment,
        Some(_) => increment,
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
    fn clock() {
        assert_eq!(
            clock_budget_ms(Some(300000), 3000, 60, None, 60000, None),
            8000
        );
        assert_eq!(
            clock_budget_ms(Some(300000), 3000, 61, None, 60000, None),
            3000
        );
        assert_eq!(
            clock_budget_ms(Some(600000), 5000, 1, None, 60000, None),
            15000
        );
        assert_eq!(
            clock_budget_ms(Some(300000), 0, 61, None, 60000, None),
            3000
        );
        assert_eq!(
            clock_budget_ms(Some(300000), 3000, 61, Some(50), 60000, None),
            0
        );
    }
}
