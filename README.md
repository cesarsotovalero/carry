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

![A payment of SEK 1,640 million falls down the four lines of the waterfall. Investors get 1,356 and the manager 284](docs/images/waterfall.png)

## Why trust it

| Question | How it is tested, on every change |
| --- | --- |
| Does it add up? | 1,500 generated funds. Every cent that comes in goes out on the same day, and nobody loses when a company is sold for more |
| Is the waterfall right? | [Five examples](docs/terms.md#examples-that-other-people-calculated) that others published give the same numbers. A second calculation finds every payment again by trial and error |
| Is the workbook right? | LibreOffice calculates 60 workbooks from scratch and reaches the same returns |
| Is the example right? | It agrees with the totals in 14 reports of EQT |

## What you can use it for

- **Negotiate terms.** Change the hurdle, the catch-up or the fee, and read the price of that change for both sides.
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

A question such as "what if the rest is sold for half its value?" is the same ledger with a few more entries, so the answer
follows the same terms as everything else.

| Read more | |
| --- | --- |
| [The language](docs/terms.md) | Every sentence, what it means exactly, and what is left out |
| [Sources of the example](data/README.md) | Where the numbers of EQT VIII come from, and the assumptions |
| [Architecture](docs/architecture.md) | Modules, design decisions, how it is tested |
| [Contributing](CONTRIBUTING.md) | Terms, commands, rules |

## Limits

- All investors who pay a fee pay the same one, and so with carried interest.
- One clawback at the end of the fund. No escrow account and no test in between. [The full list](docs/terms.md#limits).
- The workbook uses ILPA's names for transactions, but it is not the ILPA template itself.
- A contract has more pages than this language has sentences. The contract decides, not carry.

Next: reading the terms from a contract with a language model, with a quote from the contract for each sentence, and
different terms for different investors.

## Cite

GitHub shows the citation under *Cite this repository*. It comes from [CITATION.cff](CITATION.cff).

## Disclaimer

For research and education. Not investment, legal or tax advice. A personal project, built only from public knowledge,
public documents and made-up funds. It is not affiliated with or endorsed by EQT, ILPA or any employer.

## Licence

[MIT](LICENSE)
