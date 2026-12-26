<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.svg">
    <img src="docs/images/logo.svg" alt="carry" height="72">
  </picture>
</p>

<h3 align="center">Change one line of a private equity fund, and see who gets what, and when.</h3>

<p align="center">
  <a href="https://github.com/cesarsotovalero/carry/actions/workflows/ci.yml"><img src="https://github.com/cesarsotovalero/carry/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/generated%20funds%20tested-1%2C500-3148c8" alt="1,500 generated funds tested">
  <img src="https://img.shields.io/badge/published%20examples-5-3148c8" alt="5 published examples">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-3148c8" alt="MIT licence"></a>
</p>

<p align="center">
  <a href="https://www.cesarsotovalero.net/carry/"><b>Try it in the browser</b></a> &nbsp;|&nbsp;
  <a href="#quick-start">Quick start</a> &nbsp;|&nbsp;
  <a href="docs/terms.md">The language</a> &nbsp;|&nbsp;
  <a href="docs/reading.md">Reading contracts</a> &nbsp;|&nbsp;
  <a href="docs/architecture.md">Architecture</a>
</p>

The terms of a private equity fund are in a long contract, and the calculation is in a spreadsheet that few people can
check. carry puts both in one text file. You write the terms as sentences, and it calculates fees, carried interest (the
manager's part of the profit) and the return of every investor, to the cent.

![Carried interest of EQT VIII over time, with a waterfall for the whole fund and one for each deal](docs/images/page.png)

## One line, 1.5 billion euros

EQT VIII is a Swedish buyout fund with EUR 10.9 billion of commitments. EQT publishes its hurdle of 8% and its carried
interest of 20%, and twice a year what the fund has bought and sold. The published table doesn't say one thing: does the
manager wait until investors have all their money back, or is it paid company by company?

```diff
-waterfall for the whole fund
+waterfall for each deal
   100% to investors until contributions are returned
   100% to investors until investors earn 8% a year
   100% to the manager until the manager has 20% of the profit
   80% to investors, 20% to the manager
```

| Until the end of 2025, estimate in EUR million | Whole fund | Each deal |
| --- | ---: | ---: |
| First payment of carried interest | September 2025 | March 2021 |
| **Carried interest paid** | **306** | **1,795** |
| Carried interest if the rest is sold at its value | 2,717 | 2,717 |
| Return of investors, a year | 17.3% | 16.5% |
| If the rest is worth nothing: the manager has to give back | 36 | 1,257 |

The manager earns the same in both cases, but with the second line, EUR 1.5 billion reach the manager earlier. If the
remaining companies failed, most of it would have to come back.

This is an estimate from public documents, with [assumptions](data/README.md) such as a fee of 1.5%. EQT also reports what
it has really received, and that is [between the two](data/README.md#which-waterfall-is-it).

### Follow the money

Pick any payment, and see which line of the contract sends it where. Here a made-up fund sells a company for 1,640 million
kronor:

![A payment of SEK 1,640 million falls down the lines of two waterfalls, one of them for a life insurance company. Investors get 1,423 and the manager 217](docs/images/waterfall.png)

Investors can have different terms. In this fund, a life insurance company has negotiated lower carried interest and no
catch-up, so its part falls down other lines. The page shows what its terms are worth: 109 million kronor.

### From the contract to the file

Nobody wants to type the terms of a contract with 100 pages. A language model on your own computer writes the first
version, so the contract doesn't leave it:

```sh
carry read agreement.pdf side-letter.pdf > my.fund
```

Every sentence of the new file stands under the words that it comes from, with their page:

```text
  # "7.2 The Management Fee shall be: (a) during the Investment Period, one and three-quarters (1.75) per cent. per annum of the total Commitments" (page 3)
  # "(b) thereafter, one and a half (1.5) per cent. per annum of the Invested Capital on the first day of each period" (page 3)
  fee 1.75% of commitments, then 1.5% of invested capital, every 6 months
```

The model only answers short questions. carry looks for the words of each answer in the contract and checks that they have
its numbers. What doesn't pass stays out of the file, with a note about what to look for.

It is a first version, and a person has to compare it with the contract. A small model finds every term of the made-up
contract of the page, and 8 of 9 in the model agreement of the investor association ILPA. In two unusual contracts it found
only half. [How well it reads real contracts](docs/reading.md#how-well-it-works).

## Why trust it

| Question | How it is tested, on every change |
| --- | --- |
| Does it add up? | 1,500 generated funds. Every cent that comes in goes out on the same day, and nobody loses when a company is sold for more |
| Is the waterfall right? | [Five examples](docs/terms.md#examples-that-other-people-calculated) that others published give the same numbers. A second calculation finds every payment again by trial and error |
| Is the workbook right? | LibreOffice calculates 60 workbooks from scratch and reaches the same returns |
| Is the example right? | It agrees with the totals in 14 reports of EQT |
| Are the terms from a contract right? | Not always, so each one stands under its words. In three public contracts that were kept aside, a small model found 15 of 23 sentences and wrote 6 wrong ones. In six others, which were used to improve the questions, 46 of 48 and 2 wrong ones. [All nine](docs/reading.md#how-well-it-works) are in the repository, and a test compares them |

## What you can use it for

- **Negotiate terms.** Change the hurdle, the catch-up or the fee, and read the price of that change for both sides.
- **Price a side letter.** What does a lower fee for one investor bring to it, and cost the manager?
- **Check a payment notice.** `carry why` shows which line of the waterfall gave which amount to whom.
- **Compare two contracts.** Two text files, one command, one table.
- **See what a credit line does.** The return with and without it, as the investor association ILPA asks for.
- **Learn how a fund works.** Catch-up, clawback, later investors and fee offsets are all [explained](docs/terms.md).

## Quick start

### In the browser

Open the [page](https://www.cesarsotovalero.net/carry/). There is nothing to install and no server, so what you type stays
in your browser.

### On the command line

You need [Rust](https://rustup.rs) 1.100.

```sh
cargo install --git https://github.com/cesarsotovalero/carry
carry example > my.fund          # a made-up Swedish fund, to change
carry run my.fund
```

| Command | What you get |
| --- | --- |
| `carry example eqt-viii` | The example of this page. Without a name, a made-up fund with every kind of term |
| `carry run my.fund` | Fees, carried interest, and what each investor paid, received and still has |
| `carry run my.fund --on 2023-12-31` | The same on another day. With `--json`, everything for other programs |
| `carry why my.fund` | How each payment was divided, line by line |
| `carry compare one.fund other.fund` | What changes for investors and the manager |
| `carry excel my.fund` | `my.xlsx`, with working formulas for the returns, and cash flows named as in the ILPA template |
| `carry read contract.pdf` | A first version of the fund file, with the words of the contract for each sentence |

`carry read` needs a language model. With [Ollama](https://ollama.com), a small open one runs on a laptop:

```sh
ollama pull gemma4:e4b-it-qat    # once, about 5 GB
carry read agreement.pdf side-letter.pdf > my.fund
```

Any other server with the same interface works too, with `--model-url` and `--model`.

### A whole fund

```fund
fund "Small Fund" in SEK

investors
  "Pension fund" 80m
  "The manager" 2m, no fee, no carry

terms
  first closing 2025-01-01
  fee 2% of commitments, every 6 months
  clawback, after 30% tax

waterfall for the whole fund
  100% to investors until contributions are returned
  100% to investors until investors earn 8% a year
  80% to investors, 20% to the manager

events
  2025-02-01 buy "Company" for 40m
  2028-02-01 sell "Company" for 95m
```

A mistake is explained with its line: `line 6: expected "joins" and a date, "no fee" or "no carry", found "free"`.
[All sentences](docs/terms.md#all-sentences) are in one place.

To run the page on your computer, see [Contributing](CONTRIBUTING.md#commands).

## How it works

### The fund

Investors promise an amount, and the manager calls it when there is something to pay. Money from a sold company runs down
the waterfall.

```mermaid
flowchart LR
    investors["Investors"] -- "purchases, fees, costs" --> fund["Fund"]
    fund -- "fees" --> manager["Manager"]
    fund -- "buys" --> companies["Companies"]
    companies -- "sales, dividends" --> waterfall["Waterfall"]
    waterfall -- "contributions, hurdle,<br/>then most of the profit" --> investors
    waterfall -- "carried interest" --> manager
    manager -. "clawback at the end" .-> investors
```

### The code

The file is read into terms and events. The ledger replays them day by day, and every report is made from its entries.

```mermaid
flowchart LR
    text["Fund<br/>as text"] --> terms["Terms<br/>and events"]
    terms --> ledger["Ledger<br/>day by day"]
    waterfall["Waterfall<br/>for each investor"] <--> ledger
    ledger --> report["Report"]
    report --> page["Page in the browser"]
    report --> cli["Command line"]
    report --> excel["Excel workbook"]
```

A contract takes one more step before that. The model never calculates and never writes a sentence:

```mermaid
flowchart LR
    contract["Contract<br/>and side letters"] --> passages["Passages about<br/>one subject"]
    passages --> model["Language model<br/>answers questions"]
    model -- "value and quote" --> check{"Are the words and<br/>the number in<br/>the contract?"}
    check -- "yes" --> text["Fund<br/>as text"]
    check -- "no" --> note["Note:<br/>look for it yourself"]
```

A question such as "what if the rest is sold for half its value?" is the same ledger with a few more entries, so the answer
follows the same terms as everything else.

| Read more | |
| --- | --- |
| [The language](docs/terms.md) | Every sentence, what it means exactly, and what is left out |
| [Reading contracts](docs/reading.md) | How a contract becomes a file, and how well it works with real ones |
| [Sources of the example](data/README.md) | Where the numbers of EQT VIII come from, and the assumptions |
| [Architecture](docs/architecture.md) | Modules, design decisions, how it is tested |
| [Contributing](CONTRIBUTING.md) | Terms, commands, rules |

## Limits

- One clawback at the end of the fund. No escrow account and no test in between. [The full list](docs/terms.md#limits).
- The workbook uses ILPA's names for transactions, but it is not the ILPA template itself.
- A contract has more pages than this language has sentences. The contract decides, not carry.
- A language model makes mistakes. The quotes are there so that you can find them, so compare each one with its sentence.

## Cite

GitHub shows the citation under *Cite this repository*. It comes from [CITATION.cff](CITATION.cff).

## Disclaimer

For research and education. Not investment, legal or tax advice. A personal project, built only from public knowledge,
public documents and made-up funds. It is not affiliated with or endorsed by EQT, ILPA, any other fund or manager named
here, or any employer.

## Licence

[MIT](LICENSE)
