//! Measures of performance. These are ratios for people to read, so they use floating point numbers.

use crate::waterfall::days;
use jiff::civil::Date;

/// Money that an investor pays (below zero) or receives on a day.
pub type Flows = [(Date, f64)];

/// The yearly rate at which all flows together are worth nothing. A year has 365 days, as in Excel's XIRR.
/// None if the flows never change sign.
pub fn irr(flows: &Flows) -> Option<f64> {
    let first = flows.iter().filter(|flow| flow.1 != 0.0).map(|flow| flow.0).min()?;
    let worth = |rate: f64| -> f64 {
        flows
            .iter()
            .map(|&(date, amount)| amount * (1.0 + rate).powf(-f64::from(days(first, date)) / 365.0))
            .sum()
    };
    // Halving finds a root for sure, once the ends have different signs.
    let mut low = -0.999_999;
    let mut high = 1.0;
    while worth(low) * worth(high) > 0.0 {
        high = high * 2.0 + 1.0;
        if high > 1e6 {
            return None;
        }
    }
    let rising = worth(high) > 0.0;
    while high - low > 1e-13 * high.max(1.0) {
        let middle = (low + high) / 2.0;
        if (worth(middle) > 0.0) == rising {
            high = middle;
        } else {
            low = middle;
        }
    }
    Some((low + high) / 2.0)
}

/// Levels of an index on certain days.
pub struct Index(pub Vec<(Date, f64)>);

impl Index {
    /// Between two days the index grows at a constant rate. None outside of the days that are known.
    fn level(&self, date: Date) -> Option<f64> {
        let after = self.0.iter().position(|level| level.0 >= date)?;
        let (end, high) = self.0[after];
        if end == date {
            return Some(high);
        }
        let (start, low) = *self.0.get(after.checked_sub(1)?)?;
        let part = f64::from(days(start, date)) / f64::from(days(start, end));
        Some(low * (high / low).powf(part))
    }

    /// What each flow is worth on the last day if it had grown with the index.
    fn grown(&self, flows: &Flows, last: Date) -> Option<Vec<(Date, f64)>> {
        let end = self.level(last)?;
        flows.iter().map(|&(date, amount)| Some((date, amount * end / self.level(date)?))).collect()
    }
}

/// Compared with buying the index on the same days.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct AgainstIndex {
    /// Kaplan and Schoar: what investors received, over what they paid. Above 1 is better than the index.
    pub ks_pme: f64,
    /// Direct Alpha: how much more a year than the index.
    pub direct_alpha: Option<f64>,
}

pub fn against_index(flows: &Flows, index: &Index) -> Option<AgainstIndex> {
    let last = flows.iter().map(|flow| flow.0).max()?;
    let grown = index.grown(flows, last)?;
    let sum = |sign: f64| grown.iter().map(|flow| (flow.1 * sign).max(0.0)).sum::<f64>();
    (sum(-1.0) > 0.0).then(|| AgainstIndex { ks_pme: sum(1.0) / sum(-1.0), direct_alpha: irr(&grown) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn a_plain_year() {
        let flows = [(date(2026, 1, 1), -100.0), (date(2027, 1, 1), 112.0)];
        assert!((irr(&flows).unwrap() - 0.12).abs() < 1e-9);
        assert_eq!(irr(&flows[..1]), None);
        assert_eq!(irr(&[]), None);
    }

    #[test]
    fn almost_everything_lost() {
        let flows = [(date(2026, 1, 1), -100.0), (date(2027, 1, 1), 1.0)];
        assert!((irr(&flows).unwrap() + 0.99).abs() < 1e-9);
    }

    #[test]
    fn the_index_itself_is_no_better_than_the_index() {
        let index = Index(vec![(date(2026, 1, 1), 100.0), (date(2028, 1, 1), 121.0)]);
        let flows = [(date(2026, 1, 1), -50.0), (date(2027, 1, 1), 55.0)];
        let same = against_index(&flows, &index).unwrap();
        assert!((same.ks_pme - 1.0).abs() < 1e-9);
        assert!(same.direct_alpha.unwrap().abs() < 1e-9);
        assert!(against_index(&[(date(2025, 1, 1), -1.0)], &index).is_none());
    }
}
