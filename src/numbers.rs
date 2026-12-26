//! Numbers and dates as contracts write them: "one and three-quarters (1.75) per cent", "28 September 2018".

use jiff::civil::Date;
use regex::Regex;
use rust_decimal::{Decimal, dec};
use std::sync::LazyLock;

static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d[\d,]*(\.\d+)?").expect("valid"));

/// Every number of a text, in digits and in words.
pub fn numbers(text: &str) -> Vec<Decimal> {
    let mut found: Vec<Decimal> =
        DIGITS.find_iter(text).filter_map(|digits| digits.as_str().replace(',', "").parse().ok()).collect();
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut value = None;
    let mut and = false;
    for (i, word) in words.iter().enumerate() {
        let so_far = value.unwrap_or(Decimal::ZERO);
        let part = |i: usize| words.get(i).and_then(|word| fraction(word));
        if let Some(fraction) = part(i) {
            // The word before it, such as "three" in "three quarters", is already added.
            let count = i.checked_sub(1).and_then(|i| cardinal(&words[i])).unwrap_or(Decimal::ONE);
            let whole = if i > 0 && cardinal(&words[i - 1]).is_some() { so_far - count } else { so_far };
            found.push(whole + count * fraction);
            value = None;
        } else if word == "hundred" {
            value = Some(if so_far.is_zero() { dec!(100) } else { so_far * dec!(100) });
        } else if let Some(number) = cardinal(word) {
            // "five or ten" are two numbers, "twenty five" is one.
            let continues = and || so_far.is_zero() || so_far % dec!(100) >= dec!(20) && number < dec!(10);
            if !continues {
                found.extend(value);
            }
            value = Some(if continues { so_far + number } else { number });
        } else if word == "and" && value.is_some() {
            found.extend(value);
            and = true;
            continue;
        } else if word != "a" || part(i + 1).is_none() {
            found.extend(value.take());
        }
        and = false;
    }
    found.extend(value);
    found
}

fn fraction(word: &str) -> Option<Decimal> {
    Some(match word {
        "half" | "halves" => dec!(0.5),
        "quarter" | "quarters" => dec!(0.25),
        "eighth" | "eighths" => dec!(0.125),
        _ => return None,
    })
}

fn cardinal(word: &str) -> Option<Decimal> {
    const WORDS: [&str; 20] = [
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
        "twenty",
    ];
    const ORDINALS: [&str; 20] = [
        "first",
        "second",
        "third",
        "fourth",
        "fifth",
        "sixth",
        "seventh",
        "",
        "ninth",
        "tenth",
        "eleventh",
        "twelfth",
        "thirteenth",
        "fourteenth",
        "fifteenth",
        "sixteenth",
        "seventeenth",
        "eighteenth",
        "nineteenth",
        "twentieth",
    ];
    const TENS: [&str; 7] = ["thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    let place = |words: &[&str]| words.iter().position(|known| *known == word);
    place(&WORDS)
        .or_else(|| place(&ORDINALS))
        .map(|i| i + 1)
        .or_else(|| place(&TENS).map(|i| 30 + 10 * i))
        .map(Decimal::from)
}

/// The first number of an answer, which is written in digits or in words.
pub fn number(text: &str) -> Option<Decimal> {
    numbers(text).first().copied()
}

/// The number before the first "%" or "per cent".
pub fn percent(text: &str) -> Option<Decimal> {
    static SIGN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)%|\bper\s?cent|\bpercent").expect("valid"));
    let before = &text[..SIGN.find(text)?.start()];
    DIGITS
        .find_iter(before)
        .last()
        .and_then(|digits| digits.as_str().replace(',', "").parse().ok())
        .or_else(|| numbers(before).last().copied())
}

/// An amount of money in whole units, such as "SEK 2,400,000,000" or "$50 million".
pub fn amount(text: &str) -> Option<Decimal> {
    let digits = DIGITS.find(text)?;
    let number: Decimal = digits.as_str().replace(',', "").parse().ok()?;
    let unit = text[digits.end()..].trim_start().to_lowercase();
    let size = match unit.split(|c: char| !c.is_alphabetic()).next()? {
        "bn" | "billion" => dec!(1_000_000_000),
        "m" | "mm" | "million" => dec!(1_000_000),
        "k" | "thousand" => dec!(1_000),
        _ => Decimal::ONE,
    };
    number.checked_mul(size)
}

/// All days of a text.
pub fn dates(text: &str) -> Vec<Date> {
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix) (?<y1>\d{4})-(?<m1>\d\d)-(?<d1>\d\d)
            | (?<d2>\d{1,2})(st|nd|rd|th)?\s+(day\s+of\s+)?(?<m2>[a-z]{3,9})\.?,?\s+(?<y2>\d{4})
            | (?<m3>[a-z]{3,9})\.?\s+(?<d3>\d{1,2})(st|nd|rd|th)?,?\s+(?<y3>\d{4})",
        )
        .expect("valid")
    });
    const MONTHS: [&str; 12] =
        ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let day = |part: regex::Captures| {
        let text = |names: [&str; 3]| names.iter().find_map(|name| part.name(name)).map(|m| m.as_str());
        let month = text(["m1", "m2", "m3"])?.to_lowercase();
        let month = month
            .parse()
            .ok()
            .or_else(|| MONTHS.iter().position(|name| month.starts_with(name)).map(|i| i as i8 + 1))?;
        Date::new(text(["y1", "y2", "y3"])?.parse().ok()?, month, text(["d1", "d2", "d3"])?.parse().ok()?)
            .ok()
    };
    DATE.captures_iter(text).filter_map(day).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_digits_and_words() {
        for (text, expected) in [
            ("one and three-quarters per cent. per annum", dec!(1.75)),
            ("one and a half (1.5) per cent.", dec!(1.5)),
            ("one-half of one percent", dec!(0.5)),
            ("one hundred and fifteen per cent", dec!(115)),
            ("one hundred per cent", dec!(100)),
            ("twenty-five percent", dec!(25)),
            ("SEK 2,400,000,000 in total", dec!(2400000000)),
            ("the fifth anniversary", dec!(5)),
            ("within one hundred and eighty days", dec!(180)),
            ("five or ten years", dec!(10)),
            ("eighty per cent. to the Investor and twenty per cent.", dec!(20)),
            ("eight percent (8%)", dec!(8)),
        ] {
            assert!(numbers(text).contains(&expected), "{text}: {:?}", numbers(text));
        }
        assert_eq!(numbers("no number at all"), []);
        assert_eq!(numbers("twenty per cent"), [dec!(20)]);
    }

    #[test]
    fn values_of_answers() {
        assert_eq!(percent("5 years at 1.75% of commitments"), Some(dec!(1.75)));
        assert_eq!(percent("eight per cent."), Some(dec!(8)));
        assert_eq!(percent("5 years"), None);
        assert_eq!(amount("SEK 2,400,000,000"), Some(dec!(2_400_000_000)));
        assert_eq!(amount("$50 million"), Some(dec!(50_000_000)));
        let day = Date::constant(2018, 9, 28);
        for text in
            ["28 September 2018", "September 28, 2018", "2018-09-28", "the 28th day of September, 2018"]
        {
            assert_eq!(dates(text), [day], "{text}");
        }
        assert_eq!(dates("31 February 2018"), []);
        assert_eq!(dates("from 1 January 2015 to 28 September 2018").pop(), Some(day));
    }
}
