//! Waterfalls that other people calculated and published. The links are in docs/terms.md.

mod common;

use common::{STANDARD, fund, m, near, run};

const SIMPLE: [&str; 4] =
    [STANDARD[0], "100% to investors until investors earn 8% a year, simple", STANDARD[2], STANDARD[3]];
const TWO_COMPANIES: [&str; 5] = [
    "2026-01-01 buy \"A\" for 5m",
    "2026-01-01 buy \"B\" for 5m",
    "2027-01-01 sell \"A\" for 8m",
    "2028-01-01 sell \"B\" for 4m",
    "2028-01-01 end",
];

/// One entry for each payment, and in it one (investors, manager) for each line, in millions.
fn steps(report: &carry::report::Report) -> Vec<Vec<(f64, f64)>> {
    let step = |paid: &carry::waterfall::Paid| (m(paid.investors), m(paid.manager));
    report.payments.iter().map(|payment| payment.steps.iter().map(step).collect()).collect()
}

/// Ryan O'Connell, CFA: "European vs American waterfall". 10m in two companies, 8% simple interest.
#[test]
fn whole_fund_and_each_deal() {
    let report = run(&fund("the whole fund", "first closing 2026-01-01\nclawback", &SIMPLE, &TWO_COMPANIES));
    assert_eq!(
        steps(&report),
        [
            vec![(8.0, 0.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)],
            vec![(2.0, 0.0), (0.96, 0.0), (0.0, 0.24), (0.64, 0.16)]
        ]
    );
    assert_eq!((m(report.investors[0].received), m(report.manager.carry_paid)), (11.6, 0.4));
    near(report.investors[0].measures.irr.unwrap(), 0.1211, 5e-5);
    near(report.investors[0].measures.tvpi.unwrap(), 1.16, 1e-9);

    let report = run(&fund("each deal", "first closing 2026-01-01\nclawback", &SIMPLE, &TWO_COMPANIES));
    assert_eq!(steps(&report)[0], [(5.0, 0.0), (0.4, 0.0), (0.0, 0.1), (2.0, 0.5)]);
    assert_eq!(m(report.payments[1].steps[0].investors), 4.0);
    // 0.6 was paid for A, and 0.2 comes back at the end.
    assert_eq!((m(report.investors[0].received), m(report.manager.carry_paid)), (11.6, 0.4));
    near(report.investors[0].measures.irr.unwrap(), 0.1163, 5e-5);
}

/// Not Very Private Equity: 100m for five years, 8% with compounding, full catch-up. Four results.
#[test]
fn hurdle_with_compounding() {
    for (price, investors, manager) in
        [(130, 130.0, 0.0), (155, 146.9, 8.1), (170, 156.0, 14.0), (250, 220.0, 30.0)]
    {
        let sale = format!("2030-12-31 sell \"A\" for {price}m");
        let events = ["2026-01-01 buy \"A\" for 100m", &sale];
        let report = run(&fund("the whole fund", "first closing 2026-01-01", &STANDARD, &events));
        near(m(report.investors[0].received), investors, 0.05);
        near(m(report.manager.carry_paid), manager, 0.05);
    }
}

/// Allocations.com: 10m in, 20m out, and 2m for the hurdle.
#[test]
fn four_lines() {
    let events = ["2026-01-01 buy \"A\" for 10m", "2028-07-02 sell \"A\" for 20m"]; // 2.5 years at 8% are 2m
    let report = run(&fund("the whole fund", "first closing 2026-01-01", &SIMPLE, &events));
    let wanted = [(10.0, 0.0), (2.0, 0.0), (0.0, 0.5), (6.0, 1.5)];
    for (found, wanted) in steps(&report)[0].iter().zip(wanted) {
        near(found.0, wanted.0, 0.002);
        near(found.1, wanted.1, 0.002);
    }
}

/// Kirkland & Ellis, 2009: 10m in A and 15m in B, no hurdle. B is sold first for 25m, then A for 8m, and the manager
/// has 0.4m too much.
#[test]
fn clawback() {
    let lines = [STANDARD[0], STANDARD[3]];
    let events = [
        "2026-01-01 buy \"A\" for 10m",
        "2026-01-01 buy \"B\" for 15m",
        "2028-01-01 sell \"B\" for 25m",
        "2029-01-01 sell \"A\" for 8m",
        "2029-01-01 end",
    ];
    let paid = |tax| {
        let terms = format!("first closing 2026-01-01\nclawback{tax}");
        let report = run(&fund("each deal", &terms, &lines, &events));
        assert_eq!(m(report.payments[0].steps[1].manager), 2.0);
        m(report.manager.carry_paid)
    };
    assert_eq!(paid(""), 1.6);
    // With 90% tax, the manager only has 0.2m left to give back.
    assert_eq!(paid(", after 90% tax"), 1.8);
}

/// EQT's prospectus of 2019, page 101: 100 becomes 200, fees and expenses are 12, and the carried interest is 18.
#[test]
fn eqt_prospectus() {
    let events =
        ["2019-01-01 expense 12m", "2019-01-01 buy \"A\" for 100m", "2024-01-01 sell \"A\" for 200m"];
    let report = run(&fund("the whole fund", "first closing 2019-01-01", &STANDARD, &events));
    assert_eq!(m(report.manager.carry_paid), 17.6);
    assert_eq!(m(report.investors[0].received - report.investors[0].paid_in), 70.4);
}
