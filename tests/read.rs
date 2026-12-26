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
