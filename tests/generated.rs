//! Rules that hold for every fund, tested with funds made up at random.

mod common;

use carry::{
    fund::{Basis, Fund, Kind, Part, Target},
    ledger::{Ledger, Purpose, What, replay},
    metrics::irr,
    money::Cents,
    parse::parse,
    report::report,
};
use common::funds;
use jiff::civil::Date;
use proptest::prelude::*;
use rust_decimal::prelude::ToPrimitive;

fn last_day(fund: &Fund) -> Date {
    fund.events.last().unwrap().date
}

fn read(text: &str) -> Fund {
    parse(text).unwrap_or_else(|error| panic!("{error:#}\n{text}"))
}

fn sum(investors: &[Cents]) -> Cents {
    investors.iter().sum()
}

proptest! {
    /// The fund keeps no money: what comes in goes out on the same day, to the cent.
    #[test]
    fn every_cent_is_accounted_for(text in funds()) {
        let fund = read(&text);
        for date in fund.events.iter().map(|event| event.date) {
            let ledger = replay(&fund, date).unwrap();
            let mut called = 0;
            for entry in &ledger.entries {
                let total = sum(&entry.investors) + entry.manager;
                match entry.what {
                    What::Call(Purpose::Purchase(_) | Purpose::Expense) => called -= total,
                    What::Call(Purpose::Interest) => prop_assert!(total < 0),
                    What::Distribution(payment) => {
                        let payment = &ledger.payments[payment];
                        prop_assert_eq!(total, payment.amount);
                        let steps: Cents = payment.steps.iter().map(|step| step.investors + step.manager).sum();
                        prop_assert_eq!(steps + payment.free, payment.amount);
                        prop_assert!(payment.steps.iter().all(|step| step.investors >= 0 && step.manager >= 0));
                    }
                    What::Call(Purpose::Fee) | What::Equalisation | What::LateInterest | What::Clawback => {
                        prop_assert_eq!(total, 0)
                    }
                }
            }
            let spent: Cents = fund.events.iter().filter(|event| event.date <= date).map(|event| match event.kind {
                Kind::Buy { amount, .. } | Kind::Expense(amount) => amount,
                _ => 0,
            }).sum();
            prop_assert_eq!(called + ledger.drawn() - ledger.open_fees(), spent);
        }
    }

    /// A report on a day knows nothing of what happens later.
    #[test]
    fn the_past_does_not_change(text in funds(), days in 0_i32..3000) {
        let fund = read(&text);
        let all = replay(&fund, last_day(&fund)).unwrap().entries;
        let date = fund.terms.first_closing + jiff::Span::new().days(days);
        let then = replay(&fund, date.min(last_day(&fund))).unwrap().entries;
        prop_assert_eq!(format!("{:?}", &all[..then.len()]), format!("{then:?}"));
        prop_assert!(all[then.len()..].iter().all(|entry| entry.date > date));
    }

    /// Nobody loses when the companies are sold for more.
    #[test]
    fn a_higher_price_is_better_for_both(text in funds()) {
        let fund = read(&text);
        // The day before the end, when something is still left.
        let date = last_day(&fund) - jiff::Span::new().days(1);
        prop_assume!(date >= fund.terms.first_closing);
        let exits = report(&fund, Some(date)).unwrap().exits;
        for pair in exits.windows(2) {
            // Each investor has an own waterfall, and each rounds to whole cents.
            prop_assert!(pair[1].manager >= pair[0].manager - 10, "{pair:?}");
            prop_assert!(pair[1].investors >= pair[0].investors - 10, "{pair:?}");
        }
    }

    /// After a clawback without tax, the manager has carried interest only if investors have their hurdle.
    #[test]
    fn the_clawback_protects_the_hurdle(text in funds()) {
        let start = text.find("clawback").unwrap();
        let end = start + text[start..].find('\n').unwrap();
        let fund = read(&format!("{}clawback{}", &text[..start], &text[end..]));
        let ledger = replay(&fund, last_day(&fund)).unwrap();
        for (i, investor) in fund.investors.iter().enumerate().filter(|(_, investor)| investor.pays_carry) {
            let (flows, carry) = waterfall_flows(&fund, &ledger, i);
            if carry < 100.0 {
                continue;
            }
            let paid_in: f64 = flows.iter().filter(|flow| flow.1 < 0.0).map(|flow| -flow.1).sum();
            let received: f64 = flows.iter().filter(|flow| flow.1 > 0.0).map(|flow| flow.1).sum();
            let profit = received + carry - paid_in;
            prop_assert!(carry <= 0.3 * profit + 10.0, "{} has carry {carry} of profit {profit}", investor.name);
            match fund.waterfalls[investor.waterfall].tiers[1].until.unwrap() {
                Target::Earn { rate, simple: false } => {
                    let rate = rate.to_f64().unwrap();
                    // Without the last euro of the investor, the rate may be just below the hurdle.
                    prop_assert!(present_value(&flows, rate) >= -100.0, "{}: {:?}", investor.name, irr(&flows));
                }
                Target::Multiple(times) => prop_assert!(received >= paid_in * times.to_f64().unwrap() - 1.0),
                _ => {}
            }
        }
    }

    /// A second calculation of every payment, by trial and error. It only takes the sentences of the waterfall
    /// at their word: it looks for the amount at which the target is true.
    #[test]
    fn a_second_calculation_agrees(text in funds()) {
        let fund = read(&text);
        let ledger = replay(&fund, last_day(&fund)).unwrap();
        for i in (0..fund.investors.len()).filter(|&i| fund.investors[i].pays_carry) {
            second_calculation(&fund, &ledger, i)?;
        }
    }

    /// Any change to a file gives a report or an error, and never a crash.
    #[test]
    fn strange_files_are_no_problem(text in funds(), at in any::<prop::sample::Index>(), with in any::<prop::sample::Index>()) {
        let mut words: Vec<&str> = text.split_inclusive([' ', '\n']).collect();
        let (at, with) = (at.index(words.len()), with.index(words.len()));
        words[at] = words[with];
        if let Ok(fund) = parse(&words.concat()) {
            let _ = report(&fund, None);
        }
    }
}

/// The value today of cash flows at a yearly rate, in cents of the first day.
fn present_value(flows: &[(Date, f64)], rate: f64) -> f64 {
    let first = flows[0].0;
    flows
        .iter()
        .map(|(date, amount)| amount / (1.0 + rate).powf((*date - first).get_days() as f64 / 365.0))
        .sum()
}

/// The cash flows of one investor as the waterfall sees them, and the carried interest from this investor. Later
/// investors count as if they joined at the first closing.
fn waterfall_flows(fund: &Fund, ledger: &Ledger, investor: usize) -> (Vec<(Date, f64)>, f64) {
    let mut flows: Vec<_> =
        contributions(fund, ledger, investor).into_iter().map(|c| (c.from, -c.amount)).collect();
    let mut carry = 0.0;
    for entry in &ledger.entries {
        match entry.what {
            What::Distribution(payment) => {
                flows.push((entry.date, entry.investors[investor] as f64));
                carry +=
                    share(fund, investor, ledger.payments[payment].amount) - entry.investors[investor] as f64;
            }
            What::Clawback => {
                flows.push((entry.date, entry.investors[investor] as f64));
                carry -= entry.investors[investor] as f64;
            }
            _ => {}
        }
    }
    flows.sort_by_key(|flow| flow.0);
    (flows, carry)
}

/// The part of an investor when all investors have joined, to a cent or two.
fn share(fund: &Fund, investor: usize, amount: Cents) -> f64 {
    let all: Cents = fund.investors.iter().map(|i| i.commitment).sum();
    amount as f64 * fund.investors[investor].commitment as f64 / all as f64
}

struct Contribution {
    /// Its place among the entries of the ledger.
    entry: usize,
    from: Date,
    amount: f64,
    /// None for fees, expenses and interest.
    deal: Option<usize>,
}

fn contributions(fund: &Fund, ledger: &Ledger, investor: usize) -> Vec<Contribution> {
    let from_draw = fund.terms.credit_line.as_ref().is_some_and(|line| line.hurdle_from_draw);
    let joins = fund.investors[investor].joins;
    let mut missed = 0;
    let mut contributions = Vec::new();
    for (place, entry) in ledger.entries.iter().enumerate() {
        let What::Call(purpose) = entry.what else { continue };
        let mut from = if from_draw { entry.used } else { entry.date };
        if purpose == Purpose::Fee && entry.date == joins && entry.investors[investor] < 0 {
            // A fee that a later investor pays for an earlier period counts from that period on.
            let months = fund.terms.fee.as_ref().unwrap().months;
            let period = fund.terms.first_closing + jiff::Span::new().months(months * missed);
            from = from.min(period);
            missed += 1;
        }
        let all_have_joined = fund.investors.iter().all(|i| i.joins <= entry.date);
        let amount = match purpose {
            Purpose::Fee => -entry.investors[investor] as f64,
            _ if all_have_joined => -entry.investors[investor] as f64,
            _ => share(fund, investor, -sum(&entry.investors)),
        };
        let deal = if let Purpose::Purchase(deal) = purpose { Some(deal) } else { None };
        contributions.push(Contribution { entry: place, from, amount, deal });
    }
    contributions
}

/// The part of the cost of each company that is sold or written down, or came back as income.
fn realised(fund: &Fund, until: usize) -> Vec<(f64, f64)> {
    let mut deals = vec![(0.0, 0.0, 0.0); fund.deals.len()]; // cost, gone, counted
    for event in &fund.events[..=until] {
        match event.kind {
            Kind::Buy { deal, amount } => deals[deal].0 += amount as f64,
            Kind::Income { deal, amount } => {
                deals[deal].2 = (deals[deal].2 + amount as f64).min(deals[deal].0)
            }
            Kind::Sell { deal, part, .. } => {
                let left = deals[deal].0 - deals[deal].1;
                deals[deal].1 += match part {
                    Part::All => left,
                    Part::Fraction(part) => (left * part.to_f64().unwrap()).round(),
                    Part::Cost(cost) => cost as f64,
                };
                deals[deal].2 = deals[deal].2.max(deals[deal].1);
            }
            _ => {}
        }
    }
    deals.into_iter().map(|(cost, _, counted)| (cost, counted)).collect()
}

fn second_calculation(fund: &Fund, ledger: &Ledger, investor: usize) -> Result<(), TestCaseError> {
    let all = contributions(fund, ledger, investor);
    // What the investor and the manager have so far.
    let mut received: Vec<(Date, f64)> = Vec::new();
    let mut carry = 0.0;
    // For the return of contributions: what is not returned yet.
    let (mut unreturned, mut profit) = (0.0, 0.0);
    let mut counted_before = vec![0.0; all.len()];
    // For simple interest: the day on which each amount counts, the day of its first interest, and the amount.
    let mut entered: Vec<(Date, Date, f64)> = Vec::new();
    let sales = fund
        .events
        .iter()
        .enumerate()
        .filter(|(_, event)| matches!(event.kind, Kind::Sell { .. } | Kind::Income { .. }));
    let distributions = ledger.entries.iter().enumerate().filter_map(|(place, entry)| match entry.what {
        What::Distribution(payment) => Some((place, entry, payment)),
        _ => None,
    });
    for ((position, event), (place, entry, payment)) in sales.zip(distributions) {
        // Which contributions count today, and how much of each.
        let deals = realised(fund, position);
        let parts: Vec<f64> = all
            .iter()
            .map(|c| {
                let (cost, counted) = match c.deal {
                    Some(deal) => deals[deal],
                    None => deals.iter().fold((0.0, 0.0), |sum, deal| (sum.0 + deal.0, sum.1 + deal.1)),
                };
                let known = c.entry < place;
                match fund.basis {
                    Basis::WholeFund => f64::from(known),
                    Basis::EachDeal if cost > 0.0 && known => counted / cost,
                    Basis::EachDeal => 0.0,
                }
            })
            .collect();
        let mut flows: Vec<(Date, f64)> = Vec::new();
        for ((c, part), before) in all.iter().zip(&parts).zip(&mut counted_before) {
            // The part that counted once stays, also when the fund buys more of the company.
            let part = part.max(*before);
            unreturned += c.amount * (part - *before);
            entered.push((event.date, c.from, -c.amount * (part - *before)));
            *before = part;
            flows.push((c.from, -c.amount * part));
        }
        let paid_in: f64 = -flows.iter().map(|flow| flow.1).sum::<f64>();
        flows.extend(&received);
        flows.sort_by_key(|flow| flow.0);
        let had: f64 = received.iter().map(|flow| flow.1).sum();

        let amount = share(fund, investor, ledger.payments[payment].amount);
        let (mut investors, mut manager, mut left) = (0.0, 0.0, amount);
        for tier in &fund.waterfalls[fund.investors[investor].waterfall].tiers {
            let part = tier.investors.to_f64().unwrap();
            let reached = |x: f64| {
                let (investors, manager) = (investors + x * part, manager + x * (1.0 - part));
                match tier.until {
                    None => false,
                    Some(Target::Returned) => investors >= unreturned,
                    Some(Target::Multiple(times)) => had + investors >= paid_in * times.to_f64().unwrap(),
                    Some(Target::Share(share)) => {
                        let profit = profit + investors + manager - f64::min(investors, unreturned);
                        carry + manager >= share.to_f64().unwrap() * profit
                    }
                    Some(Target::Earn { rate, simple }) => {
                        let rate = rate.to_f64().unwrap();
                        if simple {
                            let mut flows = entered.clone();
                            flows.push((event.date, event.date, investors));
                            return simple_interest(&flows, rate) <= 0.0;
                        }
                        let mut flows = flows.clone();
                        flows.push((event.date, investors));
                        present_value(&flows, rate) >= 0.0
                    }
                }
            };
            let taken = if reached(0.0) {
                0.0
            } else if !reached(left) {
                left
            } else {
                let (mut low, mut high) = (0.0, left);
                for _ in 0..60 {
                    let middle = (low + high) / 2.0;
                    if reached(middle) { high = middle } else { low = middle }
                }
                high
            };
            investors += taken * part;
            manager += taken * (1.0 - part);
            left -= taken;
        }
        let found = entry.investors[investor] as f64;
        // The engine divides whole cents among investors, and this calculation doesn't. Both start again from what
        // the engine paid.
        let allowed = 50.0 + amount * 1e-7;
        prop_assert!(
            (found - investors).abs() <= allowed,
            "{}: {found}, second calculation {investors}",
            event.date
        );
        let returned = f64::min(found, unreturned);
        unreturned -= returned;
        profit += amount - returned;
        carry += amount - found;
        received.push((event.date, found));
        entered.push((event.date, event.date, found));
    }
    Ok(())
}

/// What is missing for simple interest on contributions that are not returned yet, day by day.
fn simple_interest(flows: &[(Date, Date, f64)], rate: f64) -> f64 {
    let years = |from: Date, to: Date| (to - from).get_days() as f64 / 365.0;
    let (mut capital, mut interest, mut last) = (0.0, 0.0, flows[0].0);
    for &(date, since, amount) in flows {
        interest += capital * rate * years(last, date);
        interest -= amount * rate * years(since, date);
        last = date;
        if amount < 0.0 {
            // What the investor already has too much counts first.
            let ahead = f64::clamp(-interest, 0.0, -amount);
            interest += ahead;
            capital -= amount + ahead;
        } else {
            let returned = f64::min(amount, capital);
            capital -= returned;
            interest -= amount - returned;
        }
    }
    capital + interest
}
