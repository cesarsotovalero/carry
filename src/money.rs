//! Amounts in whole cents, and the three places where an amount is rounded.

use rust_decimal::{Decimal, RoundingStrategy, prelude::ToPrimitive};

/// One hundredth of a krona, a euro or a dollar.
pub type Cents = i64;

/// The nearest cent, with half a cent away from zero. For fees and interest.
pub fn round(value: Decimal) -> Cents {
    cents(value.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero))
}

/// The whole cents in an amount. For carried interest, so that a fraction goes to the investors.
pub fn floor(value: Decimal) -> Cents {
    cents(value.floor())
}

fn cents(value: Decimal) -> Cents {
    value.to_i64().expect("the limits on the input keep every amount far below the largest number of cents")
}

/// Divides an amount by weight. The cents that are left go to the largest fractions, and to the first
/// of two equal ones, so that the parts always add up to the amount.
pub fn split(total: Cents, weights: &[Cents]) -> Vec<Cents> {
    let sum: i128 = weights.iter().map(|&w| w as i128).sum();
    if sum == 0 {
        return vec![0; weights.len()];
    }
    let exact = |i: usize| total as i128 * weights[i] as i128;
    let mut parts: Vec<Cents> = (0..weights.len()).map(|i| (exact(i) / sum) as Cents).collect();
    let mut order: Vec<usize> = (0..weights.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(exact(i) % sum));
    let left = total - parts.iter().sum::<Cents>();
    order[..left as usize].iter().for_each(|&i| parts[i] += 1);
    parts
}

/// What 1 grows to after each number of days, at a yearly rate that is compounded once a year.
/// A year has 365 days, as in the internal rate of return.
pub fn growth(rate: Decimal, days: usize) -> Vec<Decimal> {
    let year = Decimal::ONE + rate;
    // The 365th root of the year, with Newton's method from the closest floating point number.
    let start = year.to_f64().expect("a rate is a small number").powf(1.0 / 365.0);
    let mut day = Decimal::from_f64_retain(start).expect("a rate is a small number");
    for _ in 0..3 {
        let power = (0..364).fold(Decimal::ONE, |power, _| power * day);
        day -= (power * day - year) / (power * Decimal::from(365));
    }
    let mut factors = vec![Decimal::ONE];
    for _ in 0..days {
        factors.push(factors[factors.len() - 1] * day);
    }
    factors
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    #[test]
    fn parts_add_up() {
        assert_eq!(split(100, &[1, 1, 1]), [34, 33, 33]);
        assert_eq!(split(5, &[0, 7, 3]), [0, 4, 1]);
        assert_eq!(split(0, &[2, 1]), [0, 0]);
        assert_eq!(split(100, &[0, 0]), [0, 0]);
    }

    #[test]
    fn a_year_of_days_is_a_year() {
        let factors = growth(dec!(0.08), 730);
        assert!((factors[365] - dec!(1.08)).abs() < dec!(1e-20));
        assert!((factors[730] - dec!(1.1664)).abs() < dec!(1e-20));
        assert_eq!(growth(Decimal::ZERO, 2), [Decimal::ONE; 3]);
    }
}
