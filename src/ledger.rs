//! Replays the events of a fund up to a day. The entries of the ledger are the only state that reports read.

use crate::{
    fund::*,
    money::{Cents, floor, round, split},
    waterfall::{Accounts, Paid, Waterfall, days},
};
use anyhow::{Result, bail, ensure};
use jiff::{ToSpan, civil::Date};
use rust_decimal::Decimal;
use serde::Serialize;
use std::iter::zip;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Purchase(usize),
    Fee,
    Expense,
    /// Interest on the credit line.
    Interest,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Call(Purpose),
    /// A later investor takes over a part of earlier contributions.
    Equalisation,
    /// Interest that a later investor pays to the earlier ones.
    LateInterest,
    /// What investors get from a payment, by its position in `Ledger::payments`.
    Distribution(usize),
    Clawback,
}

/// Money between the investors and the fund on one day.
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub date: Date,
    /// When the fund used the money. Earlier than `date` if the credit line paid first.
    pub used: Date,
    pub what: What,
    /// For each investor: what they receive, or below zero what they pay.
    pub investors: Vec<Cents>,
    /// What the manager receives as fee or carried interest, or below zero what the manager gives back.
    pub manager: Cents,
}

/// Money from a company, and how each line of the waterfall divided it.
#[derive(Clone, Debug, Serialize)]
pub struct Payment {
    pub date: Date,
    pub deal: usize,
    pub amount: Cents,
    /// The part of investors that pay no carried interest.
    pub free: Cents,
    /// The lines of all waterfalls, one waterfall after the other.
    pub steps: Vec<Paid>,
}

#[derive(Clone, Debug, Default)]
pub struct Deal {
    pub cost: Cents,
    /// The cost of what is sold or written down.
    pub gone: Cents,
    /// The cost that counts as returned in a waterfall for each deal. Also includes income before a sale.
    pub counted: Cents,
    pub received: Cents,
    /// The value of what is left.
    pub value: Cents,
    pub flows: Vec<(Date, Cents)>,
}

/// A contribution as the waterfall sees it: later investors count as if they joined at the first closing.
#[derive(Clone, Debug)]
struct Contribution {
    /// The day from which a later investor pays interest.
    paid: Date,
    /// The first day of the hurdle.
    hurdle_from: Date,
    purpose: Purpose,
    investors: Vec<Cents>,
    /// The part that is in the accounts of the waterfall. In a waterfall for each deal, a contribution comes in
    /// when its company is sold.
    counted: Decimal,
}

#[derive(Clone, Debug)]
struct Draw {
    date: Date,
    purpose: Purpose,
    investors: Vec<Cents>,
}

#[derive(Clone)]
pub struct Ledger<'a> {
    pub fund: &'a Fund,
    pub date: Date,
    pub entries: Vec<Entry>,
    pub payments: Vec<Payment>,
    pub deals: Vec<Deal>,
    pub ended: bool,
    waterfalls: std::rc::Rc<[Waterfall<'a>]>,
    contributions: Vec<Contribution>,
    draws: Vec<Draw>,
    accounts: Vec<Accounts>,
    /// For each investor, what the distributions paid.
    received: Vec<Vec<(Date, Cents)>>,
    /// For each investor, what the manager got from their part.
    carry: Vec<Cents>,
    /// For each investor, fee income that has not lowered a fee yet.
    fee_income: Vec<Cents>,
    /// For each investor, returned cost that can be called again.
    returned: Vec<Cents>,
    fees_paid: i32,
    /// How many events have happened.
    events: usize,
    /// What-if calculations don't stop when a call is larger than the commitments.
    pub what_if: bool,
}

/// The fund on a day, after everything that happened until then.
pub fn replay(fund: &Fund, date: Date) -> Result<Ledger<'_>> {
    let mut ledger = Ledger::new(fund, date)?;
    ledger.run(date)?;
    Ok(ledger)
}

impl<'a> Ledger<'a> {
    /// The fund before its first event, ready to run until a day.
    pub fn new(fund: &'a Fund, until: Date) -> Result<Self> {
        let first = fund.terms.first_closing;
        ensure!(until >= first, "{until} is before the first closing");
        ensure!(
            until <= first.checked_add(30.years())?,
            "{until} is more than 30 years after the first closing"
        );
        let count = fund.investors.len();
        let waterfalls: std::rc::Rc<[_]> =
            fund.waterfalls.iter().map(|w| Waterfall::new(&w.tiers, first, until)).collect();
        Ok(Ledger {
            fund,
            date: first,
            entries: Vec::new(),
            payments: Vec::new(),
            deals: vec![Deal::default(); fund.deals.len()],
            ended: false,
            accounts: fund.investors.iter().map(|i| waterfalls[i.waterfall].accounts(first)).collect(),
            waterfalls,
            contributions: Vec::new(),
            draws: Vec::new(),
            received: vec![Vec::new(); count],
            carry: vec![0; count],
            fee_income: vec![0; count],
            returned: vec![0; count],
            fees_paid: 0,
            events: 0,
            what_if: false,
        })
    }

    /// Everything that happens until the end of a day, from where the ledger is now.
    pub fn run(&mut self, date: Date) -> Result<()> {
        while let Some(event) = self.fund.events.get(self.events).filter(|event| event.date <= date) {
            self.advance(event.date)?;
            self.event(event).map_err(|error| error.context(format!("line {}", event.line)))?;
            self.events += 1;
        }
        if !self.ended {
            self.advance(date)?;
        }
        self.date = date;
        Ok(())
    }

    /// Everything that the terms plan until a day: new investors, fees and repayments of the credit line.
    fn advance(&mut self, until: Date) -> Result<()> {
        let terms = &self.fund.terms;
        loop {
            let joins = self.fund.investors.iter().map(|i| i.joins).filter(|&d| d > self.date).min();
            let fee = match &terms.fee {
                Some(fee) => Some(terms.first_closing.checked_add((fee.months * self.fees_paid).months())?),
                None => None,
            };
            let repay = match (&terms.credit_line, self.draws.first()) {
                (Some(line), Some(draw)) => Some(draw.date.checked_add(line.days.days())?),
                _ => None,
            };
            let Some(next) = [joins, fee, repay].into_iter().flatten().min().filter(|&d| d <= until) else {
                self.date = until;
                return Ok(());
            };
            self.date = next;
            if joins == Some(next) {
                self.admit()?;
            }
            if fee == Some(next) {
                self.fees_paid += 1;
                let investors = self.fee_on(next, self.cost_left());
                let investors = zip(investors, &mut self.fee_income)
                    .map(|(fee, income)| {
                        let lowered = fee.min(*income);
                        *income -= lowered;
                        fee - lowered
                    })
                    .collect();
                self.spend(Purpose::Fee, investors)?;
            }
            if repay == Some(next) {
                self.repay(|draw| {
                    draw.date.checked_add(terms.credit_line.as_ref().unwrap().days.days()).unwrap() <= next
                })?;
            }
        }
    }

    fn event(&mut self, event: &Event) -> Result<()> {
        match event.kind {
            Kind::Buy { deal, amount } => {
                let d = &mut self.deals[deal];
                d.cost += amount;
                d.value += amount;
                d.flows.push((event.date, -amount));
                self.spend(Purpose::Purchase(deal), self.share(amount))?;
            }
            Kind::Sell { deal, part, amount } => {
                let left = self.deals[deal].cost - self.deals[deal].gone;
                let cost = match part {
                    Part::All => left,
                    Part::Fraction(part) => round(Decimal::from(left) * part),
                    Part::Cost(cost) => cost,
                };
                ensure!(
                    cost <= left,
                    "the sale has a cost of {}, and only {} is left",
                    show(cost),
                    show(left)
                );
                self.sell(deal, cost, amount)?;
            }
            Kind::Income { deal, amount } => {
                let d = &mut self.deals[deal];
                d.counted = d.cost.min(d.counted + amount);
                self.receive(deal, amount)?;
            }
            Kind::Value { deal, amount } => self.deals[deal].value = amount,
            Kind::WriteDown { deal, to } => {
                let d = &mut self.deals[deal];
                let left = d.cost - d.gone;
                ensure!(to <= left, "the remaining cost is only {}", show(left));
                d.gone += left - to;
                d.counted = d.counted.max(d.gone);
                d.value = to;
            }
            Kind::Expense(amount) => self.spend(Purpose::Expense, self.share(amount))?,
            Kind::FeeIncome(amount) => {
                let lowered = round(Decimal::from(amount) * self.fund.terms.offset);
                let shares = self.share(lowered);
                zip(&mut self.fee_income, shares).for_each(|(income, share)| *income += share);
            }
            Kind::Index(_) => {}
            Kind::End => {
                for (deal, name) in zip(&self.deals, &self.fund.deals) {
                    ensure!(
                        deal.gone == deal.cost,
                        "{name:?} is not sold. Sell it or write it down to 0 before the end"
                    );
                }
                self.end()?;
            }
        }
        Ok(())
    }

    fn sell(&mut self, deal: usize, cost: Cents, amount: Cents) -> Result<()> {
        let d = &mut self.deals[deal];
        let left = d.cost - d.gone;
        d.value -= if left == 0 { d.value } else { (d.value as i128 * cost as i128 / left as i128) as Cents };
        d.gone += cost;
        d.counted = d.counted.max(d.gone);
        let shares = self.share(cost);
        zip(&mut self.returned, shares).for_each(|(returned, share)| *returned += share);
        self.receive(deal, amount)
    }

    /// Divides money from a company between investors and the manager.
    fn receive(&mut self, deal: usize, amount: Cents) -> Result<()> {
        ensure!(
            self.what_if || self.fund.investors.iter().all(|investor| investor.joins <= self.date),
            "money from a company before the last investor joins is not supported"
        );
        self.repay(|_| true)?;
        self.deals[deal].received += amount;
        self.deals[deal].flows.push((self.date, amount));
        let mut payment = Payment {
            date: self.date,
            deal,
            amount,
            free: 0,
            steps: vec![Paid::default(); self.fund.waterfalls.iter().map(|w| w.tiers.len()).sum()],
        };
        self.count_contributions();
        let mut investors = Vec::new();
        for (i, share) in self.share(amount).into_iter().enumerate() {
            let mut carry = 0;
            let investor = &self.fund.investors[i];
            if investor.pays_carry {
                let steps =
                    self.waterfalls[investor.waterfall].divide(&mut self.accounts[i], share, self.date);
                let before: usize =
                    self.fund.waterfalls[..investor.waterfall].iter().map(|w| w.tiers.len()).sum();
                for (step, paid) in zip(&mut payment.steps[before..], steps) {
                    step.investors += paid.investors;
                    step.manager += paid.manager;
                    carry += paid.manager;
                }
            } else {
                payment.free += share;
            }
            self.carry[i] += carry;
            self.received[i].push((self.date, share - carry));
            investors.push(share - carry);
        }
        let manager = amount - investors.iter().sum::<Cents>();
        self.enter(What::Distribution(self.payments.len()), self.date, investors, manager);
        self.payments.push(payment);
        Ok(())
    }

    /// Puts the contributions that investors get back first into the accounts of the waterfall.
    fn count_contributions(&mut self) {
        let part = |counted: Cents, cost: Cents| match self.fund.basis {
            Basis::WholeFund => Decimal::ONE,
            Basis::EachDeal if cost == 0 => Decimal::ZERO,
            Basis::EachDeal => Decimal::from(counted) / Decimal::from(cost),
        };
        let deals: Vec<Decimal> = self.deals.iter().map(|d| part(d.counted, d.cost)).collect();
        let all = part(self.deals.iter().map(|d| d.counted).sum(), self.deals.iter().map(|d| d.cost).sum());
        for c in &mut self.contributions {
            let part = match c.purpose {
                Purpose::Purchase(deal) => deals[deal],
                _ => all,
            };
            if part > c.counted {
                for (i, accounts) in self.accounts.iter_mut().enumerate() {
                    let amount = Decimal::from(c.investors[i]) * (part - c.counted);
                    let waterfall = &self.waterfalls[self.fund.investors[i].waterfall];
                    waterfall.contribute(accounts, amount, c.hurdle_from, self.date);
                }
                c.counted = part;
            }
        }
    }

    /// The end of the fund: the credit line is repaid, and the manager gives back what was too much.
    fn end(&mut self) -> Result<()> {
        self.repay(|_| true)?;
        self.ended = true;
        let Some(tax) = self.fund.terms.clawback else { return Ok(()) };
        let investors: Vec<Cents> = (0..self.carry.len()).map(|i| self.too_much(i, tax)).collect();
        let total: Cents = investors.iter().sum();
        if total > 0 {
            for (i, &back) in investors.iter().enumerate() {
                self.carry[i] -= back;
                self.received[i].push((self.date, back));
            }
            self.enter(What::Clawback, self.date, investors, -total);
        }
        Ok(())
    }

    /// The carried interest that the manager gives back to one investor at the end of the fund: what is above the
    /// waterfall for the whole fund, and at most what is left after tax.
    fn too_much(&self, investor: usize, tax: Decimal) -> Cents {
        let carry = self.carry[investor];
        if carry == 0 {
            return 0;
        }
        let contributions: Vec<_> = self
            .contributions
            .iter()
            .map(|c| (c.hurdle_from, Decimal::from(c.investors[investor])))
            .collect();
        let waterfall = &self.waterfalls[self.fund.investors[investor].waterfall];
        let entitled = waterfall.entitled(&contributions, &self.received[investor], carry, self.date);
        let most = floor(Decimal::from(carry) * (Decimal::ONE - tax));
        (carry - floor(entitled)).clamp(0, most)
    }

    /// An amount for each investor who has joined, by commitment.
    fn share(&self, amount: Cents) -> Vec<Cents> {
        let joined: Vec<Cents> = self
            .fund
            .investors
            .iter()
            .map(|investor| if investor.joins <= self.date { investor.commitment } else { 0 })
            .collect();
        split(amount, &joined)
    }

    pub fn cost_left(&self) -> Cents {
        self.deals.iter().map(|deal| deal.cost - deal.gone).sum()
    }

    /// The fee of one period for each investor who has joined.
    fn fee_on(&self, date: Date, cost_left: Cents) -> Vec<Cents> {
        let terms = &self.fund.terms;
        let Some(fee) = &terms.fee else { return vec![0; self.carry.len()] };
        let part_of_year = Decimal::from(fee.months) / Decimal::from(12);
        let (committed, invested) = (self.share(self.joined()), self.share(cost_left));
        let fee_of = |(i, investor): (usize, &Investor)| {
            if !investor.pays_fee {
                return 0;
            }
            let rates = investor.own_fee.unwrap_or(fee.rates);
            let (rate, base) =
                if date < terms.investment_period_ends { rates.investing } else { rates.after };
            let base = match base {
                FeeBase::Commitments => committed[i],
                FeeBase::InvestedCapital => invested[i],
            };
            round(Decimal::from(base) * rate * part_of_year)
        };
        self.fund.investors.iter().enumerate().map(fee_of).collect()
    }

    fn joined(&self) -> Cents {
        self.fund.investors.iter().filter(|i| i.joins <= self.date).map(|i| i.commitment).sum()
    }

    /// Pays with the credit line if it has room for the whole amount, and with a call otherwise.
    fn spend(&mut self, purpose: Purpose, investors: Vec<Cents>) -> Result<()> {
        let total: Cents = investors.iter().sum();
        if total == 0 {
            return Ok(());
        }
        let drawn = self.drawn();
        if self.fund.terms.credit_line.as_ref().is_some_and(|line| drawn + total <= line.limit) {
            self.draws.push(Draw { date: self.date, purpose, investors });
            return Ok(());
        }
        self.call(purpose, self.date, self.date, investors)
    }

    pub fn drawn(&self) -> Cents {
        self.draws.iter().flat_map(|draw| &draw.investors).sum()
    }

    /// Fees that the credit line has paid to the manager and investors have not repaid yet.
    pub fn open_fees(&self) -> Cents {
        self.draws.iter().filter(|draw| draw.purpose == Purpose::Fee).flat_map(|draw| &draw.investors).sum()
    }

    /// What the credit line paid and investors have not repaid yet, and the interest until now for each investor.
    pub fn open_draws(&self) -> (Vec<(Date, Vec<Cents>)>, Vec<Cents>) {
        let draws = self.draws.iter().map(|draw| (draw.date, draw.investors.clone())).collect();
        let mut interest = vec![0; self.carry.len()];
        for draw in &self.draws {
            zip(&mut interest, split(self.interest(draw), &draw.investors))
                .for_each(|(sum, part)| *sum += part);
        }
        (draws, interest)
    }

    fn interest(&self, draw: &Draw) -> Cents {
        let rate = self.fund.terms.credit_line.as_ref().map_or(Decimal::ZERO, |line| line.rate);
        let year = Decimal::from(days(draw.date, self.date)) / Decimal::from(365);
        round(Decimal::from(draw.investors.iter().sum::<Cents>()) * rate * year)
    }

    fn repay(&mut self, due: impl Fn(&Draw) -> bool) -> Result<()> {
        let (due, open): (Vec<_>, Vec<_>) = std::mem::take(&mut self.draws).into_iter().partition(due);
        self.draws = open;
        for draw in due {
            let interest = split(self.interest(&draw), &draw.investors);
            self.call(draw.purpose, draw.date, self.date, draw.investors)?;
            if interest.iter().any(|&amount| amount > 0) {
                self.call(Purpose::Interest, draw.date, self.date, interest)?;
            }
        }
        Ok(())
    }

    /// Money that investors pay today. The waterfall counts it from another day for investors who joined later.
    fn call(&mut self, purpose: Purpose, used: Date, paid: Date, investors: Vec<Cents>) -> Result<()> {
        for (i, &amount) in investors.iter().enumerate() {
            let investor = &self.fund.investors[i];
            let called: Cents = self.contributions.iter().map(|c| c.investors[i]).sum();
            let limit = match self.fund.terms.reuse {
                None => investor.commitment,
                Some(part) => (investor.commitment + self.returned[i])
                    .min(round(Decimal::from(investor.commitment) * part)),
            };
            if called + amount > limit && !self.what_if {
                bail!(
                    "on {} the fund needs {} from {:?}, and can only call {} more. Raise the commitments, buy for less, \
                     or let the fund reuse returned cost",
                    self.date,
                    show(amount),
                    investor.name,
                    show((limit - called).max(0))
                );
            }
        }
        let manager = if purpose == Purpose::Fee { investors.iter().sum() } else { 0 };
        let amounts = investors.iter().map(|amount| -amount).collect();
        self.enter(What::Call(purpose), used, amounts, manager);
        let from_draw = self.fund.terms.credit_line.as_ref().is_some_and(|line| line.hurdle_from_draw);
        let hurdle_from = if from_draw { used.min(paid) } else { paid };
        self.contributions.push(Contribution {
            paid,
            hurdle_from,
            purpose,
            investors,
            counted: Decimal::ZERO,
        });
        Ok(())
    }

    /// New investors take over their part of everything since the first closing, and pay interest to the others.
    fn admit(&mut self) -> Result<()> {
        let count = self.fund.investors.len();
        let new: Vec<bool> = self.fund.investors.iter().map(|i| i.joins == self.date).collect();
        let (mut equalised, mut interest) = (vec![0; count], vec![0; count]);
        let mut contributions = std::mem::take(&mut self.contributions);
        for c in contributions.iter_mut().filter(|c| c.purpose != Purpose::Fee) {
            let shares = self.share(c.investors.iter().sum());
            let years = Decimal::from(days(c.paid, self.date)) / Decimal::from(365);
            for i in 0..count {
                let change = c.investors[i] - shares[i]; // below zero for new investors
                equalised[i] += change;
                if new[i] {
                    interest[i] -= round(Decimal::from(-change) * self.fund.terms.late_rate * years);
                }
            }
            c.investors = shares;
        }
        self.contributions = contributions;
        let mut draws = std::mem::take(&mut self.draws);
        for draw in draws.iter_mut().filter(|draw| draw.purpose != Purpose::Fee) {
            draw.investors = self.share(draw.investors.iter().sum());
        }
        self.draws = draws;

        // The interest goes to the investors who get money back, by amount.
        let back: Vec<Cents> =
            zip(&equalised, &new).map(|(&amount, &new)| if new { 0 } else { amount.max(0) }).collect();
        let paid: Cents = -interest.iter().sum::<Cents>();
        zip(&mut interest, split(paid, &back)).for_each(|(interest, part)| *interest += part);
        if equalised.iter().any(|&amount| amount != 0) {
            self.enter(What::Equalisation, self.date, equalised, 0);
        }
        if paid > 0 {
            self.enter(What::LateInterest, self.date, interest, 0);
        }

        // The fees since the first closing go to the manager, without interest. The fee of today comes later.
        for period in 0..self.fees_paid {
            let months = self.fund.terms.fee.as_ref().map_or(0, |fee| fee.months);
            let date = self.fund.terms.first_closing.checked_add((months * period).months())?;
            let cost = self.cost_on(date);
            let fees: Vec<Cents> =
                zip(self.fee_on(date, cost), &new).map(|(fee, &new)| if new { fee } else { 0 }).collect();
            if fees.iter().any(|&fee| fee > 0) {
                self.call(Purpose::Fee, self.date, date, fees)?;
            }
        }
        Ok(())
    }

    /// The cost of all companies that were bought before a day. Nothing is sold before the last investor joins.
    fn cost_on(&self, date: Date) -> Cents {
        self.deals.iter().flat_map(|d| &d.flows).filter(|flow| flow.0 < date).map(|flow| -flow.1).sum()
    }

    fn enter(&mut self, what: What, used: Date, investors: Vec<Cents>, manager: Cents) {
        self.entries.push(Entry { date: self.date, used, what, investors, manager });
    }

    /// The same fund if everything that is left were sold today for a part of its value. 1 is the whole value.
    pub fn sell_everything(&self, part: Decimal) -> Result<Ledger<'a>> {
        let mut ledger = Ledger { what_if: true, ..self.clone() };
        if ledger.ended {
            return Ok(ledger);
        }
        ledger.repay(|_| true)?;
        // All cost counts before the first payment, because everything is sold at the same time.
        ledger.deals.iter_mut().for_each(|deal| deal.counted = deal.cost);
        for i in 0..ledger.deals.len() {
            let (left, value) = (ledger.deals[i].cost - ledger.deals[i].gone, ledger.deals[i].value);
            if left > 0 || value > 0 {
                ledger.sell(i, left, round(Decimal::from(value) * part))?;
            }
        }
        ledger.end()?;
        Ok(ledger)
    }
}

/// An amount in an error message, without the cents.
fn show(amount: Cents) -> String {
    let digits = (amount / 100).to_string();
    let groups: Vec<_> =
        digits.as_bytes().rchunks(3).rev().map(|group| String::from_utf8_lossy(group)).collect();
    groups.join(",")
}
