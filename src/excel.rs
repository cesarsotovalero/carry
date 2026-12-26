//! Writes a report as an Excel workbook. Cash flows carry the transaction types of the ILPA Performance Template
//! (granular methodology, version 1.1), and the measures are formulas over them, so that a reader can check both.

use crate::{
    ledger::{Purpose, What},
    report::{Report, Side},
};
use anyhow::Result;
use jiff::civil::Date;
use rust_xlsxwriter::{
    ExcelDateTime, Format, FormatAlign, FormatBorder, Formula, Workbook, Worksheet,
    utility::column_number_to_name as letter,
};

/// One row of the cash flow table.
struct Row {
    date: Date,
    kind: String,
    company: String,
    investors: Vec<i64>,
    with_line: bool,
    without_line: bool,
}

struct Styles {
    title: Format,
    head: Format,
    /// Above a column of numbers.
    number_head: Format,
    text: Format,
    date: Format,
    amount: Format,
    percent: Format,
    multiple: Format,
}

/// `text` is the fund file, which goes on a sheet of its own.
pub fn workbook(report: &Report, text: &str) -> Result<Vec<u8>> {
    let styles = Styles {
        title: Format::new().set_bold().set_font_size(14),
        head: Format::new().set_bold().set_text_wrap().set_border_bottom(FormatBorder::Thin),
        number_head: Format::new()
            .set_bold()
            .set_text_wrap()
            .set_border_bottom(FormatBorder::Thin)
            .set_align(FormatAlign::Right),
        text: Format::new(),
        date: Format::new().set_num_format("yyyy-mm-dd").set_align(FormatAlign::Left),
        amount: Format::new().set_num_format("#,##0;-#,##0;-"),
        percent: Format::new().set_num_format("0.0%"),
        multiple: Format::new().set_num_format("0.00\"x\""),
    };
    let rows = cash_flows(report);
    let mut book = Workbook::new();
    performance(book.add_worksheet(), report, &rows, &styles)?;
    cash_flow_sheet(book.add_worksheet(), report, &rows, &styles)?;
    waterfall(book.add_worksheet(), report, &styles)?;
    companies(book.add_worksheet(), report, &styles)?;
    let terms = book.add_worksheet().set_name("Terms")?;
    terms.set_column_width(0, 110)?;
    for (row, line) in (0..).zip(text.lines()) {
        terms.write_string(row, 0, line)?;
    }
    Ok(book.save_to_buffer()?)
}

fn cash_flows(report: &Report) -> Vec<Row> {
    let mut rows = Vec::new();
    let company = |purpose: Purpose| match purpose {
        Purpose::Purchase(deal) => report.deals.get(deal).map_or(String::new(), |deal| deal.name.clone()),
        _ => String::new(),
    };
    for entry in &report.entries {
        let mut add = |date, kind: &str, company: String, investors: Vec<i64>, with_line, without_line| {
            if investors.iter().any(|&amount| amount != 0) {
                rows.push(Row { date, kind: kind.into(), company, investors, with_line, without_line });
            }
        };
        let only = |sign: i64| -> Vec<i64> {
            entry.investors.iter().map(|&amount| if amount * sign > 0 { amount } else { 0 }).collect()
        };
        match entry.what {
            What::Call(purpose) => {
                let call = match purpose {
                    Purpose::Purchase(_) => "Capital Call: Investments",
                    Purpose::Fee => "Capital Call: Management Fees",
                    Purpose::Expense => "Capital Call: Partnership Expenses",
                    Purpose::Interest => "Capital Call: Fund-Level Subscription Facility Fees/Interest",
                };
                let part = match purpose {
                    Purpose::Purchase(_) => "Investments",
                    _ => "Management Fees/Partnership Expenses",
                };
                let paid_by_line = entry.used < entry.date && purpose != Purpose::Interest;
                if paid_by_line {
                    let kind = format!("Fund-Level Subscription Facility Drawdown: {part}");
                    add(entry.used, &kind, company(purpose), entry.investors.clone(), false, true);
                    let kind =
                        format!("Synthetic Distribution: Fund-Level Subscription Facility Repayment: {part}");
                    let back = entry.investors.iter().map(|amount| -amount).collect();
                    add(entry.date, &kind, company(purpose), back, false, true);
                }
                add(
                    entry.date,
                    call,
                    company(purpose),
                    entry.investors.clone(),
                    true,
                    purpose != Purpose::Interest,
                );
            }
            What::Equalisation => {
                add(entry.date, "Capital Call: Investments", String::new(), only(-1), true, true);
                let kind = "Distribution: Return of Excess Capital Called: Investments";
                add(entry.date, kind, String::new(), only(1), true, true);
            }
            What::LateInterest => {
                let kind = "Interest between investors for a later closing (not an ILPA type)";
                add(entry.date, kind, String::new(), entry.investors.clone(), true, true);
            }
            What::Distribution(payment) => {
                let company = report.payments[payment].company.clone();
                add(entry.date, "Distribution: Permanent", company, entry.investors.clone(), true, true);
            }
            What::Clawback => {
                add(entry.date, "Carry / Clawback", String::new(), entry.investors.clone(), true, true)
            }
        }
    }
    for (date, investors) in &report.open_draws {
        rows.push(Row {
            date: *date,
            kind: "Fund-Level Subscription Facility Drawdown (not repaid yet)".into(),
            company: String::new(),
            investors: investors.iter().map(|amount| -amount).collect(),
            with_line: false,
            without_line: true,
        });
    }
    rows.sort_by_key(|row| row.date);
    rows
}

fn date(date: Date) -> Result<ExcelDateTime> {
    Ok(ExcelDateTime::from_ymd(date.year() as u16, date.month() as u8, date.day() as u8)?)
}

fn units(cents: i64) -> f64 {
    cents as f64 / 100.0
}

/// Writes the names of columns. From `numbers` on, they stand above numbers.
fn write_heads<'a>(
    sheet: &mut Worksheet,
    row: u32,
    heads: impl IntoIterator<Item = &'a str>,
    numbers: u16,
    styles: &Styles,
) -> Result<()> {
    for (column, head) in (0..).zip(heads) {
        let format = if column < numbers { &styles.head } else { &styles.number_head };
        sheet.write_with_format(row, column, head, format)?;
    }
    // On paper, a sheet is as wide as the page.
    sheet.set_landscape().set_print_fit_to_pages(1, 0);
    Ok(())
}

/// The part of the investors who pay fees, or of all if nobody does.
fn fee_payers(report: &Report, investors: &[i64]) -> i64 {
    let all = !report.investors.iter().any(|i| i.pays_fee);
    investors.iter().zip(&report.investors).filter(|(_, i)| all || i.pays_fee).map(|(amount, _)| amount).sum()
}

/// The value for investors who pay fees as if they had paid what the credit line still has to get back.
fn value_without_line(report: &Report) -> i64 {
    let owed: i64 = report.open_draws.iter().map(|draw| fee_payers(report, &draw.1)).sum();
    report.fee_payers.value + owed + fee_payers(report, &report.open_interest)
}

const HEAD: u32 = 3;
const FLOWS: &str = "Cash flows";

/// Columns of the cash flow table: date, type, company, with the line, without the line, then each investor.
fn cash_flow_sheet(sheet: &mut Worksheet, report: &Report, rows: &[Row], styles: &Styles) -> Result<()> {
    sheet.set_name(FLOWS)?.set_freeze_panes(HEAD + 1, 0)?;
    sheet.write_with_format(0, 0, "Cash flows between investors and the fund", &styles.title)?;
    let note = format!(
        "In {}. Below zero is paid by investors. Types follow the ILPA Performance Template.",
        report.currency
    );
    sheet.write(1, 0, note)?;
    let heads =
        ["Date", "Transaction type", "Company", "Fee payers, with the credit line", "Fee payers, without it"];
    let names = report.investors.iter().map(|investor| investor.name.as_str());
    write_heads(sheet, HEAD, heads.into_iter().chain(names), 3, styles)?;
    sheet.set_column_width(0, 12)?.set_column_width(1, 66)?.set_column_width(2, 20)?;
    sheet.set_column_range_width(3, 4 + report.investors.len() as u16, 18)?;
    let mut row_number = HEAD + 1;
    for row in rows {
        let total = units(fee_payers(report, &row.investors));
        sheet.write_with_format(row_number, 0, &date(row.date)?, &styles.date)?;
        sheet.write(row_number, 1, &row.kind)?.write(row_number, 2, &row.company)?;
        sheet.write_with_format(row_number, 3, if row.with_line { total } else { 0.0 }, &styles.amount)?;
        sheet.write_with_format(row_number, 4, if row.without_line { total } else { 0.0 }, &styles.amount)?;
        // What investors really paid and received, so nothing that only the credit line did.
        for (column, &amount) in (5..).zip(row.investors.iter().filter(|_| row.with_line)) {
            sheet.write_with_format(row_number, column, units(amount), &styles.amount)?;
        }
        row_number += 1;
    }
    sheet.write_with_format(row_number, 0, &date(report.date)?, &styles.date)?;
    sheet.write(row_number, 1, "NAV, after carried interest if everything were sold today")?;
    sheet.write_with_format(row_number, 3, units(report.fee_payers.value), &styles.amount)?;
    sheet.write_with_format(row_number, 4, units(value_without_line(report)), &styles.amount)?;
    for (column, investor) in (5..).zip(&report.investors) {
        sheet.write_with_format(row_number, column, units(investor.value), &styles.amount)?;
    }
    Ok(())
}

fn performance(sheet: &mut Worksheet, report: &Report, rows: &[Row], styles: &Styles) -> Result<()> {
    sheet.set_name("Performance")?.set_column_width(0, 46)?.set_column_range_width(
        1,
        2 + report.investors.len() as u16,
        22,
    )?;
    sheet.write_with_format(0, 0, format!("{} on {}", report.name, report.date), &styles.title)?;
    let basis = if report.whole_fund { "the whole fund" } else { "each deal" };
    sheet.write(1, 0, format!("In {}. Waterfall for {basis}.", report.currency))?;

    let heads =
        ["Between the fund and investors", "Fee payers, with the credit line", "Fee payers, without it"];
    let names = report.investors.iter().map(|investor| investor.name.as_str());
    write_heads(sheet, HEAD, heads.into_iter().chain(names), 1, styles)?;
    let labels = ["Net IRR", "Net TVPI", "DPI", "RVPI", "Paid in", "Received", "NAV"];
    for (row, label) in (HEAD + 1..).zip(labels) {
        sheet.write(row, 0, label)?;
    }
    // Rows of the cash flow table in Excel's numbers. The last one is the NAV.
    let (first, nav) = (HEAD + 2, HEAD + 2 + rows.len() as u32);
    let amounts = |side: &Side| [side.paid_in, side.received, side.value];
    let together = &report.fee_payers;
    let without = report.without_credit_line.unwrap_or(together.measures);
    let flows: i64 =
        rows.iter().filter(|row| row.without_line).map(|row| fee_payers(report, &row.investors)).sum();
    let amounts_without = [together.received - flows, together.received, value_without_line(report)];
    let mut sides = vec![(together.measures, amounts(together)), (without, amounts_without)];
    sides.extend(report.investors.iter().map(|side| (side.measures, amounts(side))));
    for (column, (measures, amounts)) in (1_u16..).zip(sides) {
        // The same side is two columns further right in the table of cash flows.
        let (own, letter) = (letter(column), letter(column + 2));
        let range = |end: u32| format!("'{FLOWS}'!{letter}{first}:{letter}{end}");
        let cell = |row: u32| format!("{own}{}", HEAD + 1 + row);
        // The kinds of cash flow that are money back, and not a lower call.
        let types = format!("'{FLOWS}'!B{first}:B{}", nav - 1);
        let back = |sign: &str| {
            format!(
                "SUMIFS({0},{types},\"Distribution: Permanent\")+SUMIFS({0},{types},\"Carry / Clawback\")+SUMIFS({0},{types},\"Interest between*\",{0},\"{sign}0\")",
                range(nav - 1)
            )
        };
        let mut write = |row: u32, formula: String, result: Option<f64>, format: &Format| -> Result<()> {
            let result = result.map_or("n/a".into(), |value| value.to_string());
            sheet.write_with_format(HEAD + row, column, Formula::new(formula).set_result(result), format)?;
            Ok(())
        };
        let ratio = |a: &str| format!("=IFERROR(({a})/{},\"n/a\")", cell(5));
        let dates = format!("'{FLOWS}'!A{first}:A{nav}");
        // XIRR gets lost after a large loss when its first guess is far away, and when no rate exists.
        let xirr = measures.irr.map_or("=\"n/a\"".into(), |irr| {
            format!("=IFERROR(XIRR({},{dates},{:.2}),\"n/a\")", range(nav), irr)
        });
        write(1, xirr, measures.irr, &styles.percent)?;
        write(2, ratio(&format!("{}+{}", cell(6), cell(7))), measures.tvpi, &styles.multiple)?;
        write(3, ratio(&cell(6)), measures.dpi, &styles.multiple)?;
        write(4, ratio(&cell(7)), measures.rvpi, &styles.multiple)?;
        let [paid, received, value] = amounts.map(|amount| Some(units(amount)));
        let paid_in = format!("={}-SUM({})", cell(6), range(nav - 1));
        write(5, paid_in, paid, &styles.amount)?;
        write(6, format!("={}", back(">")), received, &styles.amount)?;
        write(7, format!("='{FLOWS}'!{letter}{nav}"), value, &styles.amount)?;
    }

    let row = HEAD + 10;
    write_heads(sheet, row, ["Between the fund and companies", "All companies"], 1, styles)?;
    sheet.write(row + 1, 0, "Gross IRR")?;
    number(sheet, row + 1, 1, report.portfolio.irr, &styles.percent)?;
    sheet.write(row + 2, 0, "Gross MOIC")?;
    number(sheet, row + 2, 1, report.portfolio.multiple, &styles.multiple)?;
    write_heads(sheet, row + 4, ["The manager", report.currency.as_str()], 1, styles)?;
    let manager = [
        ("Fees until today", report.manager.fees),
        ("Carried interest paid until today", report.manager.carry_paid),
        ("Carried interest if everything were sold today", report.manager.carry_earned),
    ];
    for (row, (label, amount)) in (row + 5..).zip(manager) {
        sheet.write(row, 0, label)?.write_with_format(row, 1, units(amount), &styles.amount)?;
    }
    if let Some(index) = report.index {
        sheet.write_with_format(row + 9, 0, "Fee payers compared with the index", &styles.head)?;
        sheet.write(row + 10, 0, "Public market equivalent (Kaplan-Schoar)")?;
        number(sheet, row + 10, 1, Some(index.ks_pme), &styles.multiple)?;
        sheet.write(row + 11, 0, "Direct Alpha, a year")?;
        number(sheet, row + 11, 1, index.direct_alpha, &styles.percent)?;
    }
    Ok(())
}

fn number(sheet: &mut Worksheet, row: u32, column: u16, value: Option<f64>, format: &Format) -> Result<()> {
    match value {
        Some(value) => sheet.write_with_format(row, column, value, format)?,
        None => sheet.write(row, column, "n/a")?,
    };
    Ok(())
}

fn waterfall(sheet: &mut Worksheet, report: &Report, styles: &Styles) -> Result<()> {
    sheet.set_name("Waterfall")?.set_freeze_panes(HEAD + 1, 0)?;
    sheet
        .set_column_width(0, 12)?
        .set_column_width(1, 20)?
        .set_column_width(2, 66)?
        .set_column_range_width(3, 4, 20)?;
    sheet.write_with_format(0, 0, "How each payment was divided", &styles.title)?;
    sheet.write(1, 0, format!("In {}.", report.currency))?;
    write_heads(
        sheet,
        HEAD,
        ["Date", "Company", "Line of the waterfall", "Investors", "Manager"],
        3,
        styles,
    )?;
    let mut row = HEAD + 1;
    for payment in &report.payments {
        let free = (payment.free != 0).then_some((
            "Investors without carried interest".to_string(),
            payment.free,
            0,
        ));
        let steps =
            report.tiers.iter().zip(&payment.steps).map(|(tier, p)| (tier.label(), p.investors, p.manager));
        for (text, investors, manager) in free.into_iter().chain(steps) {
            sheet.write_with_format(row, 0, &date(payment.date)?, &styles.date)?;
            sheet.write_with_format(row, 1, &payment.company, &styles.text)?.write(row, 2, text)?;
            sheet.write_with_format(row, 3, units(investors), &styles.amount)?;
            sheet.write_with_format(row, 4, units(manager), &styles.amount)?;
            row += 1;
        }
    }
    Ok(())
}

fn companies(sheet: &mut Worksheet, report: &Report, styles: &Styles) -> Result<()> {
    sheet.set_name("Companies")?.set_column_width(0, 24)?.set_column_range_width(1, 6, 18)?;
    sheet.write_with_format(0, 0, "Companies, before fees and carried interest", &styles.title)?;
    sheet.write(1, 0, format!("In {}, on {}.", report.currency, report.date))?;
    let heads = ["Company", "Invested", "Cost left", "Received", "Value", "MOIC", "IRR"];
    write_heads(sheet, HEAD, heads, 1, styles)?;
    for (row, deal) in (HEAD + 1..).zip(report.deals.iter().chain([&report.portfolio])) {
        sheet.write(row, 0, &deal.name)?;
        for (column, amount) in (1..).zip([deal.cost, deal.cost_left, deal.received, deal.value]) {
            sheet.write_with_format(row, column, units(amount), &styles.amount)?;
        }
        number(sheet, row, 5, deal.multiple, &styles.multiple)?;
        number(sheet, row, 6, deal.irr, &styles.percent)?;
    }
    Ok(())
}
