//! Reads the made-up contract with stored replies of a model, so that no model is needed.

use carry::{
    EXAMPLES,
    contract::{self, Contract, Form},
    draft::{Draft, draft},
    parse::parse,
    pdf,
    report::report,
};
use std::collections::HashMap;

const PDF: &[u8] = include_bytes!("../web/public/nordic-buyout.pdf");
const REPLIES: &str = include_str!("../examples/contract/replies.json");

fn read(change: impl Fn(&Form, String) -> String) -> Draft {
    let contract = Contract::new(&[("nordic-buyout.pdf".into(), pdf::pages(PDF).unwrap())]).unwrap();
    assert_eq!(contract.letters(), 2);
    let replies: HashMap<String, String> = serde_json::from_str(REPLIES).unwrap();
    let answers = contract::read(&contract, |form| {
        let reply = replies.get(&form.key()).expect("the questions have changed, see CONTRIBUTING.md");
        Ok(change(form, reply.clone()))
    });
    draft(&contract, "nordic-buyout.pdf", &answers.unwrap())
}

/// The sentences about terms and waterfalls.
fn sentences(text: &str) -> Vec<&str> {
    let terms = text.split("\nterms\n").nth(1).unwrap().split("\nevents\n").next().unwrap();
    terms.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).collect()
}

#[test]
fn the_contract_gives_the_terms_of_the_example() {
    let read = read(|_, reply| reply);
    let example = EXAMPLES[1].1;
    let mut expected = sentences(example);
    // A contract has no interest rate for the credit line.
    expected.retain(|line| !line.starts_with("credit line"));
    assert_eq!(sentences(&read.text), expected);
    for line in example.lines().filter(|line| line.trim().starts_with("# \"")) {
        assert!(read.text.contains(line), "{line}");
    }
    for investor in &expected_investors(example) {
        assert!(read.text.contains(investor), "{investor}\n{}", read.text);
    }
    assert_eq!(read.open.len(), 1, "{:?}", read.open);

    // The file runs as it is, with a made-up company.
    let report = report(&parse(&read.text).unwrap(), None).unwrap();
    assert!(report.manager.carry_paid > 0);
}

fn expected_investors(example: &str) -> Vec<&str> {
    ["\"First Pension Fund\"", "\"Life Insurance Company\""]
        .map(|name| example.lines().find(|line| line.trim().starts_with(name)).unwrap())
        .to_vec()
}

#[test]
fn an_answer_without_its_words_is_not_used() {
    // The model says 2%, and the contract says 1.75%.
    let read_wrong = |wrong: &'static str, right: &'static str| {
        read(move |form, reply| if form.name == "fee" { reply.replacen(right, wrong, 1) } else { reply })
    };
    let wrong_number = read_wrong("\"value\": \"2%", "\"value\": \"1.75%");
    assert!(!wrong_number.text.contains("\n  fee"));
    assert!(
        wrong_number.text.contains("Management fee: not used, because its words don't have the number 2.")
    );

    let wrong_words = read_wrong(
        "100 per cent. of all fees from any company in the world",
        "7.3 One hundred (100) per cent. of all Transaction Fees received during a period shall be set off against the next payment of the Management Fee.",
    );
    assert!(!wrong_words.text.contains("\n  offset"));
    assert!(
        wrong_words.text.contains("are not in the contract. A sentence would be: offset 100% of fee income")
    );
}

/// Reads a short text with these replies. A form without one gets words that are not a form.
fn read_text(text: &str, replies: &[(&str, &str)]) -> Draft {
    let contract = Contract::new(&[("a.txt".into(), vec![text.into()])]).unwrap();
    let answers = contract::read(&contract, |form| {
        let reply = replies.iter().find(|(name, _)| *name == form.name);
        Ok(reply.map_or("I can't read this".into(), |(_, reply)| reply.to_string()))
    });
    draft(&contract, "a.txt", &answers.unwrap())
}

#[test]
fn terms_that_real_contracts_give_in_other_words() {
    let read = read_text(
        r#"
"Commitment Period" means the period beginning on January 4, 1995 and ending on January 4, 2000.
The Partnership shall pay a quarterly fee of 0.375% of the Capital Commitments.
The Management Fee shall be reduced by the amount of any transaction fees.
"Preferred Return" means a 9% annual rate of return on contributions.
(a) First, to the Partners until they have an annual return of nine percent; (b) Second, to the Partners until their contributions are returned;
(c) Third, to the General Partner until it has received an amount equal to 25% of all amounts distributed under (b);
(d) Fourth, 80% to the Partners and 20% to the General Partner."#,
        &[
            (
                "periods",
                r#"{"investment_period": {"quote": "the period beginning on January 4, 1995 and ending on January 4, 2000", "value": "January 4, 1995 to January 4, 2000"}}"#,
            ),
            (
                "fee",
                r#"{"fee": {"quote": "a quarterly fee of 0.375% of the Capital Commitments", "value": "0.375% of commitments"},
                "fee_period": {"quote": "shall pay a quarterly fee of 0.375%", "value": "quarterly"},
                "offset": {"quote": "The Management Fee shall be reduced by the amount of any transaction fees", "value": "transaction fees"}}"#,
            ),
            (
                "waterfall",
                r#"{"steps": [
                {"quote": "First, to the Partners until they have an annual return of nine percent", "investors": "100%", "manager": "0%", "until": "contributions returned"},
                {"quote": "Second, to the Partners until their contributions are returned", "investors": "100%", "manager": "0%", "until": "contributions returned"},
                {"quote": "Third, to the General Partner until it has received an amount equal to 25% of all amounts distributed under (b)", "investors": "0%", "manager": "25%", "until": "manager has 25% of the preferred return"},
                {"quote": "Fourth, 80% to the Partners and 20% to the General Partner", "investors": "80%", "manager": "20%", "until": "no limit"}],
                "hurdle": {"quote": "a 9% annual rate of return on contributions", "value": "9% simple"}}"#,
            ),
            ("limits", "{}"),
        ],
    );
    assert_eq!(
        sentences(&read.text),
        [
            "first closing 2025-01-01 # made up",
            "investment period until 2000-01-04",
            "offset 100% of fee income",
            "waterfall for the whole fund # assumed",
            "100% to investors until investors earn 9% a year",
            "100% to investors until contributions are returned",
            "100% to the manager until the manager has 20% of the profit",
            "80% to investors, 20% to the manager",
        ]
    );
    for note in [
        "The model gave no form for \"clawback\"",
        "0.375% is little for a year",
        "don't say that the hurdle is compounded",
    ] {
        assert!(read.open.iter().any(|open| open.contains(note)), "{note}: {:?}", read.open);
    }
}
