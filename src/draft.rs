//! Writes a fund file from what a model found in a contract. Each sentence stands under the words that it comes from. An
//! answer counts only if these words are in the contract and hold its numbers.

use crate::{
    contract::{self, Answer, Answers, Contract, Quote},
    numbers,
};
use jiff::{ToSpan, civil::Date};
use regex::Regex;
use rust_decimal::{Decimal, dec};
use std::{
    fmt::{self, Display, Formatter},
    sync::LazyLock,
};

const HUNDRED: Decimal = dec!(100);
static PER_YEAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)per annum|annual|a year|compound|preferred return").expect("valid"));
static SIMPLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bsimple\b|\b(not|non|without).{0,3}compound").expect("valid"));

pub struct Draft {
    /// The fund file.
    pub text: String,
    /// What was not found or can't be used.
    pub open: Vec<String>,
}

/// A value that can be used, or the reason why not.
type Reading<T> = Result<T, String>;

#[derive(Clone, Copy, PartialEq)]
struct Rate {
    percent: Decimal,
    base: &'static str,
}

#[derive(Clone, Copy, PartialEq)]
enum Until {
    Returned,
    Earn { percent: Decimal, simple: bool },
    ManagerHas(Decimal),
    Multiple(Decimal),
    Nothing,
}

#[derive(Clone, PartialEq)]
struct Step {
    /// The part of the manager, as a percentage. Investors get the rest.
    manager: Decimal,
    until: Until,
    quotes: Vec<Quote>,
}

pub fn draft(contract: &Contract, source: &str, answers: &[Answers]) -> Draft {
    let mut draft = Draft { text: String::new(), open: Vec::new() };
    let (agreement, letters) = answers.split_first().expect("there is always an agreement");
    draft.line(&format!(
        "# The terms of {source}, read by a language model. The words of the contract stand above each"
    ));
    draft.line("# sentence. The contract decides, so compare them before you use this file.");
    for form in answers.iter().flat_map(|answers| &answers.unread) {
        draft.note(&format!("The model gave no form for \"{form}\", so these terms are missing"));
    }
    let quoted = |answer: &&Answer| answer.quote.place.is_some();
    let name = |answers: &Answers, key| {
        answers.single.get(key).filter(quoted).map(|name: &Answer| name.value.replace(['"', '\n'], ""))
    };
    let currency = contract.currency().unwrap_or("EUR");
    draft.line(&format!("fund \"{}\" in {currency}", name(agreement, "name").unwrap_or("Fund".into())));

    let steps = draft.steps(agreement);
    draft.line("\ninvestors");
    let mut total = Decimal::ZERO;
    let mut own_waterfalls = Vec::new();
    for (i, letter) in letters.iter().enumerate() {
        let name = name(letter, "investor").unwrap_or(format!("Investor of side letter {}", i + 1));
        let (commitment, sentence, own) = draft.investor(&name, letter, agreement, &steps);
        total += commitment;
        draft.line(&sentence);
        own_waterfalls.extend(own.map(|own| (name, own)));
    }
    let rest = if total.is_zero() { dec!(1_000_000_000) } else { total };
    total += rest;
    let others = if letters.is_empty() { "Investors" } else { "Other investors" };
    draft.line(&format!("  \"{others}\" {} # made up", money(rest)));

    let first_closing = draft.terms(agreement);

    let basis = agreement.single.get("basis").map(|answer| {
        read(answer, |value, _| match value {
            _ if value.contains("deal") => Ok("each deal"),
            _ if value.contains("fund") => Ok("the whole fund"),
            _ => Err("it is not one of the two kinds of waterfall".into()),
        })
    });
    draft.line("");
    if let Some(answer) = agreement.single.get("basis") {
        draft.quote(&answer.quote);
    }
    let basis = basis.unwrap_or(Err("the contract doesn't say it, or it was not found".into()));
    if let Err(reason) = &basis {
        draft.note(&format!("Which contributions come back first is an assumption: {reason}"));
    }
    draft.line(&format!("waterfall for {}", basis.unwrap_or("the whole fund # assumed")));
    draft.waterfall(&steps);
    for (name, steps) in own_waterfalls {
        draft.line(&format!("\nwaterfall for \"{name}\""));
        draft.waterfall(&steps);
    }

    let day = |years: i32| first_closing.checked_add(years.years().months(3)).unwrap_or(first_closing);
    let price = (total * dec!(0.4)).round();
    draft.line(
        "\nevents\n  # Made up, to try the terms: one company, sold after five years for twice its price.",
    );
    draft.line(&format!("  {} buy \"Company\" for {}", day(0), money(price)));
    draft.line(&format!("  {} sell \"Company\" for {}", day(5), money(price * dec!(2))));
    draft
}

impl Draft {
    fn line(&mut self, line: &str) {
        self.text += line;
        self.text.push('\n');
    }

    /// Writes the words of the contract above a sentence.
    fn quote(&mut self, quote: &Quote) {
        let mut words = quote.words.clone();
        if let Some((end, _)) = words.char_indices().nth(300) {
            words.truncate(end);
            words += " …";
        }
        match &quote.place {
            Some(place) => self.line(&format!("  # \"{words}\" ({place})")),
            None => self.line(&format!("  # \"{words}\" (not in the contract)")),
        }
    }

    fn note(&mut self, note: &str) {
        self.line(&format!("  # {note}"));
        self.open.push(note.into());
    }

    /// Writes a sentence under the words that show it, or why there is none.
    fn sentence(
        &mut self,
        answers: &[Option<&Answer>],
        what: &str,
        example: &str,
        sentence: Option<Reading<String>>,
    ) {
        let mut quotes: Vec<&Quote> = Vec::new();
        for answer in answers.iter().flatten() {
            if !quotes.contains(&&answer.quote) {
                quotes.push(&answer.quote);
            }
        }
        for quote in quotes {
            self.quote(quote);
        }
        match sentence {
            Some(Ok(sentence)) => self.line(&format!("  {sentence}")),
            Some(Err(reason)) => {
                self.note(&format!("{what}: not used, because {reason}. A sentence would be: {example}"))
            }
            None => self.note(&format!("{what}: not found. A sentence would be: {example}")),
        }
    }

    /// Writes all terms, and gives back the first closing.
    fn terms(&mut self, agreement: &Answers) -> Date {
        let get = |key| agreement.single.get(key);
        self.line("\nterms");
        let closing = get("first_closing").map(|answer| read(answer, day));
        let day = closing.clone().and_then(Result::ok);
        let example = "first closing 2025-01-01";
        self.sentence(
            &[get("first_closing")],
            "First closing",
            example,
            closing.map(|day| Ok(format!("first closing {}", day?))),
        );
        if day.is_none() {
            self.line(&format!("  {example} # made up"));
        }

        let period = get("investment_period");
        let sentence = period.map(|answer| read(answer, investment_period));
        self.sentence(&[period], "Investment period", "investment period 5 years", sentence);
        if period.is_some_and(|answer| answer.value.to_lowercase().contains("final")) {
            self.note("The contract counts the investment period from the final closing, and carry from the first one");
        }

        let (fee, after, every) = (get("fee"), get("fee_after"), get("fee_period"));
        let sentence = fee.map(|fee| {
            let rates = rates(fee, after, None)?;
            let months = every.ok_or("it was not found how often the fee is paid")?;
            Ok(format!("fee {rates}, every {}", read(months, months_between)?))
        });
        let example = "fee 2% of commitments, then 1.5% of invested capital, every 3 months";
        self.sentence(&[fee, after, every], "Management fee", example, sentence);
        if fee.is_some() && after.is_none() {
            self.note("The fee after the investment period was not found, so the first one stays");
        }

        type Term = (&'static str, &'static str, &'static str, fn(Decimal, &str) -> Reading<String>);
        let terms: [Term; 3] = [
            ("offset", "Offset of fees from companies", "offset 100% of fee income", |part, words| {
                if !words.to_lowercase().contains("fee") {
                    return Err("its words are not about fees".into());
                }
                Ok(format!("offset {part}% of fee income"))
            }),
            ("later_investors", "Interest of later investors", "later investors pay 8% a year", |rate, _| {
                Ok(format!("later investors pay {rate}% a year"))
            }),
            (
                "reuse",
                "Use of returned money",
                "reuse returned cost, up to 120% of commitments",
                |part, _| {
                    if part < HUNDRED {
                        return Err("the limit is below the commitments".into());
                    }
                    Ok(format!("reuse returned cost, up to {part}% of commitments"))
                },
            ),
        ];
        for (key, what, example, sentence) in terms {
            let percent = |value: &str, words: &str| match key {
                // "The fee is reduced by the transaction fees" is all of them.
                "offset" if [value, words].iter().all(|text| numbers::percent(text).is_none()) => Ok(HUNDRED),
                _ => fixed_percent(value, words),
            };
            let found =
                get(key).map(|answer| read(answer, |value, words| sentence(percent(value, words)?, words)));
            self.sentence(&[get(key)], what, example, found);
        }

        if let Some((borrowing, days)) =
            get("borrowing").and_then(|answer| Some((answer, read(answer, days).ok()?)))
        {
            self.quote(&borrowing.quote);
            self.note(&format!(
                "Credit line: a contract has no interest rate. With one, the sentence would be: \
                 credit line 100m at 5% a year, repaid after {days} days"
            ));
        }

        let (clawback, tax) = (get("clawback"), get("clawback_tax"));
        let sentence = clawback.map(|answer| {
            read(answer, |value, _| match value {
                _ if value.starts_with("yes") => Ok(()),
                _ => Err("the contract has none".into()),
            })?;
            Ok(match tax.map(|tax| read(tax, fixed_percent)) {
                Some(Ok(rate)) => format!("clawback, after {rate}% tax"),
                _ => "clawback".into(),
            })
        });
        let no_rate = tax.is_some_and(|tax| read(tax, fixed_percent).is_err());
        self.sentence(&[clawback, tax], "Clawback", "clawback, after 30% tax", sentence);
        if clawback.is_some() && no_rate {
            self.note("The contract limits the clawback because of tax, and the tax rate was not found. With one, the sentence would be: clawback, after 30% tax");
        }
        day.unwrap_or(Date::constant(2025, 1, 1))
    }

    /// The steps of the agreement. Those that can't be used are left out, with a note.
    fn steps(&mut self, agreement: &Answers) -> Vec<Reading<Step>> {
        let hurdle = agreement.single.get("hurdle");
        let mut steps: Vec<Reading<Step>> = Vec::new();
        let last = agreement.steps.last().and_then(|step| part(&step.manager));
        for step in &agreement.steps {
            let step = read_step(step, hurdle, last);
            // Contracts for each deal return purchases, fees and losses in steps of their own.
            let same = |last: &Step, step: &Step| {
                last.until == Until::Returned && step.until == Until::Returned && last.manager == step.manager
            };
            if let (Some(Ok(last)), Ok(step)) = (steps.last_mut(), &step)
                && same(last, step)
            {
                last.quotes.extend(step.quotes.clone());
            } else {
                steps.push(step);
            }
        }
        steps
    }

    fn waterfall(&mut self, steps: &[Reading<Step>]) {
        for step in steps {
            match step {
                Ok(step) => {
                    for quote in &step.quotes {
                        self.quote(quote);
                    }
                    self.line(&format!("  {step}"));
                    let silent = |quote: &Quote| !quote.words.to_lowercase().contains("compound");
                    if matches!(step.until, Until::Earn { simple: false, .. })
                        && !step.quotes.is_empty()
                        && step.quotes.iter().all(silent)
                    {
                        self.note("These words don't say that the hurdle is compounded each year, so it is an assumption");
                    }
                }
                Err(reason) => self.note(&format!("A line of the waterfall is missing, because {reason}")),
            }
        }
        if steps.is_empty() {
            self.note("The lines of the waterfall were not found. The last one would be: 80% to investors, 20% to the manager");
        }
    }

    /// An investor with a side letter: the commitment, the sentence, and an own waterfall.
    fn investor(
        &mut self,
        name: &str,
        letter: &Answers,
        agreement: &Answers,
        steps: &[Reading<Step>],
    ) -> (Decimal, String, Option<Vec<Reading<Step>>>) {
        let get = |key| letter.single.get(key);
        let mut sentence = format!("  \"{name}\"");
        let commitment = get("commitment").map(|answer| read(answer, amount));
        if let Some(answer) = get("commitment") {
            self.quote(&answer.quote);
        }
        let commitment = match commitment {
            Some(Ok(commitment)) => commitment,
            Some(Err(reason)) => {
                self.note(&format!("The commitment of {name} is made up, because {reason}"));
                dec!(100_000_000)
            }
            None => {
                self.note(&format!("The commitment of {name} was not found, so it is made up"));
                dec!(100_000_000)
            }
        };
        sentence += &format!(" {}", money(commitment));

        let nothing = |key, words: &str| {
            get(key).is_some_and(|answer| {
                answer.quote.place.is_some() && answer.value.to_lowercase().contains(words)
            })
        };
        for key in ["fee", "fee_after", "carry", "catch_up"] {
            if let Some(answer) = get(key) {
                self.quote(&answer.quote);
            }
        }
        if nothing("fee", "no fee") {
            sentence += ", no fee";
        } else if let Some(fee) = get("fee") {
            let fund = agreement.single.get("fee");
            match rates(fee, get("fee_after").or(agreement.single.get("fee_after")), fund) {
                Ok(rates) => sentence += &format!(", fee {rates}"),
                Err(reason) => self.note(&format!("The own fee of {name} is not used, because {reason}")),
            }
        }

        if nothing("carry", "no carr") {
            return (commitment, sentence + ", no carry", None);
        }
        let carry = get("carry").map(|answer| (read(answer, fixed_percent), answer));
        let carry = match carry {
            Some((Ok(percent), answer)) => Some((percent, answer)),
            Some((Err(reason), _)) => {
                self.note(&format!("The own carried interest of {name} is not used, because {reason}"));
                None
            }
            None => None,
        };
        let without_catch_up = nothing("catch_up", "no catch");
        if carry.is_none() && !without_catch_up {
            return (commitment, sentence, None);
        }
        let mut own = steps.to_vec();
        if without_catch_up {
            own.retain(|step| !matches!(step, Ok(Step { until: Until::ManagerHas(_), .. })));
        }
        for step in own.iter_mut().flatten() {
            let mut changed = carry.map(|(_, answer)| answer.quote.clone());
            match (step.until, carry) {
                (Until::Nothing, Some((percent, _))) => step.manager = percent,
                (Until::ManagerHas(_), Some((percent, _))) => step.until = Until::ManagerHas(percent),
                _ => changed = None,
            }
            // The other lines stay as in the agreement, and their words stand there.
            step.quotes = changed.into_iter().collect();
        }
        (commitment, sentence, Some(own))
    }
}

impl Display for Rate {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "{}% of {}", self.percent, self.base)
    }
}

impl Display for Step {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        let investors = HUNDRED - self.manager;
        let sides = [(investors, "investors"), (self.manager, "the manager")];
        let sides: Vec<_> = sides
            .iter()
            .filter(|(percent, _)| !percent.is_zero())
            .map(|(percent, side)| format!("{}% to {side}", percent.normalize()))
            .collect();
        f.write_str(&sides.join(", "))?;
        match self.until {
            Until::Returned => f.write_str(" until contributions are returned"),
            Until::Earn { percent, simple } => {
                write!(f, " until investors earn {percent}% a year{}", if simple { ", simple" } else { "" })
            }
            Until::ManagerHas(percent) => write!(f, " until the manager has {percent}% of the profit"),
            Until::Multiple(multiple) => write!(f, " until investors have {multiple}x"),
            Until::Nothing => Ok(()),
        }
    }
}

/// Reads the value of an answer, if its words are in the contract.
fn read<T>(answer: &Answer, value: impl Fn(&str, &str) -> Reading<T>) -> Reading<T> {
    if answer.quote.place.is_none() {
        return Err(format!("the words for \"{}\" are not in the contract", answer.value));
    }
    value(&answer.value.to_lowercase(), &answer.quote.words)
}

/// Checks that the words of the contract have this number.
fn shown(number: Decimal, words: &str) -> Reading<Decimal> {
    static ALL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(all|entire|whole)\b").expect("valid"));
    if numbers::numbers(words).contains(&number) || number == HUNDRED && ALL.is_match(words) {
        Ok(number.normalize())
    } else {
        Err(format!("its words don't have the number {}", number.normalize()))
    }
}

fn fixed_percent(value: &str, words: &str) -> Reading<Decimal> {
    const MOVING: [&str; 7] = ["prime", "libor", "sofr", "euribor", "stibor", "base rate", "reference rate"];
    if let Some(name) = MOVING.iter().find(|name| value.contains(*name)) {
        return Err(format!("a rate that follows {name} has no sentence"));
    }
    shown(numbers::percent(value).ok_or(format!("\"{value}\" has no percentage"))?, words)
}

fn amount(value: &str, words: &str) -> Reading<Decimal> {
    let amount = numbers::amount(value).filter(|amount| *amount > Decimal::ZERO);
    let amount = amount.ok_or(format!("\"{value}\" is not an amount"))?;
    let digits = numbers::number(value).unwrap_or(amount);
    shown(digits, words).or_else(|_| shown(amount, words)).map(|_| amount)
}

fn whole(value: &str, words: &str) -> Reading<Decimal> {
    shown(numbers::number(value).ok_or(format!("\"{value}\" has no number"))?, words)
}

fn days(value: &str, words: &str) -> Reading<Decimal> {
    let unit = match value {
        _ if value.contains("month") => 30,
        _ if value.contains("year") => 365,
        _ => 1,
    };
    Ok(whole(value, words)? * Decimal::from(unit))
}

/// The last day, because a period can be given with its first and its last one.
fn day(value: &str, words: &str) -> Reading<Date> {
    let day = numbers::dates(value).pop().ok_or(format!("\"{value}\" is not a date"))?;
    shown(day.day().into(), words)?;
    shown(day.year().into(), words)?;
    Ok(day)
}

fn investment_period(value: &str, words: &str) -> Reading<String> {
    if let Ok(day) = day(value, words) {
        return Ok(format!("investment period until {day}"));
    }
    // "The fifth anniversary of the first closing" has two numbers.
    let mut years = whole(&value.replace("first", ""), words)?;
    if value.contains("month") {
        years /= dec!(12);
    }
    if !years.is_integer() {
        return Err(format!("\"{value}\" is not a number of whole years"));
    }
    if !value.contains("year") && !value.contains("anniversary") {
        return Err(format!("\"{value}\" is not a number of years"));
    }
    Ok(format!("investment period {years} years"))
}

fn months_between(value: &str, words: &str) -> Reading<String> {
    let words = words.to_lowercase();
    let known: [(u8, &[&str]); 4] = [
        (3, &["quarter", "three month", "3 month"]),
        (6, &["semi", "half", "six month", "6 month", "twice"]),
        (1, &["monthly", "each month", "every month", "1 month"]),
        (12, &["annual", "year", "twelve month", "12 month"]),
    ];
    let matching = known.iter().find(|(_, names)| names.iter().any(|name| value.contains(name)));
    let (months, names) = matching.ok_or(format!("\"{value}\" is not a number of months"))?;
    let digits = numbers::numbers(&words).contains(&Decimal::from(*months));
    if !digits && !names.iter().any(|name| words.contains(name)) {
        return Err(format!("its words don't say \"{value}\""));
    }
    Ok(if *months == 1 { "1 month".into() } else { format!("{months} months") })
}

/// A rate and its base. A side letter often gives only the rate, and the base is that of the fund.
fn rate(answer: &Answer, fund: Option<Rate>) -> Reading<Rate> {
    read(answer, |value, words| {
        let percent = fixed_percent(value, words)?;
        if percent < dec!(0.5) {
            return Err(format!("{percent}% is little for a year, so it can be the rate for a quarter"));
        }
        // "Commitments that have been invested" are invested capital.
        let base = if value.contains("commit") && !value.contains("invested") {
            "commitments"
        } else if ["invested", "cost", "contribut", "drawn", "acquisition"]
            .iter()
            .any(|word| value.contains(word))
        {
            "invested capital"
        } else if let Some(fund) = fund.filter(|_| !value.contains(" of ")) {
            fund.base
        } else {
            return Err(format!("\"{value}\" is not a part of commitments or of invested capital"));
        };
        Ok(Rate { percent, base })
    })
}

fn rates(fee: &Answer, after: Option<&Answer>, fund: Option<&Answer>) -> Reading<String> {
    let investing = rate(fee, fund.and_then(|fund| rate(fund, None).ok()))?;
    let after = after.filter(|after| !after.value.to_lowercase().contains("same"));
    let after = after.map(|after| rate(after, None)).transpose()?.unwrap_or(investing);
    Ok(if after == investing { investing.to_string() } else { format!("{investing}, then {after}") })
}

/// The part of a payment that one side gets.
fn part(text: &str) -> Option<Decimal> {
    numbers::percent(text).or_else(|| numbers::number(text))
}

/// `last` is the share of the manager in the last line of the waterfall.
fn read_step(step: &contract::Step, hurdle: Option<&Answer>, last: Option<Decimal>) -> Reading<Step> {
    let words = &step.quote.words;
    let answer = Answer { value: step.until.clone(), quote: step.quote.clone() };
    let manager = match (part(&step.investors), part(&step.manager)) {
        (Some(investors), Some(manager)) if investors + manager == HUNDRED => manager,
        // "To the manager until it has 25% of ..." is all of the payment.
        (Some(investors), Some(_)) if investors.is_zero() => HUNDRED,
        (Some(_), Some(manager)) if manager.is_zero() => manager,
        (Some(investors), None) if investors <= HUNDRED => HUNDRED - investors,
        (None, Some(manager)) if manager <= HUNDRED => manager,
        _ => {
            return Err(format!(
                "\"{}\" and \"{}\" are not the parts of a payment",
                step.investors, step.manager
            ));
        }
    };
    let mut quotes = vec![step.quote.clone()];
    // Some contracts return contributions and the hurdle in one step, or the hurdle first.
    let with_hurdle = |words: &str| {
        let percent = hurdle.and_then(|hurdle| read(hurdle, fixed_percent).ok());
        percent.is_some_and(|percent| PER_YEAR.is_match(words) && shown(percent, words).is_ok())
    };
    let until = read(&answer, |value, words| {
        // "First, to the investor until ..." has no number.
        if !manager.is_zero() && manager != HUNDRED {
            shown(manager, words).or_else(|_| shown(HUNDRED - manager, words))?;
        }
        let has = |names: &[&str]| names.iter().any(|name| value.contains(name));
        if has(&["no limit", "none"]) || value.is_empty() {
            if manager.is_zero() {
                return Err(
                    "the last line has no part for the manager, so the profit is divided elsewhere".into()
                );
            }
            Ok(Until::Nothing)
        } else if has(&["manager", "catch", "profit"]) {
            // 25% of the preferred return is 20% of the profit until then. Contracts say either, and models mix them up. A
            // catch-up nearly always ends at the share that the manager has in the last line, so that one wins.
            let of_both =
                |percent: Decimal| (percent / (HUNDRED + percent) * HUNDRED).round_dp(2).normalize();
            let share = last.filter(|last| {
                numbers::numbers(words).iter().any(|number| number == last || of_both(*number) == *last)
            });
            if let Some(share) = share {
                return Ok(Until::ManagerHas(share.normalize()));
            }
            let percent = fixed_percent(value, words)?;
            Ok(Until::ManagerHas(if value.contains("preferred") { of_both(percent) } else { percent }))
        } else if has(&["preferred", "hurdle"]) || manager.is_zero() && with_hurdle(words) {
            let hurdle = hurdle.ok_or("the rate of the preferred return was not found")?;
            let percent = read(hurdle, fixed_percent)?;
            Ok(Until::Earn { percent, simple: SIMPLE.is_match(&hurdle.quote.words) })
        } else if has(&["investors have"]) {
            Ok(Until::Multiple(whole(value, words)?))
        } else if has(&["contribution", "returned"]) {
            Ok(Until::Returned)
        } else {
            Err(format!("\"{value}\" is not a target"))
        }
    })?;
    if let (Until::Earn { .. }, Some(hurdle)) = (until, hurdle)
        && hurdle.quote.words != *words
    {
        quotes.push(hurdle.quote.clone());
    }
    Ok(Step { manager: manager.normalize(), until, quotes })
}

/// An amount as in a fund file, such as `2_400m`.
fn money(amount: Decimal) -> String {
    let million = dec!(1_000_000);
    let (number, unit) =
        if (amount % million).is_zero() { (amount / million, "m") } else { (amount.round(), "") };
    let digits = number.normalize().to_string();
    let groups: Vec<_> =
        digits.as_bytes().rchunks(3).rev().map(|group| String::from_utf8_lossy(group)).collect();
    groups.join("_") + unit
}
