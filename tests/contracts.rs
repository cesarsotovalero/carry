//! Compares what `carry read` found in real contracts with the terms that they have, written down
//! from the text of each contract.

use std::{collections::BTreeSet, fs, path::Path};

/// The sentences of a contract: the fund, its terms and its waterfalls, without what is made up or assumed.
fn sentences(text: &str) -> BTreeSet<String> {
    let mut part = "";
    let mut found = BTreeSet::new();
    for line in text.lines().filter(|line| !line.trim().starts_with('#') && !line.trim().is_empty()) {
        if !line.starts_with(' ') {
            part = line.split(' ').next().unwrap();
        }
        let line = line.trim();
        if !["investors", "events", line].contains(&part) && !line.contains(" # ") {
            found.insert(if part == "fund" { line.to_lowercase() } else { line.into() });
        }
    }
    found
}

#[test]
fn the_results_in_the_documentation_are_right() {
    let documentation = include_str!("../docs/reading.md");
    let mut names = 0;
    let mut files: Vec<_> =
        fs::read_dir("data/contracts").unwrap().map(|file| file.unwrap().path()).collect();
    files.sort();
    for right in files.iter().filter(|file| !file.to_str().unwrap().ends_with(".read.fund")) {
        let (right_text, read_text) = (
            fs::read_to_string(right).unwrap(),
            fs::read_to_string(right.with_extension("read.fund")).unwrap(),
        );
        let (right_sentences, read) = (sentences(&right_text), sentences(&read_text));
        let found = right_sentences.intersection(&read).count();
        let wrong: Vec<_> = read.difference(&right_sentences).collect();
        let name = Path::new(right).file_stem().unwrap().to_str().unwrap();
        let row = format!(
            "(../data/contracts/{name}.fund) | {} | {found} | {} |",
            right_sentences.len(),
            wrong.len()
        );
        println!(
            "{row} missing {:?}, wrong {wrong:?}",
            right_sentences.difference(&read).collect::<Vec<_>>()
        );
        assert!(documentation.contains(&row), "docs/reading.md needs a row that ends with {row}");
        names += 1;
    }
    assert!(names > 0);
}
