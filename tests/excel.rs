//! LibreOffice calculates the workbooks again, and must reach the same numbers as the engine.

mod common;

use calamine::{Data, Range, Reader, Xlsx, open_workbook};
use carry::{
    EXAMPLES,
    excel::workbook,
    parse::parse,
    report::{Measures, Report, report},
};
use proptest::{strategy::Strategy, strategy::ValueTree, test_runner::TestRunner};
use std::{fs, process::Command};

/// LibreOffice trusts the numbers in a workbook unless this setting says always.
const ALWAYS_CALCULATE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<item oor:path="/org.openoffice.Office.Calc/Formula/Load"><prop oor:name="OOXMLRecalcMode" oor:op="fuse"><value>0</value></prop></item>
</oor:items>"#;

#[test]
#[ignore = "needs LibreOffice"]
fn libreoffice_reaches_the_same_numbers() {
    let folder = tempfile::tempdir().unwrap();
    let path = |name: &str| folder.path().join(name);
    fs::create_dir_all(path("profile/user")).unwrap();
    fs::write(path("profile/user/registrymodifications.xcu"), ALWAYS_CALCULATE).unwrap();

    let mut texts: Vec<String> = EXAMPLES.iter().map(|example| example.1.to_string()).collect();
    // So many investors that the names of columns have two letters.
    let many: String = (0..30).map(|i| format!("\"Investor {i}\" {}m\n", i + 1)).collect();
    texts.push(texts[1].replace("  \"First Pension Fund\"", &format!("{many}  \"First Pension Fund\"")));
    let mut runner = TestRunner::deterministic();
    while texts.len() < 60 {
        texts.push(common::funds().new_tree(&mut runner).unwrap().current());
    }
    // Half of the funds are reported on a day in the middle, when companies and the credit line are open.
    let reports: Vec<Report> = (0..)
        .zip(&texts)
        .map(|(i, text)| {
            let fund = parse(text).unwrap();
            let events = &fund.events;
            let day = events[if i % 2 == 0 { events.len() - 1 } else { events.len() / 2 }].date;
            report(&fund, Some(day)).unwrap()
        })
        .collect();
    let names: Vec<_> = (0..texts.len()).map(|i| format!("{i}.xlsx")).collect();
    for ((report, text), name) in reports.iter().zip(&texts).zip(&names) {
        // The results stored in the file are wrong on purpose, so that only a real calculation passes. The rate is
        // only a little wrong, because it is also the first guess of XIRR.
        let mut stale = report.clone();
        let wrong = |m: &mut Measures| {
            *m = Measures {
                irr: m.irr.map(|irr| irr + 0.004),
                tvpi: Some(9.0),
                dpi: Some(9.0),
                rvpi: Some(9.0),
            }
        };
        wrong(&mut stale.fee_payers.measures);
        stale.without_credit_line.iter_mut().for_each(wrong);
        stale.investors.iter_mut().for_each(|side| wrong(&mut side.measures));
        fs::write(path(name), workbook(&stale, text).unwrap()).unwrap();
    }
    let done = Command::new("soffice")
        .arg(format!("-env:UserInstallation=file://{}", path("profile").display()))
        .args(["--headless", "--convert-to", "xlsx", "--outdir", "calculated"])
        .args(&names)
        .current_dir(folder.path())
        .output()
        .expect("soffice starts");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));

    let mut compared = 0;
    for (report, name) in reports.iter().zip(&names) {
        let mut book: Xlsx<_> = open_workbook(path("calculated").join(name)).unwrap();
        let sheet = book.worksheet_range("Performance").unwrap();
        let fee_payers = &report.fee_payers;
        let mut check = |column: u32, m: &Measures, amounts: Option<[i64; 3]>| {
            let cell = |row| number(&sheet, 3 + row, column);
            let mut same = |row: u32, expected: Option<f64>, allowed: f64| {
                let found = cell(row);
                let agree = match (found, expected) {
                    (Some(found), Some(expected)) => (found - expected).abs() <= allowed,
                    (None, None) => true,
                    _ => false,
                };
                assert!(agree, "{name}, row {row}, column {column}: {found:?}, and the engine {expected:?}");
                compared += 1;
            };
            // XIRR gives up when almost everything is lost.
            if cell(1).is_some() || m.irr.is_some_and(|irr| irr > -0.99) {
                same(1, m.irr, 1e-6);
            }
            same(2, m.tvpi, 1e-9);
            same(3, m.dpi, 1e-9);
            same(4, m.rvpi, 1e-9);
            for (row, amount) in (5..).zip(amounts.into_iter().flatten()) {
                same(row, Some(amount as f64 / 100.0), 0.001);
            }
        };
        let amounts = |side: &carry::report::Side| Some([side.paid_in, side.received, side.value]);
        check(1, &fee_payers.measures, amounts(fee_payers));
        check(2, &report.without_credit_line.unwrap_or(fee_payers.measures), None);
        for (column, side) in (3..).zip(&report.investors) {
            check(column, &side.measures, amounts(side));
        }
    }
    println!("{compared} cells in {} workbooks are the same", reports.len());
}

fn number(sheet: &Range<Data>, row: u32, column: u32) -> Option<f64> {
    match sheet.get_value((row, column)) {
        Some(Data::Float(number)) => Some(*number),
        Some(Data::Int(number)) => Some(*number as f64),
        Some(Data::String(text)) if text == "n/a" => None,
        other => panic!("row {row}, column {column}: {other:?}"),
    }
}
