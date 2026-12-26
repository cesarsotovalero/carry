# Architecture

```mermaid
flowchart LR
    contract["Contract<br/>PDF or text"] --> read["Terms from a contract<br/>contract.rs, draft.rs"]
    read <-.-> model["Language model<br/>model.rs"]
    read --> file
    file["Fund<br/>text file or web page"] --> parse["Sentences<br/>parse.rs"]
    parse --> fund["Terms and events<br/>fund.rs"]
    fund --> ledger["Ledger<br/>ledger.rs"]
    ledger <--> waterfall["Waterfall<br/>waterfall.rs"]
    ledger --> report["Report<br/>report.rs"]
    metrics["Returns<br/>metrics.rs"] --> report
    report --> cli["Command line<br/>main.rs"]
    report --> excel["Excel workbook<br/>excel.rs"]
    report --> wasm["WebAssembly<br/>wasm.rs"]
    excel --> wasm
    wasm --> page["Page in the browser<br/>web"]
```

| File | What it does |
| --- | --- |
| `src/parse.rs` | Reads the sentences, and explains mistakes with their line |
| `src/fund.rs` | What a fund file says, as types |
| `src/ledger.rs` | Replays the fund day by day: calls, fees, credit line, later investors, sales, clawback |
| `src/waterfall.rs` | Divides one payment between one investor and the manager |
| `src/money.rs` | Cents, rounding, splitting an amount without losing a cent, compound growth |
| `src/metrics.rs` | IRR, and the comparison with an index |
| `src/report.rs` | The results that people see, all from the entries of the ledger |
| `src/excel.rs` | The workbook, with ILPA's names for transactions and formulas for the returns |
| `src/wasm.rs` | Three functions for the browser |
| `src/pdf.rs` | The words of a PDF, page by page |
| `src/contract.rs` | Finds the passages of a contract for each question, and the quotes of the answers in it |
| `src/numbers.rs` | Numbers, amounts and days in legal English, such as "one and three-quarters (1.75) per cent." |
| `src/draft.rs` | Checks the answers, and writes them as a fund file |
| `src/model.rs` | Sends a question to a language model. Only the command line has it |
| `web/src/text.ts` | Changes numbers in the text of a fund. The page has no other state of a fund |

## Decisions

### The contract is the program

A waterfall is a list of lines, and each line has a target. There is no option for a catch-up, a second hurdle or a higher
carried interest after a multiple: each of them is one more line. The page shows the same sentences with fields for their
numbers, and every field writes into the text. So the page, a file and a change in Git always look the same.

The language is read by hand-written code of about 700 lines, without a grammar library. That gives messages in plain words
for each mistake, such as `the manager never reaches 20% of the profit with 20% of each payment`.

### A target is an account

Each line has an account for each investor. Contributions go in, everything the investor receives comes out, and the
balance grows with the hurdle. The target is reached when the account is empty. This works for any order of lines, and
needs no special case for a payment that arrives before the last purchase.

### One waterfall, two kinds

A waterfall for each deal is the same calculation as one for the whole fund. Only the contributions that enter the
accounts differ: all of them, or those of companies that are sold. A company that is sold later brings its contribution
into the accounts with the hurdle since the day it was paid.

### What-if is replay

The value of an investor, the clawback today and the chart of prices are all answered by selling everything in a copy of the
ledger, on the same terms. There is no second formula for "accrued carried interest" that could disagree with the first.

### Exact money, floating point returns

Amounts are whole cents. The accounts use decimals with 28 digits, because a hurdle for ten years has fractions of a cent.
Returns such as IRR are for reading and use normal floating point numbers. They agree with Excel's `XIRR` to six digits.

### An investor has its own rows, not its own rules

A side letter can change the fee or the waterfall of one investor. Both are sentences of the same kind as those of the
fund, and the waterfall of each investor was already separate. So a different share of the profit needs no new rule, only
another list of lines. What the terms are worth is replay again: the same fund without them.

### The language model finds, the code decides

The model fills in short forms: a value, and the words of the contract that show it. It never sees the whole contract, only
the passages that have the words of a subject, because small models lose the thread in a long text. The code looks for the
quote in the contract, checks that the number of the value is in it, and writes the sentence. So the worst mistake is a real
sentence of the contract, used for the wrong term, and the reader has it in front of them. [Reading contracts](reading.md)
has the details and the results.

The model is called through the interface that most servers for open models have. The replies can be kept in a file with
`--replies`, so that the same question is not asked twice, and a test can run without a model.

### The browser runs the engine

The engine is compiled to WebAssembly, about 460 kB compressed. The page needs no server, what a user types stays in the
browser, and any host of plain files can serve it. One change calculates about 90 variants of the fund, for the history and
for the prices, in about 15 milliseconds. A changed fund is kept in the address after the `#`, which browsers do not send to
the server.

## How it is tested

| Question | Answer |
| --- | --- |
| Is the waterfall right? | Five published examples, in `tests/published.rs`. For each payment of 250 generated funds, a second calculation searches the amount at which the sentence is true, and finds the same result |
| Does it add up? | In 1,500 generated funds with every kind of term: no cent is lost, the past doesn't change when more happens, a higher price is never worse for anyone, and after the clawback the manager has carried interest only if investors have their hurdle |
| Do single terms work? | Each term has a test with numbers that can be checked by hand, in `tests/terms.rs` |
| Are mistakes explained? | 25 wrong files with the message and the line that they must give. Random changes of a file never crash it |
| Are the Excel formulas right? | LibreOffice calculates 60 workbooks from scratch, with wrong results stored in them on purpose, and reaches the numbers of the engine |
| Are the terms of a contract read right? | The PDF of the made-up contract gives the terms of its example fund, with stored replies of a model. Answers without their words in the contract, or with another number, are not used. For real contracts, a test compares what the reader found with the right terms, and [the table](reading.md#how-well-it-works) has to agree |
| Is the documentation right? | Every sentence in the tables of [the language](terms.md) and every example fund runs as a test |
