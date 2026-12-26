//! Reads the terms of a fund from its contract, with a language model.
//!
//! The model only fills in short forms. For each form it gets the few passages with the most words about the subject,
//! and answers every question with a value and the words that show it. This part writes the questions, reads the answers
//! and looks for those words in the contract. It doesn't know how a model is reached.

use anyhow::{Result, ensure};
use regex::Regex;
use serde_json::Value;
use std::{collections::BTreeMap, ops::Range, sync::LazyLock};

/// An agreement, and the side letters that come with it, as one text.
pub struct Contract {
    text: String,
    /// Where each page starts, and how to name it.
    pages: Vec<(usize, String)>,
    /// The agreement, and then each side letter.
    parts: Vec<Range<usize>>,
}

/// What the model found in the agreement or in a side letter.
#[derive(Debug, Default)]
pub struct Answers {
    pub single: BTreeMap<&'static str, Answer>,
    /// The steps of the waterfall, with the text of each field of the answer.
    pub steps: Vec<Step>,
    /// The forms with a reply that is not one.
    pub unread: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Answer {
    pub value: String,
    pub quote: Quote,
}

#[derive(Debug, Clone)]
pub struct Step {
    pub investors: String,
    pub manager: String,
    pub until: String,
    pub quote: Quote,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Quote {
    pub words: String,
    /// The page, or nothing if the contract doesn't have these words.
    pub place: Option<String>,
}

/// One request to the model.
pub struct Form {
    pub name: String,
    pub system: &'static str,
    pub user: String,
    part: usize,
    subject: &'static Subject,
}

const TASK: &str = "You read the contract of a private equity fund. Answer the questions from the excerpts only.

Reply with one JSON object and nothing else. It has one entry for each question, under the name of the question:
{\"name\": {\"quote\": \"...\", \"value\": \"...\"}}

quote: the words of the excerpts that show the value, copied exactly, at most 40 words.
value: the answer, as short as possible, in the form that the question asks for.
If the excerpts don't answer a question, the quote is \"\" and the value is \"none\". Many contracts don't have every term.
Do not calculate and do not guess.

Investors are also called limited partners. The manager is also called general partner, and the one who receives carried
interest can be the general partner, a founder partner, a special limited partner or a carry vehicle.";

impl Form {
    /// A short name for exactly these words, to find a reply again. The hash is FNV-1a.
    pub fn key(&self) -> String {
        let words = [self.system, &self.user].concat();
        let hash = words.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        format!("{} {hash:016x}", self.name)
    }
}

struct Subject {
    name: &'static str,
    questions: &'static [(&'static str, &'static str)],
    /// Words that lead to the subject. Each has a weight, and a passage counts each of them once.
    words: &'static [(&'static str, u32)],
}

const AGREEMENT: [Subject; 5] = [
    Subject {
        name: "periods",
        questions: &[
            ("name", "The name of the fund (the partnership)."),
            (
                "first_closing",
                "The date of the first closing. If there is none, the date of the agreement. Such as \"28 September 2018\".",
            ),
            (
                "investment_period",
                "How long the fund may draw down commitments for new investments (investment period or commitment period), and from \
                 when. Such as \"5 years from the first closing\", or the last day as a date.",
            ),
            (
                "later_investors",
                "The yearly interest that investors who join at a later closing pay on their part of earlier payments. Such as \
                 \"8% a year\". Not the interest on a payment that is late.",
            ),
        ],
        words: &[
            (r"«(First|Initial) Closing( Date)?»", 9),
            (r"«(Investment|Commitment) Period»", 9),
            (r"(investment|commitment) period.{0,250}(anniversary|years)", 6),
            (r"(subsequent|additional|later) (closing )?(investors?|limited partners?|partners?)", 5),
            (
                r"(admitted|admission|subsequent closing).{0,800}(interest|additional amount).{0,400}(rate|per annum)",
                6,
            ),
            (r"(first|initial) closing", 2),
            (r"name of the partnership|dated as of|entered into on|entered into as of", 3),
        ],
    },
    Subject {
        name: "fee",
        questions: &[
            (
                "fee",
                "The yearly management fee during the investment period, and what it is a percentage of. Such as \"2% of \
                 commitments\" or \"1.5% of invested capital\". If there are several rates, the one for an investor without a \
                 discount.",
            ),
            (
                "fee_after",
                "The yearly management fee after the investment period, in the same form. If it doesn't change, \"same\".",
            ),
            ("fee_period", "How often the management fee is paid. Such as \"every 3 months\"."),
            (
                "offset",
                "The part of transaction, monitoring, directors' and similar fees from companies that lowers the management \
                 fee. Such as \"100%\".",
            ),
        ],
        words: &[
            (r"«(Management|Advisory|Priority) (Fee|Profit Share)s?»", 9),
            (
                r"(management|advisory) fee.{0,400}(per cent|percent|%).{0,200}(commitment|invested|capital|cost)",
                9,
            ),
            (r"(offset|set.?off|reduc|credit).{0,300}(management|advisory) fee", 6),
            (r"(management|advisory) fee.{0,300}(offset|set.?off|reduced|reduction)", 6),
            (r"(transaction|monitoring|directors.{0,3}|break.?up) fees", 4),
            (
                r"(quarterly|semi.?annual|half.?year|annual|calendar quarter).{0,60}(advance|arrears|instal)",
                4,
            ),
            (r"«(Invested Capital|Acquisition Cost|Offset.{0,30}|Transaction Fees|Fee Income)»", 4),
            (r"management fee|advisory fee", 1),
        ],
    },
    Subject {
        name: "waterfall",
        questions: &[
            (
                "steps",
                "The steps in which a payment is divided between an investor and the one who receives carried interest, from the \
                 first to the last. Payments that go to all partners until contributions are returned are the first step. This \
                 entry is a list. Each step is {\"quote\": \"...\", \"investors\": \"100%\", \"manager\": \"0%\", \"until\": \"...\"}. \
                 The value of until is one of these, with the number of the contract: \"contributions returned\", \"preferred \
                 return\", \"manager has 20% of the profit\", \"manager has 25% of the preferred return\", \"investors have 1.5 \
                 times their contributions\", or \"no limit\" for the last step. A step in which the manager catches up is \"of the \
                 preferred return\" if the number is a percentage of only the preferred return, and \"of the profit\" otherwise.",
            ),
            (
                "hurdle",
                "The yearly rate of the preferred return (hurdle), and whether it is compounded. Such as \"8% compounded\" or \
                 \"8% simple\".",
            ),
            (
                "basis",
                "Do investors get back all their contributions before there is carried interest, or only those for investments \
                 that are realised or written down? \"whole fund\" for all contributions, \"each deal\" for only a part.",
            ),
        ],
        words: &[
            (r"(per cent|percent|%)[^.]{0,80} to (such|the|each|all) .{0,40}(partner|investor)", 7),
            (r"(first|second|third|thereafter|fourth).{0,80}(per cent|percent|%|to )", 3),
            (r"until.{0,200}(cumulative|aggregate|received|contributions)", 4),
            (r"«(Preferred Return|Hurdle.{0,20}|Priority Return|Carried Interest.{0,20})»", 9),
            (r"per annum.{0,40}compound|compound.{0,40}per annum|compounded (annually|quarterly|daily)", 6),
            (r"catch.?up", 4),
            (r"distributions?.{0,100}shall be (made|distributed|divided)", 4),
            // Venture capital funds call the day on which contributions are returned "Payout".
            (r"payout.{0,120}means the time", 9),
            (r"payout.{0,40}achieved|achievement of payout", 4),
            (r"carried interest|preferred return", 2),
        ],
    },
    Subject {
        name: "limits",
        questions: &[
            (
                "reuse",
                "The most that the fund may draw down or invest in total, when returned money can be drawn down or invested \
                 again, as a percentage of the commitments. Such as \"120%\". If returned money can't be used again, \"none\".",
            ),
            (
                "borrowing",
                "After how many days a loan or a credit line has to be repaid. Such as \"180 days\". Not the days for a payment \
                 by investors.",
            ),
        ],
        words: &[
            (
                r"(reinvest|recall|recycl|drawn down again|re.?drawn|re.?contribut|retain|unfunded commitment).{0,400}commitment",
                5,
            ),
            (r"exceed.{0,80}(1[0-9]{2} ?%|1[0-9]{2} percent|one hundred (and )?[a-z]+)", 7),
            (r"borrow|indebtedness|credit facilit|credit line", 4),
            (
                r"(outstanding|repaid|repay).{0,150}\bdays\b|\bdays\b.{0,100}(outstanding|repaid|of (its )?incurrence)",
                5,
            ),
        ],
    },
    Subject {
        name: "clawback",
        questions: &[
            (
                "clawback",
                "Does the one who receives carried interest have to pay back what was too much, at the end of the fund or before? \
                 \"yes\" or \"no\".",
            ),
            (
                "clawback_tax",
                "If less has to be paid back because of tax: the assumed tax rate as a percentage, or \"no rate\" if the contract \
                 doesn't give a number. If tax plays no role, \"none\".",
            ),
        ],
        words: &[
            (r"claw.?back|give.?back|return of carried interest|excess (carried interest|distributions)", 8),
            (
                r"(general partner|founder partner|carried interest).{0,200}(contribute|pay|return|repay).{0,200}(excess|liquidat|terminat|dissol)",
                5,
            ),
            (
                r"(liquidat|terminat|dissol|winding).{0,200}(general|founder|interest|special limited) partner.{0,60}shall.{0,40}(contribute|pay|return)",
                7,
            ),
            (r"(assumed|hypothetical|applicable) (income )?(tax )?rate", 4),
            (r"(less|net of|after|reduced by).{0,60}tax", 4),
        ],
    },
];

const LETTER: Subject = Subject {
    name: "letter",
    questions: &[
        ("investor", "The name of the investor that this letter is for."),
        ("commitment", "The commitment of the investor, as an amount of money. Such as \"SEK 500 million\"."),
        (
            "fee",
            "The yearly management fee of this investor during the investment period, if the letter gives it a rate of its own. \
             Such as \"1.5% of commitments\". If the investor pays no management fee, \"no fee\".",
        ),
        (
            "fee_after",
            "The yearly management fee of this investor after the investment period, if the letter gives it. Such as \"1% of \
             invested capital\".",
        ),
        (
            "carry",
            "The share of the manager in the profit from this investor (carried interest), if the letter gives it a percentage of \
             its own. Such as \"15%\". If the investor pays no carried interest, \"no carry\".",
        ),
        (
            "catch_up",
            "\"no catch-up\" if the letter takes the catch-up of the manager away for this investor.",
        ),
    ],
    words: &[
        (r"dear|ladies and gentlemen|refer to|on behalf of|name of (the )?investor", 6),
        (r"commitment of|capital commitment|subscri", 4),
        (r"(management|advisory) fee", 6),
        (r"(management|advisory) fee.{0,300}(per cent|percent|%|basis points)", 9),
        (r"carried interest|incentive|performance allocation", 5),
        (r"(carried interest|catch.?up|distribution).{0,300}(per cent|percent|%)", 9),
    ],
};

/// The longest text of excerpts in one form, in bytes. About 2,500 tokens.
const ROOM: usize = 10_000;
/// The longest passage.
const PASSAGE: usize = 2_400;
/// A quote with fewer words in the contract is not a quote, unless it is this short.
const SHORTEST: usize = 6;

/// A regular expression in which a space stands for any gap, also the end of a row, and «Name» for the definition of a name.
fn pattern(text: &str) -> Regex {
    let text = text
        .replace(" ?", r"\s*")
        .replace(' ', r"\s+")
        .replace('«', r#"["“”„]?\b"#)
        .replace('»', r#"["“”]?\s*(shall\s+mean|means|:|\.\s+The\b)"#);
    Regex::new(&format!("(?ims){text}")).expect("valid")
}

/// The rows of a text. A paragraph in one row is cut after its sentences.
fn rows(text: &str) -> impl Iterator<Item = &str> {
    static END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[.;:]\s").expect("valid"));
    text.split_inclusive('\n').flat_map(|row| {
        let ends = END.find_iter(row).filter(|_| row.len() > PASSAGE / 2).map(|end| end.end());
        let mut start = 0;
        ends.chain([row.len()])
            .map(move |end| &row[std::mem::replace(&mut start, end)..end])
            .filter(|row| !row.is_empty())
    })
}

impl Contract {
    /// Each file has a name and pages. A side letter is a file of its own, or starts on a new page.
    pub fn new(files: &[(String, Vec<String>)]) -> Result<Self> {
        static LETTER: LazyLock<Regex> = LazyLock::new(|| {
            pattern(
                r"^(re: .{0,80})?(confidential )?(side letter|side letter agreement|letter agreement)\s*$|^(dear|ladies and gentlemen).{0,1500}(this|side) letter",
            )
        });
        let mut contract = Self { text: String::new(), pages: Vec::new(), parts: Vec::new() };
        for (file, (name, pages)) in files.iter().enumerate() {
            for (page, text) in (1..).zip(pages) {
                let start = contract.text.len();
                let head: String = text.chars().take(2500).collect();
                if contract.parts.is_empty() || page == 1 && file > 0 || LETTER.is_match(&head) {
                    contract.parts.push(start..start);
                }
                let label =
                    if files.len() > 1 { format!("{name}, page {page}") } else { format!("page {page}") };
                contract.pages.push((start, label));
                contract.text += text;
                contract.text.push('\n');
                contract.parts.last_mut().expect("there is one part").end = contract.text.len();
            }
        }
        ensure!(!contract.text.trim().is_empty(), "the contract is empty");
        Ok(contract)
    }

    pub fn letters(&self) -> usize {
        self.parts.len() - 1
    }

    /// The currency with the most mentions.
    pub fn currency(&self) -> Option<&'static str> {
        let count = |words| pattern(words).find_iter(&self.text).count();
        [
            ("SEK", r"\bSEK\b|\bkronor\b"),
            ("EUR", r"€|\bEUR\b|\beuros?\b"),
            ("USD", r"\$|\bUSD\b|\bU\.S\. dollars\b"),
            ("GBP", r"£|\bGBP\b|\bsterling\b"),
            ("NOK", r"\bNOK\b"),
            ("DKK", r"\bDKK\b"),
        ]
        .map(|(name, words)| (count(words), name))
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .max()
        .map(|(_, name)| name)
    }

    pub fn forms(&self) -> Vec<Form> {
        let agreement = AGREEMENT.iter().map(|subject| (0, subject));
        let letters = (1..self.parts.len()).map(|part| (part, &LETTER));
        agreement.chain(letters).map(|(part, subject)| self.form(part, subject)).collect()
    }

    fn form(&self, part: usize, subject: &'static Subject) -> Form {
        let words: Vec<(Regex, u32)> =
            subject.words.iter().map(|(words, weight)| (pattern(words), *weight)).collect();
        let score = |passage: &Range<usize>| -> u32 {
            let text = &self.text[passage.clone()];
            words.iter().filter(|(word, _)| word.is_match(text)).map(|(_, weight)| weight).sum()
        };
        let passages = self.passages(part);
        let mut best: Vec<_> = passages
            .iter()
            .map(|passage| (score(passage), passage))
            .filter(|(score, _)| *score > 0)
            .collect();
        // The first words of a document say what it is.
        if let Some(first) = passages.first().filter(|_| ["periods", "letter"].contains(&subject.name)) {
            best.retain(|(_, passage)| *passage != first);
            best.push((u32::MAX, first));
        }
        best.sort_by_key(|(score, passage)| (std::cmp::Reverse(*score), passage.start));
        let mut room = ROOM;
        best.retain(|(_, passage)| {
            let fits = passage.len() <= room;
            room -= if fits { passage.len() } else { 0 };
            fits
        });
        best.sort_by_key(|(_, passage)| passage.start);
        let mut user = String::from("Excerpts:\n");
        for (_, passage) in best {
            // A straight quotation mark in a quote breaks the JSON of a small model.
            let text = self.text[passage.clone()].replace('"', "'");
            user += &format!("\n[{}]\n{}\n", self.place(passage.start), text.trim());
        }
        user += "\nQuestions:\n";
        for (name, question) in subject.questions {
            user += &format!("{name}: {question}\n");
        }
        let entries: Vec<_> = subject
            .questions
            .iter()
            .map(|(name, _)| match *name {
                "steps" => {
                    r#""steps": [{"quote": "...", "investors": "...", "manager": "...", "until": "..."}]"#
                        .into()
                }
                name => format!(r#""{name}": {{"quote": "...", "value": "..."}}"#),
            })
            .collect();
        user += &format!("\nReply in this form:\n{{{}}}\n", entries.join(", "));
        let name = if part == 0 { subject.name.into() } else { format!("side letter {part}") };
        Form { name, system: TASK, user, part, subject }
    }

    /// A part in pieces: one for each definition and clause, and long ones cut between two rows.
    fn passages(&self, part: usize) -> Vec<Range<usize>> {
        static START: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r#"^(["“”„]\s*[A-ZÅÄÖ0-9]|(Section|SECTION|Clause|CLAUSE|Article|ARTICLE)\s+[\dIVX]|\d{1,2}(\.\d{1,2}){0,2}\.?\s+[A-ZÅÄÖ])"#,
            )
            .expect("valid")
        });
        // A point of a list, such as "(a)".
        static POINT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\([a-z]{1,4}\)\s").expect("valid"));
        let range = self.parts[part].clone();
        let mut passages: Vec<Range<usize>> = Vec::new();
        let mut point = 0;
        let mut start = range.start;
        for row in rows(&self.text[range]) {
            let end = start + row.len();
            match passages.last_mut() {
                Some(passage) if !START.is_match(row) => {
                    if POINT.is_match(row) {
                        point = start;
                    }
                    if end - passage.start <= PASSAGE {
                        passage.end = end;
                    } else {
                        // Long lists are cut between two points.
                        let cut = if point > passage.start && point < start { point } else { start };
                        passage.end = passage.end.min(cut);
                        passages.push(cut..end);
                    }
                }
                _ => passages.push(start..end),
            }
            start = end;
        }
        passages
    }

    fn place(&self, position: usize) -> String {
        let page = self.pages.partition_point(|(start, _)| *start <= position);
        self.pages[page.saturating_sub(1)].1.clone()
    }

    /// Looks for the longest run of words of a quote that is in the contract. A model leaves out words in the middle, and
    /// gaps, points and capital letters may differ. The words that come back are those of the contract.
    fn find(&self, part: usize, quote: &str) -> Quote {
        static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]+").expect("valid"));
        let part = self.parts[part].clone();
        let split = |text| WORD.find_iter(text).map(|word| (word.range(), word.as_str().to_lowercase()));
        let text: Vec<(Range<usize>, String)> = split(&self.text[part.clone()]).collect();
        let quoted: Vec<String> = split(quote).map(|(_, word)| word).collect();
        // For each word of the quote, how many words up to it end at the current word of the contract.
        let mut runs = vec![0; quoted.len() + 1];
        let (mut longest, mut end) = (0, 0);
        for (at, (_, word)) in text.iter().enumerate() {
            for i in (0..quoted.len()).rev() {
                runs[i + 1] = if quoted[i] == *word { runs[i] + 1 } else { 0 };
                if runs[i + 1] > longest {
                    (longest, end) = (runs[i + 1], at);
                }
            }
        }
        if longest == 0 || longest < quoted.len().min(SHORTEST) {
            return Quote { words: quote.split_whitespace().collect::<Vec<_>>().join(" "), place: None };
        }
        let start = part.start + text[end + 1 - longest].0.start;
        let opening =
            self.text[part.start..start].chars().next_back().filter(|c| ['(', '“', '$', '€'].contains(c));
        let start = start - opening.map_or(0, char::len_utf8);
        // A closing sign such as "%" or ")" belongs to the words.
        let end = part.start + text[end].0.end;
        let end = end
            + self.text[end..]
                .chars()
                .next()
                .filter(|c| ['%', ')', '”'].contains(c))
                .map_or(0, char::len_utf8);
        let words = self.text[start..end].split_whitespace().collect::<Vec<_>>().join(" ");
        Quote { words, place: Some(self.place(start)) }
    }

    /// Reads the reply to a form. Small models sometimes repeat themselves until there is no room for the rest.
    fn read(&self, form: &Form, reply: &str, answers: &mut Answers) {
        let json = &reply[reply.find('{').unwrap_or(reply.len())..];
        let json = serde_json::Deserializer::from_str(json).into_iter::<Value>().next();
        let Some(Ok(json)) = json else {
            answers.unread.push(form.name.clone());
            return;
        };
        let text = |entry: &Value, name: &str| match &entry[name] {
            Value::String(text) => text.trim().to_string(),
            Value::Number(number) => number.to_string(),
            _ => String::new(),
        };
        for (name, _) in form.subject.questions {
            let entry = &json[*name];
            if let Some(steps) = entry.as_array() {
                answers.steps = steps
                    .iter()
                    .map(|step| Step {
                        investors: text(step, "investors"),
                        manager: text(step, "manager"),
                        until: text(step, "until"),
                        quote: self.find(form.part, &text(step, "quote")),
                    })
                    .collect();
                continue;
            }
            let (value, quote) = (text(entry, "value"), text(entry, "quote"));
            // An answer without words is a guess.
            let says =
                |text: &String| text.contains(char::is_alphanumeric) && !text.eq_ignore_ascii_case("none");
            if says(&value) && says(&quote) {
                answers.single.insert(name, Answer { value, quote: self.find(form.part, &quote) });
            }
        }
    }
}

/// Asks everything. The answers of the agreement come first, and then those of each side letter.
pub fn read(contract: &Contract, mut ask: impl FnMut(&Form) -> Result<String>) -> Result<Vec<Answers>> {
    let mut answers: Vec<Answers> = contract.parts.iter().map(|_| Answers::default()).collect();
    for form in contract.forms() {
        contract.read(&form, &ask(&form)?, &mut answers[form.part]);
    }
    Ok(answers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quote_is_found_with_its_page() {
        let pages = [
            "LIMITED PARTNERSHIP AGREEMENT",
            "5.1 The fee is: (a) first, two (2) per\ncent. of the total Commitments;\nand (b) then 1.5% of the Invested Capital.",
        ];
        let contract = Contract::new(&[("a.pdf".into(), pages.map(String::from).to_vec())]).unwrap();
        let find = |quote| contract.find(0, quote);
        let found = find("two (2) per cent of the TOTAL commitments");
        assert_eq!(
            found,
            Quote {
                words: "two (2) per cent. of the total Commitments".into(),
                place: Some("page 2".into())
            }
        );
        assert_eq!(
            find("5.1 The fee is: (b) then 1.5% of the Invested Capital").words,
            "(b) then 1.5% of the Invested Capital"
        );
        assert_eq!(find("1.5%").words, "1.5%");
        for wrong in ["two per cent of the net assets of the fund", "three", "", "..."] {
            assert_eq!(find(wrong).place, None, "{wrong}");
        }
    }
}
