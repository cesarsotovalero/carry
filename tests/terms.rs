//! Each term with numbers that can be checked by hand, and the messages for mistakes in a file.

mod common;

use carry::{
    EXAMPLES,
    ledger::{Purpose, What},
    parse::parse,
    report::{Report, report},
};
use common::{STANDARD, fund, m, near, run};

/// What each investor pays or receives, and the manager, in millions. Without entries of another kind.
fn entries(report: &Report, what: What) -> Vec<(String, Vec<f64>, f64)> {
    let wanted = report.entries.iter().filter(|entry| entry.what == what);
    wanted.map(|e| (e.date.to_string(), e.investors.iter().map(|&x| m(x)).collect(), m(e.manager))).collect()
}

/// A joins with 60m and B a year later with 40m. B takes over 40% of the purchase, pays 8% on it to A, and pays the
/// fee of the first year to the manager.
#[test]
fn a_later_investor() {
    let text = "fund \"Test\" in SEK
investors
  \"A\" 60m
  \"B\" 40m, joins 2023-01-01
terms
  first closing 2022-01-01
  fee 2% of commitments, every 12 months
  later investors pay 8% a year
waterfall for the whole fund
  100% to investors until contributions are returned
  80% to investors, 20% to the manager
events
  2022-01-01 buy \"C\" for 10m
  2023-06-01 value \"C\" at 10m";
    let report = run(text);
    let day = |year: i32| format!("{year}-01-01");
    assert_eq!(entries(&report, What::Equalisation), [(day(2023), vec![4.0, -4.0], 0.0)]);
    assert_eq!(entries(&report, What::LateInterest), [(day(2023), vec![0.32, -0.32], 0.0)]);
    let fees = [
        (day(2022), vec![-1.2, 0.0], 1.2),
        (day(2023), vec![0.0, -0.8], 0.8),
        (day(2023), vec![-1.2, -0.8], 2.0),
    ];
    assert_eq!(entries(&report, What::Call(Purpose::Fee)), fees);
    assert_eq!(report.investors.iter().map(|i| m(i.paid_in)).collect::<Vec<_>>(), [8.4, 5.92]);
}

/// 2% of commitments of 1bn while investing, then 1% of the cost of what is left, and 80% of 5m lowers the next fee.
#[test]
fn fees() {
    let terms = "first closing 2022-01-01\ninvestment period 1 year\n\
                 fee 2% of commitments, then 1% of invested capital, every 6 months\noffset 80% of fee income";
    let events = [
        "2022-01-01 buy \"C\" for 400m",
        "2022-03-01 fee income 5m",
        "2022-12-31 sell 25% of \"C\" for 100m",
        "2023-07-01 value \"C\" at 300m",
    ];
    let report = run(&fund("the whole fund", terms, &STANDARD, &events));
    let fees: Vec<f64> =
        entries(&report, What::Call(Purpose::Fee)).into_iter().map(|entry| entry.2).collect();
    assert_eq!(fees, [10.0, 6.0, 1.5, 1.5]);
}

/// The line pays 100m for 73 days, a fifth of a year, at 5% a year.
#[test]
fn credit_line() {
    let terms = "first closing 2022-01-01\ncredit line 100m at 5% a year, repaid after 73 days";
    let events = ["2022-01-01 buy \"C\" for 100m", "2023-01-01 sell \"C\" for 121m"];
    let mut report = run(&fund("the whole fund", terms, &STANDARD, &events));
    assert_eq!(
        entries(&report, What::Call(Purpose::Purchase(0))),
        [("2022-03-15".into(), vec![-100.0], 0.0)]
    );
    assert_eq!(entries(&report, What::Call(Purpose::Interest)), [("2022-03-15".into(), vec![-1.0], 0.0)]);
    // Contributions of 101m for 292 days: the hurdle is about 6.4m of the profit of 20m, and the manager gets 20%.
    assert_eq!(m(report.manager.carry_paid), 4.0);
    // Without the line, 100m become 117m in a year.
    near(report.without_credit_line.unwrap().irr.unwrap(), 0.17, 1e-6);
    assert!(report.fee_payers.measures.irr.unwrap() > 0.2);

    // A sale before the day of repayment repays the line first. A purchase above the limit is called at once.
    let events =
        ["2022-01-01 buy \"C\" for 100m", "2022-01-01 buy \"D\" for 1m", "2022-02-01 sell \"C\" for 100m"];
    report = run(&fund("the whole fund", terms, &STANDARD, &events));
    assert_eq!(entries(&report, What::Call(Purpose::Purchase(1)))[0].0, "2022-01-01");
    assert_eq!(entries(&report, What::Call(Purpose::Purchase(0)))[0].0, "2022-02-01");
}

/// The hurdle can count from the day on which the line pays. Then the manager waits longer.
#[test]
fn hurdle_from_the_draw() {
    let events = ["2022-01-01 buy \"C\" for 100m", "2023-01-01 sell \"C\" for 109.5m"];
    let carry = |from| {
        let terms =
            format!("first closing 2022-01-01\ncredit line 100m at 0% a year, repaid after 180 days{from}");
        m(run(&fund("the whole fund", &terms, &STANDARD, &events)).manager.carry_paid)
    };
    assert_eq!(carry(""), 1.9);
    assert_eq!(carry(", hurdle from the draw"), 1.5);
}

/// The investor has promised 1bn. Returned cost can be used again up to 120%, and profit never.
#[test]
fn calls_stop_at_the_commitment() {
    let events = [
        "2022-01-01 buy \"C\" for 900m",
        "2023-01-01 sell \"C\" for 1_500m",
        "2023-06-01 buy \"D\" for 301m",
    ];
    let error = |terms: &str| {
        let text = fund("the whole fund", &format!("first closing 2022-01-01\n{terms}"), &STANDARD, &events);
        report(&parse(&text).unwrap(), None).err().map(|error| format!("{error:#}"))
    };
    assert_eq!(
        error("").unwrap(),
        "line 15: on 2023-06-01 the fund needs 301,000,000 from \"Investor\", and can only call 100,000,000 more. \
         Raise the commitments, buy for less, or let the fund reuse returned cost"
    );
    assert!(
        error("reuse returned cost, up to 120% of commitments")
            .unwrap()
            .contains("only call 300,000,000 more")
    );
    assert_eq!(error("reuse returned cost, up to 121% of commitments"), None);
}

/// Half of the company is sold for 80m, and the other half is lost. In a waterfall for each deal, a loss that comes
/// later doesn't stop the first carried interest, and the clawback returns it.
#[test]
fn a_loss_after_a_gain() {
    let lines = [STANDARD[0], STANDARD[3]];
    let events = [
        "2022-01-01 buy \"C\" for 100m",
        "2023-01-01 sell 50% of \"C\" for 80m",
        "2024-01-01 write down \"C\" to 0",
    ];
    let carry = |basis, terms: &str, end: &[&str]| {
        let terms = format!("first closing 2022-01-01{terms}");
        m(run(&fund(basis, &terms, &lines, &[&events[..], end].concat())).manager.carry_paid)
    };
    let end = ["2024-01-02 end"];
    assert_eq!(carry("each deal", "\nclawback", &[]), 6.0);
    assert_eq!(carry("each deal", "\nclawback", &end), 0.0);
    assert_eq!(carry("each deal", "\nclawback, after 30% tax", &end), 1.8);
    assert_eq!(carry("each deal", "", &end), 6.0);
    assert_eq!(carry("the whole fund", "", &end), 0.0);
}

/// Investors without carried interest get their part of every payment in full.
#[test]
fn an_investor_without_fee_and_carry() {
    let text = fund(
        "the whole fund",
        "first closing 2022-01-01\nfee 2% of commitments, every 12 months",
        &[STANDARD[0], STANDARD[3]],
        &["2022-01-01 buy \"C\" for 100m", "2022-06-01 sell \"C\" for 200m"],
    );
    let report =
        run(&text.replace("\"Investor\" 1bn", "\"Investor\" 750m\n\"Manager\" 250m, no fee, no carry"));
    assert_eq!(report.investors.iter().map(|i| m(i.paid_in)).collect::<Vec<_>>(), [90.0, 25.0]);
    // 150m of 200m: 90m are returned, and 20% of the other 60m go to the manager.
    assert_eq!(report.investors.iter().map(|i| m(i.received)).collect::<Vec<_>>(), [138.0, 50.0]);
    assert_eq!(m(report.manager.carry_paid), 12.0);
}

/// The same 60m of profit for each investor before fees: B pays half the fee and half the carried interest of A.
#[test]
fn an_investor_with_own_terms() {
    let text = fund(
        "the whole fund",
        "first closing 2022-01-01\ninvestment period 1 year\nfee 2% of commitments, every 12 months",
        &[STANDARD[0], STANDARD[3]],
        &["2022-01-01 buy \"C\" for 100m", "2022-06-01 sell \"C\" for 200m"],
    );
    let own = "\"A\" 500m\n\"B\" 500m, fee 1% of commitments, then 0.5% of invested capital";
    let lines = "waterfall for \"B\"\n100% to investors until contributions are returned\n\
                 90% to investors, 10% to the manager\nevents";
    let report = run(&text.replace("\"Investor\" 1bn", own).replace("events", lines));
    assert_eq!(report.investors.iter().map(|i| m(i.paid_in)).collect::<Vec<_>>(), [60.0, 55.0]);
    // 100m each. A gives 20% of 40m, and B 10% of 45m.
    assert_eq!(report.investors.iter().map(|i| m(i.received)).collect::<Vec<_>>(), [92.0, 95.5]);
    let steps: Vec<_> =
        report.payments[0].steps.iter().map(|step| (m(step.investors), m(step.manager))).collect();
    assert_eq!(steps, [(60.0, 0.0), (32.0, 8.0), (55.0, 0.0), (40.5, 4.5)]);
    // 5m less fee and 3.5m less carried interest.
    assert_eq!(report.investors.iter().map(|i| i.own_terms.map(m)).collect::<Vec<_>>(), [None, Some(8.5)]);
}

#[test]
fn mistakes_have_a_line_and_a_reason() {
    let lines: Vec<_> = EXAMPLES[1].1.lines().filter(|line| !line.starts_with("  #")).collect();
    let good = &lines.join("\n");
    let cases = [
        (
            "fund \"Nordic Buyout I\" in SEK",
            "fund Nordic in SEK",
            "expected the name of the fund in quotation marks, found \"Nordic\"",
        ),
        ("2_400m", "2.4 bn", "expected the end of the line, found \"bn\""),
        ("2_400m", "2_400M", "expected an amount such as 120m, found \"2_400M\""),
        ("2_400m", "0.001", "0.001 has a fraction of a cent"),
        ("2_400m", "20_000_000m", "20_000_000m is too large"),
        ("Life Insurance Company", "First Pension Fund", "\"First Pension Fund\" is here twice"),
        ("\"Klinik Norr\" for 540m", "\"Klinik Norr for 540m", "a name has no closing quotation mark"),
        ("2018-09-28\n", "2018-9-28\n", "expected a date such as 2026-12-31, found \"2018-9-28\""),
        ("5 years", "50 years", "expected a number of years from 1 to 15, found \"50\""),
        ("offset 100%", "offset 101%", "101% is more than 100%"),
        (
            "  offset",
            "  fee 1% of commitments, every 3 months\n  offset",
            "the file has a second line about fee",
        ),
        (
            "  offset",
            "  hurdle 8%\n  offset",
            "expected first closing, investment period, fee, offset, later investors",
        ),
        ("80% to investors, 20%", "80% to investors, 30%", "the parts add up to 110%"),
        (
            "  100% to the manager until",
            "  20% to the manager, 80% to investors until",
            "the manager never reaches 20% of the profit with 20%",
        ),
        ("until investors earn 8% a year", "", "the line before this one takes everything that is left"),
        (
            "80% to investors, 20% to the manager",
            "80% to investors, 20% to the manager until investors have 2x",
            "the last line of the waterfall takes everything that is left",
        ),
        (
            "for the whole fund",
            "for the fund",
            "expected \"the whole fund\", \"each deal\" or the name of an investor, found \"the\"",
        ),
        (
            "for \"Life Insurance Company\"",
            "for \"Life Insurance\"",
            "the fund has no investor \"Life Insurance\"",
        ),
        ("for \"Life Insurance Company\"", "for \"The manager\"", "\"The manager\" pays no carry"),
        (
            "for \"Life Insurance Company\"",
            "for \"Life Insurance Company\", \"Life Insurance Company\"",
            "\"Life Insurance Company\" has a second waterfall",
        ),
        ("2019-02-04", "2018-02-04", "2018-02-04 is before the line above it"),
        (
            "value \"Bruk Industrier\" at 700m",
            "value \"Bruk\" at 700m",
            "the fund has not bought \"Bruk\" before this line",
        ),
        ("sell 40% of", "sell 40% from", "expected \"of\", found \"from\""),
        ("2019-12-31 index 117", "2019-12-31 index 0", "an index is more than zero"),
        ("2018-09-28 index 100", "2018-09-01 index 100", "2018-09-01 is before the first closing"),
    ];
    for (from, to, expected) in cases {
        let text = good.replacen(from, to, 1);
        assert_ne!(text, *good, "{from}");
        // The line of the mistake, or the one after an unfinished waterfall line.
        let changed = 1 + std::iter::zip(good.lines(), text.lines()).position(|(a, b)| a != b).unwrap();
        let error = format!("{:#}", parse(&text).unwrap_err());
        assert!(error.contains(expected), "{error}");
        let line = |line: usize| error.starts_with(&format!("line {line}: "));
        assert!(line(changed) || line(changed + 1), "line {changed}: {error}");
    }
    for (missing, expected) in [
        ("fund \"", "the file has no line such as: fund \"Name\" in SEK"),
        ("  first closing", "the terms have no first closing"),
        ("  investment period", "the fee needs a line with the investment period"),
        ("  fee", "\"First Pension Fund\" has an own fee, and the terms have no fee"),
    ] {
        let text: Vec<_> = good.lines().filter(|line| !line.starts_with(missing)).collect();
        assert_eq!(parse(&text.join("\n")).unwrap_err().to_string(), expected);
    }
    // Mistakes that only show in the calculation have their line too.
    let text = good.replace("sell 40% of", "sell 900m of");
    let error = format!("{:#}", report(&parse(&text).unwrap(), None).unwrap_err());
    assert_eq!(error, "line 61: the sale has a cost of 900,000,000, and only 700,000,000 is left");
}

/// The example has the same totals as the reports of EQT, on the day of each report.
#[test]
fn eqt_viii_agrees_with_its_sources() {
    let fund = parse(EXAMPLES[0].1).unwrap();
    let rows = include_str!("../data/eqt-viii.csv").lines().skip(1);
    let mut compared = 0;
    for row in rows {
        let cells: Vec<&str> = row.split(',').collect();
        let billions = |i: usize| cells[i].parse::<f64>().unwrap();
        let all = report(&fund, Some(cells[0].parse().unwrap())).unwrap().portfolio;
        for (found, expected) in [(all.cost, 1), (all.received, 5), (all.value, 6)] {
            near(m(found) / 1e3, billions(expected), 1e-9);
        }
        near(m(all.cost - all.cost_left) / 1e3, billions(2), 1e-9);
        compared += 1;
    }
    assert_eq!(compared, 14);
}

/// Every example fund and every sentence in the documentation is possible.
#[test]
fn the_documentation_is_right() {
    let documents = [include_str!("../docs/terms.md"), include_str!("../README.md")];
    let funds: Vec<&str> = documents
        .iter()
        .flat_map(|text| text.split("```fund\n").skip(1))
        .map(|rest| rest.split("```").next().unwrap())
        .collect();
    assert!(!funds.is_empty());
    for text in &funds {
        run(text);
    }

    let mut section = "";
    let mut tested = 0;
    for line in documents[0].lines() {
        if let Some(title) = line.strip_prefix("### ") {
            section = title;
        } else if line.starts_with("## ") {
            section = "";
        }
        let Some(sentence) = line.strip_prefix("| `").and_then(|line| line.split('`').next()) else {
            continue;
        };
        let mut lines: Vec<String> = funds[0].lines().map(String::from).collect();
        let first_word = sentence.split(' ').next().unwrap();
        let place = |start: &str| funds[0].lines().position(|line| line.trim() == start).unwrap() + 1;
        match section {
            "Investors" => lines.insert(
                place("investors"),
                sentence
                    .replace("\"Pension fund\"", "\"Other fund\"")
                    .replace("\"Foundation\"", "\"Other foundation\""),
            ),
            "Terms" => {
                lines.insert(place("terms"), sentence.into());
                let mut seen = false;
                lines.retain(|line| {
                    !line.trim().starts_with(first_word) || !std::mem::replace(&mut seen, true)
                });
            }
            "Waterfall" if sentence.contains("until") => {
                lines.insert(place("waterfall for the whole fund"), sentence.into())
            }
            "Waterfall" if sentence.starts_with("waterfall") => {
                let own = format!("{sentence}\n  90% to investors, 10% to the manager");
                lines.insert(place("events") - 1, own);
            }
            "Waterfall" => {
                let last = place("80% to investors, 20% to the manager");
                lines[last - 1] = sentence.into();
            }
            "Events" => {
                lines.truncate(place("2025-02-01 buy \"Company\" for 40m"));
                lines.push(sentence.into());
                if sentence.ends_with("end") {
                    lines.insert(lines.len() - 1, "2026-01-01 sell \"Company\" for 50m".into());
                }
            }
            _ => continue,
        }
        run(&lines.join("\n"));
        tested += 1;
    }
    assert_eq!(tested, 29);
}
