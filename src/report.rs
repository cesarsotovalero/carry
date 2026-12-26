//! What people see: a fund on a day, for each investor, for the manager and for each payment.

use crate::{
    fund::{Fund, Kind},
    ledger::{Entry, Ledger, Purpose, What, replay},
    metrics::{AgainstIndex, Index, against_index, irr},
    money::Cents,
    waterfall::Paid,
};
use anyhow::{Context, Result};
use jiff::{ToSpan, civil::Date};
use rust_decimal::{Decimal, dec};
use serde::Serialize;
use std::iter::zip;

/// Amounts are in cents, and rates are fractions.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub name: String,
    pub currency: String,
    pub first_closing: Date,
    pub date: Date,
    pub whole_fund: bool,
    pub ended: bool,
    /// The lines of all waterfalls, in the order of the file.
    pub tiers: Vec<TierText>,
    /// All investors who pay fees, together. As the ILPA templates ask.
    pub fee_payers: Side,
    /// The same, as if investors had paid on the days on which the credit line did. None without a line.
    pub without_credit_line: Option<Measures>,
    pub index: Option<AgainstIndex>,
    pub investors: Vec<Side>,
    pub manager: Manager,
    pub portfolio: Holding,
    pub deals: Vec<Holding>,
    pub payments: Vec<Payment>,
    pub entries: Vec<Entry>,
    /// What the credit line paid and investors have not repaid yet, for each investor, and the interest until now.
    pub open_draws: Vec<(Date, Vec<Cents>)>,
    pub open_interest: Vec<Cents>,
    pub history: Vec<Moment>,
    /// What investors and the manager end up with if everything that is left is sold today.
    pub exits: Vec<Exit>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TierText {
    pub line: usize,
    pub text: String,
    /// The names of the investors with this waterfall. Without names, it is for all others.
    pub only_for: Vec<String>,
}

impl TierText {
    pub fn label(&self) -> String {
        if self.only_for.is_empty() {
            self.text.clone()
        } else {
            format!("{}: {}", self.only_for.join(", "), self.text)
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Side {
    pub name: String,
    pub pays_fee: bool,
    pub commitment: Cents,
    pub paid_in: Cents,
    pub received: Cents,
    /// What the investor would get if everything were sold today at its value, after carried interest.
    pub value: Cents,
    /// What an own fee or an own waterfall has brought this investor until today, compared with the terms of the
    /// others. None without own terms.
    pub own_terms: Option<Cents>,
    #[serde(flatten)]
    pub measures: Measures,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Measures {
    pub irr: Option<f64>,
    /// Value and received, over paid in.
    pub tvpi: Option<f64>,
    /// Received over paid in.
    pub dpi: Option<f64>,
    /// Value over paid in.
    pub rvpi: Option<f64>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Manager {
    pub fees: Cents,
    pub carry_paid: Cents,
    /// Paid carried interest, and what would be paid if everything were sold today at its value.
    pub carry_earned: Cents,
}

#[derive(Clone, Debug, Serialize)]
pub struct Holding {
    pub name: String,
    pub cost: Cents,
    pub cost_left: Cents,
    pub received: Cents,
    pub value: Cents,
    /// Received and value, over cost.
    pub multiple: Option<f64>,
    pub irr: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Payment {
    pub date: Date,
    pub company: String,
    pub amount: Cents,
    /// The part of investors that pay no carried interest.
    pub free: Cents,
    /// One for each line of the waterfall.
    pub steps: Vec<Paid>,
}

/// Totals on a day.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Moment {
    pub date: Date,
    pub paid_in: Cents,
    pub received: Cents,
    pub value: Cents,
    pub carry_paid: Cents,
    pub carry_earned: Cents,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Exit {
    /// The price for what is left, as a part of its value.
    pub part: f64,
    pub price: Cents,
    /// All that investors receive over the life of the fund.
    pub investors: Cents,
    /// All carried interest over the life of the fund.
    pub manager: Cents,
    /// What the manager gives back at the end.
    pub clawback: Cents,
    /// The yearly return of investors who pay fees.
    pub irr: Option<f64>,
}

/// The fund on a day, or on the day of its last event.
pub fn report(fund: &Fund, date: Option<Date>) -> Result<Report> {
    let date = match date {
        Some(date) => date,
        None => fund.events.last().context("the fund has no events")?.date,
    };
    let ledger = replay(fund, date)?;
    let sold = ledger.sell_everything(Decimal::ONE)?;
    let everyone: Vec<usize> = (0..fund.investors.len()).collect();
    let fee_payers: Vec<usize> = everyone.iter().copied().filter(|&i| fund.investors[i].pays_fee).collect();
    // A fund without fees still has investors to report on.
    let fee_payers = if fee_payers.is_empty() { everyone.clone() } else { fee_payers };
    let index = Index(
        fund.events
            .iter()
            .filter_map(|event| match event.kind {
                Kind::Index(level) => Some((event.date, float(level))),
                _ => None,
            })
            .collect(),
    );
    let total = |f: fn(&crate::ledger::Deal) -> Cents| ledger.deals.iter().map(f).sum::<Cents>();
    let (open_draws, open_interest) = ledger.open_draws();
    let all_flows: Vec<_> = ledger.deals.iter().flat_map(|deal| deal.flows.clone()).collect();
    Ok(Report {
        name: fund.name.clone(),
        currency: fund.currency.clone(),
        first_closing: fund.terms.first_closing,
        date,
        whole_fund: fund.basis == crate::fund::Basis::WholeFund,
        ended: ledger.ended,
        tiers: fund
            .waterfalls
            .iter()
            .flat_map(|waterfall| {
                waterfall.tiers.iter().map(|tier| TierText {
                    line: tier.line,
                    text: tier.text.clone(),
                    only_for: waterfall.only_for.clone(),
                })
            })
            .collect(),
        fee_payers: side(&ledger, &sold, "Investors who pay fees", &fee_payers),
        without_credit_line: fund
            .terms
            .credit_line
            .is_some()
            .then(|| without_credit_line(&ledger, &sold, &fee_payers)),
        index: against_index(&flows(&ledger, &sold, &fee_payers), &index),
        investors: zip(&everyone, own_terms(fund, &sold, date)?)
            .map(|(&i, own_terms)| Side { own_terms, ..side(&ledger, &sold, &fund.investors[i].name, &[i]) })
            .collect(),
        manager: manager(&ledger, &sold),
        portfolio: holding(
            "All companies",
            total(|d| d.cost),
            total(|d| d.gone),
            total(|d| d.received),
            total(|d| d.value),
            &all_flows,
            date,
        ),
        deals: zip(&fund.deals, &ledger.deals)
            .filter(|(_, d)| d.cost > 0)
            .map(|(name, d)| holding(name, d.cost, d.gone, d.received, d.value, &d.flows, date))
            .collect(),
        payments: ledger
            .payments
            .iter()
            .map(|payment| Payment {
                date: payment.date,
                company: fund.deals[payment.deal].clone(),
                amount: payment.amount,
                free: payment.free,
                steps: payment.steps.clone(),
            })
            .collect(),
        open_draws,
        open_interest,
        history: history(fund, date)?,
        exits: exits(&ledger, &fee_payers)?,
        entries: ledger.entries,
    })
}

/// What a group of investors paid in and received, from the entries of the ledger.
fn totals(ledger: &Ledger, who: &[usize]) -> (Cents, Cents) {
    let (mut paid_in, mut received) = (0, 0);
    for entry in &ledger.entries {
        let amount: Cents = who.iter().map(|&i| entry.investors[i]).sum();
        match entry.what {
            // Returned contributions of the first investors lower what they paid in.
            What::Call(_) | What::Equalisation => paid_in -= amount,
            What::LateInterest if amount < 0 => paid_in -= amount,
            What::LateInterest | What::Distribution(_) | What::Clawback => received += amount,
        }
    }
    (paid_in, received)
}

/// What a group of investors would still get, or below zero what they would still pay.
fn value(ledger: &Ledger, sold: &Ledger, who: &[usize]) -> Cents {
    let cash = |entries: &[Entry]| -> Cents {
        entries.iter().map(|entry| who.iter().map(|&i| entry.investors[i]).sum::<Cents>()).sum()
    };
    cash(&sold.entries[ledger.entries.len()..])
}

fn flows(ledger: &Ledger, sold: &Ledger, who: &[usize]) -> Vec<(Date, f64)> {
    let mut flows: Vec<_> = ledger
        .entries
        .iter()
        .map(|entry| (entry.date, who.iter().map(|&i| entry.investors[i]).sum::<Cents>() as f64))
        .collect();
    flows.push((ledger.date, value(ledger, sold, who) as f64));
    flows
}

fn measures(flows: &[(Date, f64)], paid_in: Cents, received: Cents, value: Cents) -> Measures {
    let part = |amount: Cents| (paid_in > 0).then(|| amount as f64 / paid_in as f64);
    Measures { irr: irr(flows), tvpi: part(received + value), dpi: part(received), rvpi: part(value) }
}

fn side(ledger: &Ledger, sold: &Ledger, name: &str, who: &[usize]) -> Side {
    let (paid_in, received) = totals(ledger, who);
    let value = value(ledger, sold, who);
    Side {
        name: name.into(),
        pays_fee: who.iter().any(|&i| ledger.fund.investors[i].pays_fee),
        commitment: who.iter().map(|&i| ledger.fund.investors[i].commitment).sum(),
        paid_in,
        received,
        value,
        own_terms: None,
        measures: measures(&flows(ledger, sold, who), paid_in, received, value),
    }
}

/// For each investor with own terms: what they end up with today, less what they would end up with if they had the
/// terms of the others.
fn own_terms(fund: &Fund, sold: &Ledger, date: Date) -> Result<Vec<Option<Cents>>> {
    let common = fund.waterfalls.iter().position(|w| w.only_for.is_empty()).unwrap_or_default();
    let own: Vec<bool> =
        fund.investors.iter().map(|i| i.own_fee.is_some() || i.waterfall != common).collect();
    if !own.contains(&true) {
        return Ok(vec![None; own.len()]);
    }
    let mut same = fund.clone();
    for investor in &mut same.investors {
        (investor.own_fee, investor.waterfall) = (None, common);
    }
    let mut ledger = Ledger::new(&same, date)?;
    ledger.what_if = true; // a higher fee may need more than the commitment
    ledger.run(date)?;
    let same = ledger.sell_everything(Decimal::ONE)?;
    let net =
        |ledger: &Ledger, i: usize| ledger.entries.iter().map(|entry| entry.investors[i]).sum::<Cents>();
    Ok(own.iter().enumerate().map(|(i, &own)| own.then(|| net(sold, i) - net(&same, i))).collect())
}

/// The definition of ILPA: money that the credit line paid counts from that day, its interest doesn't count, and
/// what the line still owes is added to the value.
fn without_credit_line(ledger: &Ledger, sold: &Ledger, who: &[usize]) -> Measures {
    let sum = |investors: &[Cents]| who.iter().map(|&i| investors[i]).sum::<Cents>();
    let (mut paid_in, received) = totals(ledger, who);
    let mut value = value(ledger, sold, who);
    let mut flows = Vec::new();
    for entry in &ledger.entries {
        let amount = sum(&entry.investors);
        match entry.what {
            What::Call(Purpose::Interest) => paid_in += amount,
            What::Call(_) => flows.push((entry.used, amount as f64)),
            _ => flows.push((entry.date, amount as f64)),
        }
    }
    let (draws, interest) = ledger.open_draws();
    for (date, investors) in draws {
        let amount = sum(&investors);
        flows.push((date, -amount as f64));
        paid_in += amount;
        value += amount;
    }
    value += sum(&interest);
    flows.push((ledger.date, value as f64));
    measures(&flows, paid_in, received, value)
}

fn manager(ledger: &Ledger, sold: &Ledger) -> Manager {
    let sum = |entries: &[Entry], fee: bool| -> Cents {
        entries.iter().filter(|e| (e.what == What::Call(Purpose::Fee)) == fee).map(|e| e.manager).sum()
    };
    Manager {
        fees: sum(&ledger.entries, true) + ledger.open_fees(),
        carry_paid: sum(&ledger.entries, false),
        carry_earned: sum(&sold.entries, false),
    }
}

fn holding(
    name: &str,
    cost: Cents,
    gone: Cents,
    received: Cents,
    value: Cents,
    flows: &[(Date, Cents)],
    date: Date,
) -> Holding {
    let mut flows: Vec<_> = flows.iter().map(|&(date, amount)| (date, amount as f64)).collect();
    flows.push((date, value as f64));
    Holding {
        name: name.into(),
        cost,
        cost_left: cost - gone,
        received,
        value,
        multiple: (cost > 0).then(|| (received + value) as f64 / cost as f64),
        irr: irr(&flows),
    }
}

/// The totals at each end of a quarter, on each day on which a company pays, and on the last day.
fn history(fund: &Fund, until: Date) -> Result<Vec<Moment>> {
    let everyone: Vec<usize> = (0..fund.investors.len()).collect();
    let first = fund.terms.first_closing;
    let mut dates = vec![first];
    let mut quarter = first.with().month((first.month() - 1) / 3 * 3 + 1).day(1).build()?;
    loop {
        quarter = quarter.checked_add(3.months())?;
        let end = quarter.yesterday()?;
        if end >= until {
            break;
        }
        dates.push(end);
    }
    let pays = |kind: &Kind| matches!(kind, Kind::Sell { .. } | Kind::Income { .. } | Kind::End);
    dates.extend(fund.events.iter().filter(|e| e.date < until && pays(&e.kind)).map(|event| event.date));
    dates.push(until);
    dates.sort();
    dates.dedup();
    let mut ledger = Ledger::new(fund, until)?;
    dates
        .into_iter()
        .map(|date| {
            ledger.run(date)?;
            let sold = ledger.sell_everything(Decimal::ONE)?;
            let (paid_in, received) = totals(&ledger, &everyone);
            let manager = manager(&ledger, &sold);
            Ok(Moment {
                date,
                paid_in,
                received,
                value: value(&ledger, &sold, &everyone),
                carry_paid: manager.carry_paid,
                carry_earned: manager.carry_earned,
            })
        })
        .collect()
}

/// From nothing to two and a half times the value.
fn exits(ledger: &Ledger, fee_payers: &[usize]) -> Result<Vec<Exit>> {
    let everyone: Vec<usize> = (0..ledger.fund.investors.len()).collect();
    let value: Cents = ledger.deals.iter().map(|deal| deal.value).sum();
    if ledger.ended || value == 0 {
        return Ok(Vec::new());
    }
    (0..=50)
        .map(|step| {
            let part = Decimal::from(step) * dec!(0.05);
            let sold = ledger.sell_everything(part)?;
            let given_back =
                sold.entries.iter().filter(|e| e.what == What::Clawback).map(|e| -e.manager).sum::<Cents>();
            Ok(Exit {
                part: float(part),
                price: float(Decimal::from(value) * part).round() as Cents,
                investors: totals(&sold, &everyone).1,
                manager: manager(ledger, &sold).carry_earned,
                clawback: given_back,
                irr: irr(&flows(ledger, &sold, fee_payers)),
            })
        })
        .collect()
}

fn float(value: Decimal) -> f64 {
    rust_decimal::prelude::ToPrimitive::to_f64(&value).unwrap_or(f64::NAN)
}
