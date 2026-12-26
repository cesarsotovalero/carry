//! Reads a fund file. Every line is one sentence, and every mistake is reported with its line.

use crate::{fund::*, money::Cents};
use anyhow::{Context, Result, anyhow, bail, ensure};
use jiff::{ToSpan, civil::Date};
use rust_decimal::{Decimal, dec, prelude::ToPrimitive};

/// 10 trillion, in cents. Keeps every calculation inside the 28 digits of a decimal.
const LARGEST: Decimal = dec!(1_000_000_000_000_000);

pub fn parse(text: &str) -> Result<Fund> {
    let mut reader = Reader::default();
    for (number, line) in (1..).zip(text.lines()) {
        reader.line(line, number).map_err(|error| anyhow!("line {number}: {error}"))?;
    }
    reader.finish()
}

#[derive(Default, PartialEq)]
enum Section {
    #[default]
    Start,
    Investors,
    Terms,
    Waterfall,
    Events,
}

struct Joining {
    investor: Investor,
    joins: Option<Date>,
}

#[derive(Default)]
struct Reader {
    section: Section,
    name: Option<(String, String)>,
    investors: Vec<Joining>,
    first_closing: Option<Date>,
    investment_period: Option<Period>,
    fee: Option<Fee>,
    offset: Option<Decimal>,
    late_rate: Option<Decimal>,
    reuse: Option<Decimal>,
    credit_line: Option<CreditLine>,
    clawback: Option<Decimal>,
    basis: Option<Basis>,
    waterfalls: Vec<Division>,
    deals: Vec<String>,
    events: Vec<Event>,
}

enum Period {
    Years(i32),
    Until(Date),
}

impl Reader {
    fn line(&mut self, line: &str, number: usize) -> Result<()> {
        let mut words = Words::new(line)?;
        if !words.done() {
            self.sentence(&mut words, number)?;
        }
        words.end()
    }

    fn sentence(&mut self, w: &mut Words, line: usize) -> Result<()> {
        if w.try_words("fund") {
            let name = w.quoted("the name of the fund")?;
            w.words("in")?;
            once(&mut self.name, (name, w.word("a currency such as SEK")?.to_uppercase()), "fund")?;
        } else if w.is_only("investors") {
            self.section = Section::Investors;
        } else if w.is_only("terms") {
            self.section = Section::Terms;
        } else if w.is_only("events") {
            self.section = Section::Events;
        } else if w.try_words("waterfall for") {
            let mut only_for = Vec::new();
            if w.next_is_quoted() {
                only_for.push(w.quoted("the name of an investor")?);
                while w.try_comma() {
                    only_for.push(w.quoted("the name of an investor")?);
                }
            } else {
                let basis = if w.try_words("the whole fund") {
                    Basis::WholeFund
                } else if w.try_words("each deal") {
                    Basis::EachDeal
                } else {
                    bail!(
                        "expected \"the whole fund\", \"each deal\" or the name of an investor, found {}",
                        w.next_text()
                    );
                };
                once(&mut self.basis, basis, "waterfall")?;
            }
            self.waterfalls.push(Division { line, only_for, tiers: Vec::new() });
            self.section = Section::Waterfall;
        } else {
            match self.section {
                Section::Start => {
                    bail!("expected fund, investors, terms, waterfall or events, found {}", w.next_text())
                }
                Section::Investors => self.investor(w)?,
                Section::Terms => self.term(w)?,
                Section::Waterfall => self.tier(w, line)?,
                Section::Events => self.event(w, line)?,
            }
        }
        Ok(())
    }

    fn investor(&mut self, w: &mut Words) -> Result<()> {
        let name = w.quoted("the name of an investor")?;
        ensure!(self.investors.len() < 200, "a fund has at most 200 investors here");
        ensure!(self.investors.iter().all(|i| i.investor.name != name), "{name:?} is here twice");
        let commitment = w.amount()?;
        ensure!(commitment > 0, "a commitment is more than zero");
        let mut joining = Joining {
            investor: Investor {
                name,
                commitment,
                joins: Date::MIN,
                pays_fee: true,
                pays_carry: true,
                own_fee: None,
                waterfall: 0,
            },
            joins: None,
        };
        while w.try_comma() {
            if w.try_words("joins") {
                joining.joins = Some(w.date()?);
            } else if w.try_words("no fee") {
                joining.investor.pays_fee = false;
            } else if w.try_words("no carry") {
                joining.investor.pays_carry = false;
            } else if w.try_words("fee") {
                joining.investor.own_fee = Some(w.rates()?);
            } else {
                bail!(
                    "expected \"joins\" and a date, \"fee\" and a rate, \"no fee\" or \"no carry\", found {}",
                    w.next_text()
                );
            }
        }
        self.investors.push(joining);
        Ok(())
    }

    fn term(&mut self, w: &mut Words) -> Result<()> {
        if w.try_words("first closing") {
            once(&mut self.first_closing, w.date()?, "first closing")
        } else if w.try_words("investment period") {
            let period = if w.try_words("until") {
                Period::Until(w.date()?)
            } else {
                let years = w.whole("a number of years", 1..=15)?;
                w.either("years", "year")?;
                Period::Years(years)
            };
            once(&mut self.investment_period, period, "investment period")
        } else if w.try_words("fee") {
            let rates = w.rates()?;
            w.comma()?;
            w.words("every")?;
            let months = w.whole("a number of months", 1..=12)?;
            w.either("months", "month")?;
            once(&mut self.fee, Fee { rates, months }, "fee")
        } else if w.try_words("offset") {
            let part = w.percent(dec!(1))?;
            w.words("of fee income")?;
            once(&mut self.offset, part, "offset")
        } else if w.try_words("later investors pay") {
            let rate = w.percent(dec!(0.5))?;
            w.words("a year")?;
            once(&mut self.late_rate, rate, "later investors")
        } else if w.try_words("reuse returned cost") {
            w.comma()?;
            w.words("up to")?;
            let part = w.percent(dec!(10))?;
            w.words("of commitments")?;
            ensure!(part >= Decimal::ONE, "the limit is at least 100% of the commitments");
            once(&mut self.reuse, part, "reuse")
        } else if w.try_words("credit line") {
            let limit = w.amount()?;
            w.words("at")?;
            let rate = w.percent(dec!(0.5))?;
            w.words("a year")?;
            w.comma()?;
            w.words("repaid after")?;
            let days = w.whole("a number of days", 1..=1000)?;
            w.either("days", "day")?;
            let hurdle_from_draw = w.try_comma();
            if hurdle_from_draw {
                w.words("hurdle from the draw")?;
            }
            once(&mut self.credit_line, CreditLine { limit, rate, days, hurdle_from_draw }, "credit line")
        } else if w.try_words("clawback") {
            let mut tax = Decimal::ZERO;
            if w.try_comma() {
                w.words("after")?;
                tax = w.percent(dec!(1))?;
                w.words("tax")?;
            }
            once(&mut self.clawback, tax, "clawback")
        } else {
            bail!(
                "expected first closing, investment period, fee, offset, later investors, reuse, credit line \
                 or clawback, found {}",
                w.next_text()
            )
        }
    }

    fn tier(&mut self, w: &mut Words, line: usize) -> Result<()> {
        let tiers = &mut self.waterfalls.last_mut().context("the waterfall has no title")?.tiers;
        ensure!(
            tiers.last().is_none_or(|last| last.until.is_some()),
            "the line before this one takes everything that is left. End it with \"until\" and a target"
        );
        let text = w.line.to_string();
        let mut shares = [None, None]; // investors, manager
        loop {
            let share = w.percent(dec!(1))?;
            w.words("to")?;
            let who = if w.try_words("investors") {
                0
            } else if w.try_words("the manager") {
                1
            } else {
                bail!("expected \"investors\" or \"the manager\", found {}", w.next_text());
            };
            ensure!(shares[who].is_none(), "the same side is here twice");
            shares[who] = Some(share);
            if !w.try_comma() {
                break;
            }
        }
        let [investors, manager] = shares.map(Option::unwrap_or_default);
        ensure!(
            investors + manager == Decimal::ONE,
            "the parts add up to {}%",
            ((investors + manager) * dec!(100)).normalize()
        );
        let until = if w.try_words("until") { Some(w.target()?) } else { None };
        match until {
            Some(Target::Share(share)) => ensure!(
                manager > share,
                "the manager never reaches {}% of the profit with {}% of each payment",
                (share * dec!(100)).normalize(),
                (manager * dec!(100)).normalize()
            ),
            Some(_) => {
                ensure!(investors > Decimal::ZERO, "investors never get there when they receive nothing")
            }
            None => {}
        }
        tiers.push(Tier { investors, until, line, text });
        Ok(())
    }

    fn event(&mut self, w: &mut Words, line: usize) -> Result<()> {
        let date = w.date()?;
        ensure!(self.events.len() < 2_000, "a fund has at most 2,000 events here");
        if let Some(last) = self.events.last() {
            ensure!(
                last.date <= date,
                "{date} is before the line above it. Keep the events in order of date"
            );
            ensure!(!matches!(last.kind, Kind::End), "the fund has already ended");
        }
        let kind = if w.try_words("buy") {
            let name = w.quoted("the name of a company")?;
            w.words("for")?;
            let deal = self.deals.iter().position(|deal| *deal == name).unwrap_or_else(|| {
                self.deals.push(name);
                self.deals.len() - 1
            });
            Kind::Buy { deal, amount: w.amount()? }
        } else if w.try_words("sell") {
            let part = if w.next_is_quoted() {
                Part::All
            } else {
                let part = if w.next_is_percent() {
                    Part::Fraction(w.percent(dec!(1))?)
                } else {
                    Part::Cost(w.amount()?)
                };
                w.words("of")?;
                part
            };
            let deal = self.deal(w)?;
            w.words("for")?;
            Kind::Sell { deal, part, amount: w.amount()? }
        } else if w.try_words("income") {
            let amount = w.amount()?;
            w.words("from")?;
            Kind::Income { deal: self.deal(w)?, amount }
        } else if w.try_words("value") {
            let deal = self.deal(w)?;
            w.words("at")?;
            Kind::Value { deal, amount: w.amount()? }
        } else if w.try_words("write down") {
            let deal = self.deal(w)?;
            w.words("to")?;
            Kind::WriteDown { deal, to: w.amount()? }
        } else if w.try_words("expense") {
            Kind::Expense(w.amount()?)
        } else if w.try_words("fee income") {
            Kind::FeeIncome(w.amount()?)
        } else if w.try_words("index") {
            let level = w.number("the level of an index")?;
            ensure!(level > Decimal::ZERO, "an index is more than zero");
            Kind::Index(level)
        } else if w.try_words("end") {
            Kind::End
        } else {
            bail!(
                "expected buy, sell, income, value, write down, expense, fee income, index or end, found {}",
                w.next_text()
            )
        };
        self.events.push(Event { date, line, kind });
        Ok(())
    }

    fn deal(&self, w: &mut Words) -> Result<usize> {
        let name = w.quoted("the name of a company")?;
        self.deals
            .iter()
            .position(|deal| *deal == name)
            .with_context(|| format!("the fund has not bought {name:?} before this line"))
    }

    fn finish(self) -> Result<Fund> {
        let (name, currency) = self.name.context("the file has no line such as: fund \"Name\" in SEK")?;
        let first_closing = self.first_closing.context("the terms have no first closing")?;
        ensure!(!self.investors.is_empty(), "the fund has no investors");
        let basis = self.basis.context("the file has no waterfall")?;
        for waterfall in &self.waterfalls {
            let last = waterfall
                .tiers
                .last()
                .with_context(|| format!("line {}: the waterfall has no lines", waterfall.line))?;
            ensure!(
                last.until.is_none(),
                "line {}: the last line of the waterfall takes everything that is left, so it has no \"until\"",
                last.line
            );
        }
        let investment_period_ends = match self.investment_period {
            Some(Period::Until(date)) => date,
            Some(Period::Years(years)) => first_closing.checked_add(years.years())?,
            None => {
                let own = self.investors.iter().filter_map(|joining| joining.investor.own_fee);
                ensure!(
                    own.chain(self.fee.as_ref().map(|fee| fee.rates)).all(|r| r.investing == r.after),
                    "the fee needs a line with the investment period"
                );
                first_closing
            }
        };
        if let Some(event) = self.events.first() {
            ensure!(
                event.date >= first_closing,
                "line {}: {} is before the first closing",
                event.line,
                event.date
            );
        }
        if let Some(event) = self.events.last() {
            let longest = first_closing.checked_add(30.years())?;
            ensure!(event.date <= longest, "line {}: a fund lasts at most 30 years here", event.line);
        }
        let mut investors = Vec::new();
        for Joining { mut investor, joins } in self.investors {
            investor.joins = joins.unwrap_or(first_closing);
            ensure!(investor.joins >= first_closing, "{:?} joins before the first closing", investor.name);
            ensure!(
                investor.own_fee.is_none() || (self.fee.is_some() && investor.pays_fee),
                "{:?} has an own fee, and {}",
                investor.name,
                if investor.pays_fee { "the terms have no fee" } else { "also pays no fee" }
            );
            investor.waterfall = self
                .waterfalls
                .iter()
                .position(|w| w.only_for.is_empty())
                .context("the file has no waterfall")?;
            investors.push(investor);
        }
        for (i, waterfall) in self.waterfalls.iter().enumerate() {
            for name in &waterfall.only_for {
                let line = waterfall.line;
                let investor = investors
                    .iter_mut()
                    .find(|investor| investor.name == *name)
                    .with_context(|| format!("line {line}: the fund has no investor {name:?}"))?;
                ensure!(investor.pays_carry, "line {line}: {name:?} pays no carry");
                ensure!(
                    self.waterfalls[investor.waterfall].only_for.is_empty(),
                    "line {line}: {name:?} has a second waterfall"
                );
                investor.waterfall = i;
            }
        }
        ensure!(
            investors.iter().any(|investor| investor.joins == first_closing),
            "nobody joins at the first closing"
        );
        ensure!(
            investors.iter().map(|i| Decimal::from(i.commitment)).sum::<Decimal>() <= LARGEST,
            "the commitments are too large"
        );
        Ok(Fund {
            name,
            currency,
            investors,
            terms: Terms {
                first_closing,
                investment_period_ends,
                fee: self.fee,
                offset: self.offset.unwrap_or_default(),
                late_rate: self.late_rate.unwrap_or_default(),
                reuse: self.reuse,
                credit_line: self.credit_line,
                clawback: self.clawback,
            },
            basis,
            waterfalls: self.waterfalls,
            deals: self.deals,
            events: self.events,
        })
    }
}

fn once<T>(place: &mut Option<T>, value: T, what: &str) -> Result<()> {
    ensure!(place.is_none(), "the file has a second line about {what}");
    *place = Some(value);
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
enum Word<'a> {
    Quoted(&'a str),
    Comma,
    Plain(&'a str),
}

/// The words of one line, read from left to right.
struct Words<'a> {
    line: &'a str,
    words: Vec<Word<'a>>,
    at: usize,
}

impl<'a> Words<'a> {
    fn new(line: &'a str) -> Result<Self> {
        let mut words = Vec::new();
        let mut rest = line.trim();
        while let Some(first) = rest.chars().next() {
            let taken = match first {
                '#' => break,
                ',' => {
                    words.push(Word::Comma);
                    1
                }
                '"' => {
                    let end = rest[1..].find('"').context("a name has no closing quotation mark")?;
                    words.push(Word::Quoted(rest[1..=end].trim()));
                    end + 2
                }
                _ => {
                    let end = rest.find([' ', '\t', ',', '"', '#']).unwrap_or(rest.len());
                    words.push(Word::Plain(&rest[..end]));
                    end
                }
            };
            rest = rest[taken..].trim_start();
        }
        let line = line.trim();
        Ok(Words { line: &line[..line.len() - rest.len()], words, at: 0 })
    }

    fn next_text(&self) -> String {
        match self.words.get(self.at) {
            Some(Word::Quoted(text) | Word::Plain(text)) => format!("{text:?}"),
            Some(Word::Comma) => "a comma".into(),
            None => "the end of the line".into(),
        }
    }

    fn done(&self) -> bool {
        self.at == self.words.len()
    }

    fn end(&self) -> Result<()> {
        ensure!(self.done(), "expected the end of the line, found {}", self.next_text());
        Ok(())
    }

    fn is_only(&mut self, word: &str) -> bool {
        self.words.len() == 1 && self.try_words(word)
    }

    /// Takes these words if they come next.
    fn try_words(&mut self, words: &str) -> bool {
        let count = words.split(' ').count();
        let same = self.words[self.at..].len() >= count
            && self.words[self.at..]
                .iter()
                .zip(words.split(' '))
                .all(|(word, wanted)| matches!(word, Word::Plain(text) if text.eq_ignore_ascii_case(wanted)));
        if same {
            self.at += count;
        }
        same
    }

    fn words(&mut self, words: &str) -> Result<()> {
        ensure!(self.try_words(words), "expected {words:?}, found {}", self.next_text());
        Ok(())
    }

    fn either(&mut self, many: &str, one: &str) -> Result<()> {
        if self.try_words(one) { Ok(()) } else { self.words(many) }
    }

    fn try_comma(&mut self) -> bool {
        let comma = self.words.get(self.at) == Some(&Word::Comma);
        self.at += usize::from(comma);
        comma
    }

    fn comma(&mut self) -> Result<()> {
        ensure!(self.try_comma(), "expected a comma, found {}", self.next_text());
        Ok(())
    }

    fn word(&mut self, what: &str) -> Result<&'a str> {
        match self.words.get(self.at) {
            Some(Word::Plain(text)) => {
                self.at += 1;
                Ok(text)
            }
            _ => bail!("expected {what}, found {}", self.next_text()),
        }
    }

    fn next_is_quoted(&self) -> bool {
        matches!(self.words.get(self.at), Some(Word::Quoted(_)))
    }

    fn next_is_percent(&self) -> bool {
        matches!(self.words.get(self.at), Some(Word::Plain(text)) if text.ends_with('%'))
    }

    fn quoted(&mut self, what: &str) -> Result<String> {
        match self.words.get(self.at) {
            Some(Word::Quoted(text)) if !text.is_empty() => {
                self.at += 1;
                Ok(text.to_string())
            }
            _ => bail!("expected {what} in quotation marks, found {}", self.next_text()),
        }
    }

    fn date(&mut self) -> Result<Date> {
        let found = self.next_text();
        let error = || anyhow!("expected a date such as 2026-12-31, found {found}");
        let text = self.word("a date such as 2026-12-31")?;
        ensure!(text.len() == 10, error());
        text.parse().map_err(|_| error())
    }

    fn number(&mut self, what: &str) -> Result<Decimal> {
        let found = self.next_text();
        decimal(self.word(what)?).with_context(|| format!("expected {what}, found {found}"))
    }

    /// 120m, 1.5bn, 80k or 1_200_000.50.
    fn amount(&mut self) -> Result<Cents> {
        let found = self.next_text();
        let error = || format!("expected an amount such as 120m, found {found}");
        let text = self.word("an amount such as 120m")?;
        let (number, unit) = [("bn", dec!(1e9)), ("m", dec!(1e6)), ("k", dec!(1e3))]
            .iter()
            .find_map(|(suffix, unit)| Some((text.strip_suffix(suffix)?, *unit)))
            .unwrap_or((text, dec!(1)));
        let number = decimal(number).with_context(error)?;
        ensure!(number <= LARGEST, "{text} is too large");
        let cents = number * unit * dec!(100);
        ensure!(cents <= LARGEST, "{text} is too large");
        ensure!(cents.fract().is_zero(), "{text} has a fraction of a cent");
        cents.to_i64().with_context(error)
    }

    fn percent(&mut self, most: Decimal) -> Result<Decimal> {
        let found = self.next_text();
        let text = self.word("a percentage such as 8%")?;
        let number = text
            .strip_suffix('%')
            .and_then(decimal)
            .with_context(|| format!("expected a percentage such as 8%, found {found}"))?;
        let fraction = number / dec!(100);
        ensure!(fraction <= most, "{text} is more than {}%", (most * dec!(100)).normalize());
        Ok(fraction)
    }

    fn whole(&mut self, what: &str, range: std::ops::RangeInclusive<i32>) -> Result<i32> {
        let found = self.next_text();
        let (low, high) = (range.start(), range.end());
        let error = || anyhow!("expected {what} from {low} to {high}, found {found}");
        let number: i32 = self.word(what)?.parse().map_err(|_| error())?;
        ensure!(range.contains(&number), error());
        Ok(number)
    }

    /// One rate, or one for the investment period and one for the time after it.
    fn rates(&mut self) -> Result<Rates> {
        let investing = self.fee_part()?;
        let then = self.at;
        if self.try_comma() && self.try_words("then") {
            return Ok(Rates { investing, after: self.fee_part()? });
        }
        self.at = then;
        Ok(Rates { investing, after: investing })
    }

    fn fee_part(&mut self) -> Result<(Decimal, FeeBase)> {
        let rate = self.percent(dec!(0.1))?;
        self.words("of")?;
        let base = if self.try_words("commitments") {
            FeeBase::Commitments
        } else if self.try_words("invested capital") {
            FeeBase::InvestedCapital
        } else {
            bail!("expected \"commitments\" or \"invested capital\", found {}", self.next_text());
        };
        Ok((rate, base))
    }

    fn target(&mut self) -> Result<Target> {
        if self.try_words("contributions are returned") {
            Ok(Target::Returned)
        } else if self.try_words("investors earn") {
            let rate = self.percent(dec!(0.5))?;
            self.words("a year")?;
            let simple = self.try_comma();
            if simple {
                self.words("simple")?;
            }
            Ok(Target::Earn { rate, simple })
        } else if self.try_words("investors have") {
            let found = self.next_text();
            let multiple = self
                .word("a multiple such as 2x")?
                .strip_suffix('x')
                .and_then(decimal)
                .filter(|multiple| (Decimal::ONE..=dec!(100)).contains(multiple))
                .with_context(|| format!("expected a multiple such as 2x, found {found}"))?;
            Ok(Target::Multiple(multiple))
        } else if self.try_words("the manager has") {
            let share = self.percent(dec!(0.9))?;
            self.words("of the profit")?;
            Ok(Target::Share(share))
        } else {
            bail!(
                "expected \"contributions are returned\", \"investors earn 8% a year\", \"investors have 2x\" or \
                 \"the manager has 20% of the profit\", found {}",
                self.next_text()
            )
        }
    }
}

/// Digits with an optional point, and _ between them for reading.
fn decimal(text: &str) -> Option<Decimal> {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit() || b == b'_');
    let (whole, fraction) = text.split_once('.').unwrap_or((text, "0"));
    if !digits(whole) || !digits(fraction) || text.len() > 25 {
        return None;
    }
    text.replace('_', "").parse().ok()
}
