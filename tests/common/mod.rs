//! Helpers for the tests, and funds made up at random.
#![allow(dead_code)]

use carry::{
    money::Cents,
    parse::parse,
    report::{Report, report},
};
use proptest::{collection::vec, prelude::*};
use std::fmt::Write;

pub const STANDARD: [&str; 4] = [
    "100% to investors until contributions are returned",
    "100% to investors until investors earn 8% a year",
    "100% to the manager until the manager has 20% of the profit",
    "80% to investors, 20% to the manager",
];

/// A fund with one investor and no fees.
pub fn fund(basis: &str, terms: &str, waterfall: &[&str], events: &[&str]) -> String {
    format!(
        "fund \"Test\" in EUR\ninvestors\n\"Investor\" 1bn\nterms\n{terms}\nwaterfall for {basis}\n{}\nevents\n{}\n",
        waterfall.join("\n"),
        events.join("\n")
    )
}

pub fn run(text: &str) -> Report {
    report(&parse(text).unwrap_or_else(|error| panic!("{error:#}\n{text}")), None).unwrap()
}

/// In millions.
pub fn m(cents: Cents) -> f64 {
    cents as f64 / 1e8
}

#[track_caller]
pub fn near(found: f64, expected: f64, off: f64) {
    assert!((found - expected).abs() <= off, "found {found}, expected {expected}");
}

/// Funds of up to ten years with one to four investors, and up to four companies that are bought, valued, sold in
/// parts, or written down. At the end, everything is sold and the manager gives back what was too much.
pub fn funds() -> impl Strategy<Value = String> {
    let term = |text: &str| prop_oneof![Just(String::new()), Just(format!("{text}\n"))];
    let investors = vec((1_u32..900, 0_i64..400, any::<[bool; 4]>()), 1..=4);
    let terms = (
        prop_oneof![
            Just(String::new()),
            Just("fee 2% of commitments, then 1.5% of invested capital, every 3 months\n".to_string()),
            Just("fee 1.75% of commitments, every 6 months\n".to_string()),
        ],
        term("offset 80% of fee income"),
        term("later investors pay 8% a year"),
        prop_oneof![
            Just(String::new()),
            (1_u32..400, 1_u32..400, prop_oneof![Just(""), Just(", hurdle from the draw")]).prop_map(
                |(limit, days, from)| format!(
                    "credit line {limit}m at 5% a year, repaid after {days} days{from}\n"
                )
            ),
        ],
        (0_u32..50).prop_map(|tax| format!("clawback, after {tax}% tax\n")),
    );
    let waterfall = (prop_oneof![Just("the whole fund"), Just("each deal")], tiers());
    let companies = vec(
        (1_u32..300, 420_i64..1500, vec((30_i64..900, 0_u32..=100, 0_u32..900), 0..4), 0_u32..900),
        1..=4,
    );
    let costs = vec((400_i64..3000, 1_u32..20, any::<bool>()), 0..3);
    (investors, terms, waterfall, tiers(), companies, costs).prop_map(
        |(investors, terms, waterfall, own_waterfall, companies, costs)| {
            let first = jiff::civil::date(2020, 1, 1);
            let day = |days: i64| first + jiff::Span::new().days(days);
            let mut text = "fund \"Generated\" in SEK\ninvestors\n".to_string();
            let mut own = Vec::new();
            for (i, (commitment, joins, [no_fee, no_carry, own_fee, own_tiers])) in
                investors.iter().enumerate()
            {
                let joins = if i == 0 { 0 } else { *joins };
                let fee = match (no_fee, own_fee) {
                    (true, _) if i > 0 => ", no fee",
                    (_, true) if !terms.0.is_empty() => {
                        ", fee 1.5% of commitments, then 2% of invested capital"
                    }
                    _ => "",
                };
                let carry = if *no_carry && i > 0 { ", no carry" } else { "" };
                if carry.is_empty() && *own_tiers {
                    own.push(format!("\"Investor {i}\""));
                }
                writeln!(text, "\"Investor {i}\" {commitment}m, joins {}{fee}{carry}", day(joins)).unwrap();
            }
            let (fee, offset, late, line, clawback) = terms;
            writeln!(text, "terms\nfirst closing {first}\ninvestment period 4 years").unwrap();
            // The limit on calls has its own tests.
            writeln!(text, "{fee}{offset}{late}{line}{clawback}waterfall for {}", waterfall.0).unwrap();
            writeln!(text, "{}", waterfall.1.join("\n")).unwrap();
            if !own.is_empty() {
                writeln!(text, "waterfall for {}\n{}", own.join(", "), own_waterfall.join("\n")).unwrap();
            }
            writeln!(text, "events").unwrap();
            let commitments: u32 = investors.iter().map(|i| i.0).sum();
            let mut events = Vec::new();
            for (i, (price, bought, sales, last)) in companies.iter().enumerate() {
                // Before or after the last investor joins, and small enough to be called.
                let bought = if i == 0 { bought - 420 } else { *bought };
                let who_pays = if i == 0 { investors[0].0 } else { commitments };
                let price = f64::from(who_pays * price) / 300.0 * 0.12 + 0.01;
                events.push((day(bought), format!("buy \"C{i}\" for {price:.2}m")));
                let mut at = bought.max(420);
                for (after, part, gain) in sales {
                    at += after;
                    let gain = price * f64::from(*gain) / 300.0;
                    let what = match part % 5 {
                        0 => format!("income {:.2}m from \"C{i}\"", gain / 10.0),
                        1 => format!("value \"C{i}\" at {gain:.2}m"),
                        _ => format!("sell {part}% of \"C{i}\" for {gain:.2}m"),
                    };
                    events.push((day(at), what));
                }
                events.push((
                    day(at + 1),
                    format!("sell \"C{i}\" for {:.2}m", price * f64::from(*last) / 300.0),
                ));
            }
            for (at, amount, income) in costs {
                let amount = f64::from(commitments * amount) / 10_000.0;
                events.push((
                    day(at),
                    format!("{} {amount:.2}m", if income { "fee income" } else { "expense" }),
                ));
            }
            events.sort_by_key(|event| event.0);
            let end = events.last().unwrap().0;
            events.push((end, "end".into()));
            for (day, event) in events {
                writeln!(text, "{day} {event}").unwrap();
            }
            text
        },
    )
}

/// Waterfalls with a hurdle or a multiple, with or without a catch-up.
fn tiers() -> impl Strategy<Value = Vec<String>> {
    let returned = STANDARD[0].to_string();
    let hurdle = prop_oneof![
        (1_u32..15).prop_map(|rate| format!("100% to investors until investors earn {rate}% a year")),
        (1_u32..15).prop_map(|rate| format!("100% to investors until investors earn {rate}% a year, simple")),
        (11_u32..30).prop_map(|tenths| format!(
            "100% to investors until investors have {}x",
            f64::from(tenths) / 10.0
        )),
    ];
    let catch_up = prop_oneof![
        Just(vec![]),
        (30_u32..=100).prop_map(|part| {
            vec![format!(
                "{}% to investors, {part}% to the manager until the manager has 20% of the profit",
                100 - part
            )]
        })
    ];
    let super_carry = prop_oneof![
        Just(vec!["80% to investors, 20% to the manager".to_string()]),
        Just(vec![
            "80% to investors, 20% to the manager until investors earn 20% a year".to_string(),
            "70% to investors, 30% to the manager".to_string(),
        ]),
    ];
    (hurdle, catch_up, super_carry)
        .prop_map(move |(hurdle, catch_up, last)| [vec![returned.clone(), hurdle], catch_up, last].concat())
}
