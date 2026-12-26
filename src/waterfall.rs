//! Divides one payment between an investor and the manager, line by line.
//!
//! Each line with a target has an account for each investor. Contributions go in, everything that the investor
//! receives comes out, and it grows with the hurdle. The target is reached when the account is empty.

use crate::{
    fund::{Fund, Target, Tier},
    money::{Cents, floor, growth, round},
};
use jiff::civil::Date;
use rust_decimal::Decimal;

/// What one line of the waterfall gave to the investor and to the manager.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Paid {
    pub investors: Cents,
    pub manager: Cents,
}

/// What one investor is owed, for each line of the waterfall.
#[derive(Clone, Debug)]
pub struct Accounts {
    lines: Vec<Account>,
    /// Contributions that are not returned yet. Profit that is divided once stays profit: it doesn't return
    /// a contribution that comes later.
    capital: Decimal,
    /// Payments to the investor and to the manager above the returned contributions.
    profit: Decimal,
    /// The part of the profit that went to the manager.
    carry: Decimal,
    last: Date,
}

/// Below zero when the investor has more than the target.
#[derive(Clone, Copy, Debug, Default)]
struct Account {
    /// The balance. With simple interest, only the contributions.
    capital: Decimal,
    /// Simple interest, which earns no interest itself.
    interest: Decimal,
}

impl Account {
    fn balance(&self) -> Decimal {
        self.capital + self.interest
    }

    /// Simple interest: a contribution first uses up what the investor had too much.
    fn contribute(&mut self, amount: Decimal, interest: Decimal) {
        self.interest += interest;
        let ahead = (-self.interest).clamp(Decimal::ZERO, amount);
        self.interest += ahead;
        self.capital += amount - ahead;
    }

    /// Simple interest: a payment first returns contributions.
    fn pay(&mut self, amount: Decimal) {
        let returned = amount.min(self.capital);
        self.capital -= returned;
        self.interest -= amount - returned;
    }
}

pub struct Waterfall<'a> {
    tiers: &'a [Tier],
    /// For each line with a compounding hurdle: what 1 grows to after each number of days.
    growth: Vec<Vec<Decimal>>,
}

impl<'a> Waterfall<'a> {
    pub fn new(fund: &'a Fund, until: Date) -> Self {
        let days = days(fund.terms.first_closing, until).max(0) as usize;
        let growth = fund
            .tiers
            .iter()
            .map(|tier| match tier.until {
                Some(Target::Earn { rate, simple: false }) => growth(rate, days),
                _ => Vec::new(),
            })
            .collect();
        Waterfall { tiers: &fund.tiers, growth }
    }

    pub fn accounts(&self, start: Date) -> Accounts {
        Accounts {
            lines: vec![Account::default(); self.tiers.len()],
            capital: Decimal::ZERO,
            profit: Decimal::ZERO,
            carry: Decimal::ZERO,
            last: start,
        }
    }

    /// Puts a contribution into the accounts, with the hurdle that it has earned since a day.
    pub fn contribute(&self, accounts: &mut Accounts, amount: Decimal, since: Date, today: Date) {
        self.grow(accounts, today);
        accounts.capital += amount;
        for (i, account) in accounts.lines.iter_mut().enumerate() {
            match self.tiers[i].until {
                Some(Target::Multiple(times)) => account.capital += amount * times,
                Some(Target::Earn { simple: false, .. }) => {
                    account.capital += amount * self.growth[i][days(since, today) as usize]
                }
                Some(Target::Earn { rate, simple: true }) => {
                    account.contribute(amount, amount * rate * years(since, today))
                }
                Some(Target::Returned | Target::Share(_)) | None => {}
            }
        }
    }

    fn grow(&self, accounts: &mut Accounts, today: Date) {
        for (i, account) in accounts.lines.iter_mut().enumerate() {
            match self.tiers[i].until {
                Some(Target::Earn { simple: false, .. }) => {
                    account.capital *= self.growth[i][days(accounts.last, today) as usize]
                }
                Some(Target::Earn { rate, simple: true }) => {
                    account.interest += account.capital * rate * years(accounts.last, today)
                }
                _ => {}
            }
        }
        accounts.last = today;
    }

    /// Divides an amount that arrives today. One entry for each line of the waterfall.
    pub fn divide(&self, accounts: &mut Accounts, amount: Cents, today: Date) -> Vec<Paid> {
        self.grow(accounts, today);
        let state = &*accounts;
        let steps = self.run(Decimal::from(amount), |i, target, investors, manager| match target {
            Target::Share(part) => {
                let returned = investors.min(state.capital);
                let carry = state.carry + manager;
                missing(part, state.profit + investors + manager - returned, carry)
            }
            Target::Returned => state.capital - investors,
            Target::Multiple(_) | Target::Earn { .. } => state.lines[i].balance() - investors,
        });
        // Fractions of a cent carry over to the next line, so that all lines together are off by less than one.
        let (mut investors, mut manager) = (Decimal::ZERO, Decimal::ZERO);
        let mut before = Paid::default();
        let paid: Vec<Paid> = steps
            .into_iter()
            .map(|step| {
                investors += step.0;
                manager += step.1;
                let now =
                    Paid { investors: round(investors + manager) - floor(manager), manager: floor(manager) };
                let paid = Paid {
                    investors: now.investors - before.investors,
                    manager: now.manager - before.manager,
                };
                before = now;
                paid
            })
            .collect();
        let investors = Decimal::from(before.investors);
        let returned = investors.min(accounts.capital);
        accounts.capital -= returned;
        accounts.profit += Decimal::from(amount) - returned;
        accounts.carry += Decimal::from(before.manager);
        for (account, tier) in accounts.lines.iter_mut().zip(self.tiers) {
            match tier.until {
                Some(Target::Earn { simple: true, .. }) => account.pay(investors),
                _ => account.capital -= investors,
            }
        }
        paid
    }

    /// The carried interest that the manager is entitled to when the fund ends: the waterfall runs once more, over
    /// all contributions and all payments of the whole fund at once.
    pub fn entitled(
        &self,
        contributions: &[(Date, Decimal)],
        received: &[(Date, Cents)],
        carry: Cents,
        today: Date,
    ) -> Decimal {
        let paid_in: Decimal = contributions.iter().map(|c| c.1).sum();
        let total = received.iter().map(|r| r.1).sum::<Cents>();
        let steps = self.run(Decimal::from(total + carry), |i, target, investors, manager| match target {
            Target::Returned => paid_in - investors,
            Target::Multiple(times) => paid_in * times - investors,
            Target::Share(part) => missing(part, investors + manager - paid_in, manager),
            Target::Earn { rate, simple } => {
                let lacks = if simple {
                    simple_balance(contributions, received, rate, today)
                } else {
                    let grown = |date, amount| amount * self.growth[i][days(date, today) as usize];
                    let owed: Decimal = contributions.iter().map(|&(date, amount)| grown(date, amount)).sum();
                    let paid: Decimal =
                        received.iter().map(|&(date, amount)| grown(date, amount.into())).sum();
                    let mut lacks = owed - paid;
                    // Investors got more than the hurdle. The last payments are the ones that were not needed.
                    let mut unneeded = Decimal::ZERO;
                    for &(date, amount) in received.iter().rev() {
                        if lacks >= Decimal::ZERO {
                            break;
                        }
                        let growth = self.growth[i][days(date, today) as usize];
                        let part = (-lacks / growth).min(amount.into());
                        unneeded += part;
                        lacks += part * growth;
                    }
                    lacks - unneeded
                };
                Decimal::from(total) + lacks - investors
            }
        });
        steps.into_iter().map(|step| step.1).sum()
    }

    /// Passes an amount through all lines. `room` says how much investors still need, or for a share of the profit,
    /// what the manager lacks, after what the lines before it paid. Returns what investors and the manager get.
    fn run(
        &self,
        amount: Decimal,
        room: impl Fn(usize, Target, Decimal, Decimal) -> Decimal,
    ) -> Vec<(Decimal, Decimal)> {
        let mut left = amount;
        let (mut investors, mut manager) = (Decimal::ZERO, Decimal::ZERO);
        let mut steps = Vec::with_capacity(self.tiers.len());
        for (i, tier) in self.tiers.iter().enumerate() {
            let other = Decimal::ONE - tier.investors;
            let taken = match tier.until {
                None => left,
                Some(target) => {
                    // Each unit that passes brings the target closer by this much.
                    let speed = if let Target::Share(part) = target { other - part } else { tier.investors };
                    (room(i, target, investors, manager) / speed).clamp(Decimal::ZERO, left)
                }
            };
            left -= taken;
            investors += taken * tier.investors;
            manager += taken * other;
            steps.push((taken * tier.investors, taken * other));
        }
        steps
    }
}

/// What the manager lacks to have a part of the profit.
fn missing(part: Decimal, profit: Decimal, carry: Decimal) -> Decimal {
    part * profit - carry
}

pub fn days(from: Date, to: Date) -> i32 {
    (to - from).get_days()
}

fn years(from: Date, to: Date) -> Decimal {
    Decimal::from(days(from, to)) / Decimal::from(365)
}

/// What an investor lacks to have the contributions and simple interest on what is not returned yet. Below zero
/// when the investor has more.
fn simple_balance(
    contributions: &[(Date, Decimal)],
    received: &[(Date, Cents)],
    rate: Decimal,
    today: Date,
) -> Decimal {
    let mut flows = contributions.to_vec();
    flows.extend(received.iter().map(|&(date, amount)| (date, -Decimal::from(amount))));
    flows.sort_by_key(|flow| flow.0); // keeps a contribution before a payment of the same day
    let mut account = Account::default();
    let mut last = flows[0].0;
    for (date, amount) in flows {
        let interest = account.capital * rate * years(last, date);
        last = date;
        if amount > Decimal::ZERO {
            account.contribute(amount, interest);
        } else {
            account.interest += interest;
            account.pay(-amount);
        }
    }
    account.balance() + account.capital * rate * years(last, today)
}
