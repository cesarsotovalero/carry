mod model;

use anyhow::{Context, Result, bail};
use carry::{
    EXAMPLES,
    contract::{self, Contract},
    draft::draft,
    excel,
    money::Cents,
    parse::parse,
    pdf,
    report::{Report, report},
};
use clap::{Parser, Subcommand};
use jiff::civil::Date;
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

/// Private equity fund terms as readable text that runs.
#[derive(Parser)]
#[command(version)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read the terms of a contract with a language model, and print them as a fund
    Read {
        /// The agreement, and side letters as further files. PDF or plain text
        #[arg(required = true)]
        contract: Vec<PathBuf>,
        #[command(flatten)]
        model: model::Model,
    },
    /// Print an example fund, to save and change
    Example {
        /// eqt-viii, from public reports, or nordic-buyout, which is made up
        #[arg(default_value = "nordic-buyout")]
        name: String,
    },
    /// Calculate a fund and print the result
    Run {
        fund: PathBuf,
        /// The day to report on. By default, the day of the last event
        #[arg(long)]
        on: Option<Date>,
        /// Print everything as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show how each payment was divided, line by line
    Why {
        fund: PathBuf,
        /// Only the payments of this day
        #[arg(long)]
        on: Option<Date>,
    },
    /// Show what changes for investors and the manager between two sets of terms
    Compare { one: PathBuf, other: PathBuf },
    /// Write a workbook, with cash flows as in the ILPA templates
    Excel {
        fund: PathBuf,
        #[arg(long)]
        on: Option<Date>,
        /// The workbook to write. By default, next to the fund
        #[arg(long)]
        to: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    match Arguments::parse().command {
        Command::Read { contract, model } => read_contract(&contract, &model)?,
        Command::Example { name } => match EXAMPLES.iter().find(|example| example.0 == name) {
            Some((_, text)) => print!("{text}"),
            None => bail!("the examples are {}", EXAMPLES.map(|example| example.0).join(" and ")),
        },
        Command::Run { fund, on, json } => {
            let (_, report) = read(&fund, on)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print(&report);
            }
        }
        Command::Why { fund, on } => why(&read(&fund, None)?.1, on),
        Command::Compare { one, other } => compare(&read(&one, None)?.1, &read(&other, None)?.1),
        Command::Excel { fund, on, to } => {
            let (text, report) = read(&fund, on)?;
            let to = to.unwrap_or_else(|| fund.with_extension("xlsx"));
            fs::write(&to, excel::workbook(&report, &text)?)
                .with_context(|| format!("can't write {}", to.display()))?;
            println!("Wrote {}", to.display());
        }
    }
    Ok(())
}

fn read_contract(files: &[PathBuf], model: &model::Model) -> Result<()> {
    let name = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let open = |path: &PathBuf| -> Result<(String, Vec<String>)> {
        let data = fs::read(path)?;
        let pages = if data.starts_with(b"%PDF") {
            pdf::pages(&data)?
        } else {
            // A form feed starts a new page.
            String::from_utf8(data)?.split('\u{c}').map(String::from).collect()
        };
        Ok((name(path), pages))
    };
    let files: Vec<_> = files
        .iter()
        .map(|path| open(path).with_context(|| format!("can't read {}", path.display())))
        .collect::<Result<_>>()?;
    let contract = Contract::new(&files)?;
    let count = contract.forms().len();
    eprintln!("Reading an agreement and {} side letters, with {count} requests", contract.letters());
    let mut done = 0;
    let answers = contract::read(&contract, |form| {
        done += 1;
        eprintln!("{done} of {count}: {}", form.name);
        model.ask(form)
    })?;
    let source = files.iter().map(|file| file.0.as_str()).collect::<Vec<_>>().join(", ");
    let draft = draft(&contract, &source, &answers);
    print!("{}", draft.text);
    for open in &draft.open {
        eprintln!("- {open}");
    }
    if let Err(error) = parse(&draft.text) {
        eprintln!("The fund doesn't run yet: {error}");
    }
    Ok(())
}

fn read(path: &PathBuf, on: Option<Date>) -> Result<(String, Report)> {
    let text = fs::read_to_string(path).with_context(|| format!("can't read {}", path.display()))?;
    let report =
        parse(&text).and_then(|fund| report(&fund, on)).with_context(|| path.display().to_string())?;
    Ok((text, report))
}

fn print(r: &Report) {
    println!("{} on {}, in {} million\n", r.name, r.date, r.currency);
    let line = |label: &str, value: String| println!("{label:<48}{value:>12}");
    line("Invested in companies", millions(r.portfolio.cost));
    line("Received from companies", millions(r.portfolio.received));
    line("Value of what is left", millions(r.portfolio.value));
    line("Before fees and carried interest, a year", percent(r.portfolio.irr));
    println!();
    line("Fees", millions(r.manager.fees));
    line("Carried interest paid", millions(r.manager.carry_paid));
    line("Carried interest if everything were sold today", millions(r.manager.carry_earned));
    println!();
    println!(
        "{:<32}{:>10}{:>10}{:>10}{:>8}{:>7}{:>7}",
        "Investors", "Paid in", "Received", "Value", "IRR", "TVPI", "DPI"
    );
    for side in &r.investors {
        let m = side.measures;
        println!(
            "{:<32}{:>10}{:>10}{:>10}{:>8}{:>7}{:>7}",
            side.name,
            millions(side.paid_in),
            millions(side.received),
            millions(side.value),
            percent(m.irr),
            times(m.tvpi),
            times(m.dpi)
        );
    }
    println!();
    for side in &r.investors {
        if let Some(gained) = side.own_terms {
            println!(
                "With the terms of the others, {} would have {} {}.",
                side.name,
                millions(gained.abs()),
                if gained < 0 { "more" } else { "less" }
            );
        }
    }
    if let Some(without) = r.without_credit_line {
        println!(
            "The credit line changes the IRR of investors who pay fees from {} to {}.",
            percent(without.irr),
            percent(r.fee_payers.measures.irr)
        );
    }
    if let Some(index) = r.index {
        println!(
            "Compared with the index: {} of the money (KS-PME), {} more a year (Direct Alpha).",
            times(Some(index.ks_pme)),
            percent(index.direct_alpha)
        );
    }
}

fn why(r: &Report, on: Option<Date>) {
    println!("In {} million. The number before each line is its place in the file.", r.currency);
    for payment in r.payments.iter().filter(|payment| on.is_none_or(|on| on == payment.date)) {
        println!("\n{} {} from {}", payment.date, millions(payment.amount), payment.company);
        println!("{:<70}{:>12}{:>12}", "", "Investors", "Manager");
        if payment.free != 0 {
            println!(
                "     {:<65}{:>12}{:>12}",
                "investors without carried interest",
                millions(payment.free),
                ""
            );
        }
        for (tier, step) in r.tiers.iter().zip(&payment.steps) {
            let (investors, manager) = (millions(step.investors), millions(step.manager));
            println!("{:>4} {:<65}{investors:>12}{manager:>12}", tier.line, tier.label());
        }
    }
}

fn compare(one: &Report, other: &Report) {
    println!("In {} million\n", one.currency);
    println!("{:<48}{:>12}{:>12}{:>12}", "", "First", "Second", "Difference");
    let amount = |label: &str, f: fn(&Report) -> Cents| {
        let (a, b) = (f(one), f(other));
        println!("{label:<48}{:>12}{:>12}{:>12}", millions(a), millions(b), millions(b - a));
    };
    amount("Fees", |r| r.manager.fees);
    amount("Carried interest paid", |r| r.manager.carry_paid);
    amount("Carried interest if everything were sold today", |r| r.manager.carry_earned);
    amount("Investors: paid in", |r| r.investors.iter().map(|i| i.paid_in).sum());
    amount("Investors: received", |r| r.investors.iter().map(|i| i.received).sum());
    amount("Investors: value", |r| r.investors.iter().map(|i| i.value).sum());
    let (a, b) = (one.fee_payers.measures.irr, other.fee_payers.measures.irr);
    let [a, b, difference] = [a, b, a.zip(b).map(|(a, b)| b - a)]
        .map(|rate| rate.map_or("-".into(), |rate| format!("{:.2}%", rate * 100.0)));
    println!("{:<48}{a:>12}{b:>12}{difference:>12}", "Investors: IRR");
}

fn millions(cents: Cents) -> String {
    let tenths = (cents as f64 / 1e7).round() as i64;
    let digits = (tenths.abs() / 10).to_string();
    let groups: Vec<_> =
        digits.as_bytes().rchunks(3).rev().map(|group| String::from_utf8_lossy(group)).collect();
    format!("{}{}.{}", if tenths < 0 { "-" } else { "" }, groups.join(","), tenths.abs() % 10)
}

fn percent(value: Option<f64>) -> String {
    value.map_or("-".into(), |value| format!("{:.1}%", value * 100.0))
}

fn times(value: Option<f64>) -> String {
    value.map_or("-".into(), |value| format!("{value:.2}x"))
}
