//! What a fund file says: investors, terms, waterfall and events.

use crate::money::Cents;
use jiff::civil::Date;
use rust_decimal::Decimal;

#[derive(Clone, Debug)]
pub struct Fund {
    pub name: String,
    pub currency: String,
    pub investors: Vec<Investor>,
    pub terms: Terms,
    pub basis: Basis,
    pub waterfalls: Vec<Division>,
    /// The companies, in the order in which they are bought.
    pub deals: Vec<String>,
    /// In order of date.
    pub events: Vec<Event>,
}

#[derive(Clone, Debug)]
pub struct Investor {
    pub name: String,
    pub commitment: Cents,
    pub joins: Date,
    pub pays_fee: bool,
    pub pays_carry: bool,
    /// Own rates, in place of those in the terms.
    pub own_fee: Option<Rates>,
    /// The position in `Fund::waterfalls`.
    pub waterfall: usize,
}

/// Rates are fractions: 8% is 0.08.
#[derive(Clone, Debug)]
pub struct Terms {
    pub first_closing: Date,
    pub investment_period_ends: Date,
    pub fee: Option<Fee>,
    /// The part of the fee income that lowers the management fee.
    pub offset: Decimal,
    /// The yearly rate that later investors pay to the earlier ones.
    pub late_rate: Decimal,
    /// The most that can be called, as a part of the commitments, when returned cost can be used again.
    pub reuse: Option<Decimal>,
    pub credit_line: Option<CreditLine>,
    /// The tax on carried interest that the manager doesn't have to give back.
    pub clawback: Option<Decimal>,
}

#[derive(Clone, Debug)]
pub struct Fee {
    pub rates: Rates,
    pub months: i32,
}

/// In and after the investment period.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub investing: (Decimal, FeeBase),
    pub after: (Decimal, FeeBase),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FeeBase {
    Commitments,
    InvestedCapital,
}

#[derive(Clone, Debug)]
pub struct CreditLine {
    pub limit: Cents,
    pub rate: Decimal,
    pub days: i32,
    /// The hurdle starts when the line pays, and not when the investors do.
    pub hurdle_from_draw: bool,
}

/// Which contributions the investors get back before the manager gets carried interest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Basis {
    /// All of them.
    WholeFund,
    /// Those for the companies that are sold or written down, and the same part of fees and expenses.
    EachDeal,
}

/// The lines of a waterfall.
#[derive(Clone, Debug)]
pub struct Division {
    pub line: usize,
    /// The names of the investors it is for. Without names, it is for all others.
    pub only_for: Vec<String>,
    pub tiers: Vec<Tier>,
}

/// One line of the waterfall. It takes money until its target is reached.
#[derive(Clone, Debug)]
pub struct Tier {
    /// The part that goes to the investors. The rest goes to the manager.
    pub investors: Decimal,
    /// None in the last line, which takes everything that is left.
    pub until: Option<Target>,
    pub line: usize,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// Contributions are returned.
    Returned,
    /// Investors earn this rate a year.
    Earn { rate: Decimal, simple: bool },
    /// The manager has this part of the profit.
    Share(Decimal),
    /// Investors have this many times their contributions.
    Multiple(Decimal),
}

#[derive(Clone, Debug)]
pub struct Event {
    pub date: Date,
    pub line: usize,
    pub kind: Kind,
}

/// A deal is the position of the company in `Fund::deals`.
#[derive(Clone, Debug)]
pub enum Kind {
    Buy { deal: usize, amount: Cents },
    Sell { deal: usize, part: Part, amount: Cents },
    Income { deal: usize, amount: Cents },
    Value { deal: usize, amount: Cents },
    WriteDown { deal: usize, to: Cents },
    Expense(Cents),
    FeeIncome(Cents),
    Index(Decimal),
    End,
}

/// How much of the remaining cost of a company is sold.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    All,
    Fraction(Decimal),
    Cost(Cents),
}
