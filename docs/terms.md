# The language of a fund

A fund is one text file. Each line is one sentence. Capital letters and spaces don't matter, names stand in quotation
marks, and everything after a `#` is a comment. A mistake is reported with its line.

```fund
fund "Small Fund" in SEK

investors
  "Pension fund" 60m
  "Foundation" 40m, joins 2025-06-30

terms
  first closing 2025-01-01
  investment period 4 years
  fee 2% of commitments, then 1.5% of invested capital, every 6 months
  later investors pay 8% a year

waterfall for the whole fund
  100% to investors until contributions are returned
  100% to investors until investors earn 8% a year
  100% to the manager until the manager has 20% of the profit
  80% to investors, 20% to the manager

events
  2025-02-01 buy "Company" for 40m
  2028-02-01 sell "Company" for 95m
```

[The waterfall](#the-waterfall) | [When money moves](#when-money-moves) | [Clawback](#clawback) |
[Measures](#measures) | [Examples of other people](#examples-that-other-people-calculated) | [Limits](#limits)

## All sentences

Amounts: `120m`, `1.5bn`, `80k` or `1_200_000`. Dates: `2026-12-31`. Every sentence of these tables is tested.

### Investors

| Sentence | Meaning |
| --- | --- |
| `"Pension fund" 60m` | A name and a commitment: the most that the investor promises to pay |
| `"Foundation" 40m, joins 2025-06-30` | An investor who joins after the first closing |
| `"Pension fund" 60m, fee 1% of commitments, then 0.75% of invested capital` | An investor who agreed on own rates, as in a side letter. How often the fee is paid comes from the terms of the fund |
| `"The manager" 2m, no fee, no carry` | Money of the manager, which usually pays neither. One of the two is also possible |

### Terms

| Sentence | Meaning |
| --- | --- |
| `first closing 2025-01-01` | The first day of the fund. Always needed |
| `investment period 4 years` | How long the fund buys companies. After it, the second part of the fee sentence counts. Also `investment period until 2029-06-30` |
| `fee 2% of commitments, then 1.5% of invested capital, every 6 months` | Yearly rates, paid in advance. Invested capital is the cost of what is not sold or written down. The part with `then` can be left out |
| `offset 80% of fee income` | The part of the fees from companies that lowers the next management fee |
| `later investors pay 8% a year` | Simple interest that later investors pay to the earlier ones. Without this line they pay none |
| `reuse returned cost, up to 120% of commitments` | The cost of sold companies can be called again, up to this limit. Without this line, the fund never calls more than the commitments |
| `credit line 500m at 5% a year, repaid after 180 days` | The line pays first, and investors repay it later with interest. It pays an amount only if all of it fits into the limit |
| `credit line 500m at 5% a year, repaid after 180 days, hurdle from the draw` | The same, but the hurdle counts from the day on which the line pays |
| `clawback, after 30% tax` | At the end, the manager gives back carried interest that was too much, up to what is left after tax. Also just `clawback` |

### Waterfall

| Sentence | Meaning |
| --- | --- |
| `100% to investors until contributions are returned` | The target of each line is one of these four |
| `100% to investors until investors earn 8% a year` | With compounding. Also `8% a year, simple` |
| `100% to investors until investors have 1.5x` | Received money over contributions |
| `100% to the manager until the manager has 20% of the profit` | The catch-up. It can be shared: `50% to investors, 50% to the manager until the manager has 20% of the profit` |
| `80% to investors, 20% to the manager` | The last line has no target, and takes everything that is left |
| `waterfall for "Pension fund"` | After the waterfall of the fund: the lines below it count for this investor instead. Also for several, `waterfall for "Pension fund", "Foundation"` |

### Events

In order of date. The first sentence about a company is a purchase.

| Sentence | Meaning |
| --- | --- |
| `2026-01-15 buy "Company" for 40m` | A second purchase of the same company adds to its cost |
| `2026-03-31 value "Company" at 55m` | A new valuation. Until then, a company has the value of its cost |
| `2026-05-01 income 3m from "Company"` | A dividend or another payment without a sale |
| `2026-09-01 sell 25% of "Company" for 20m` | A part of the remaining cost. Also `sell 10m of "Company" for 20m`, where 10m is cost |
| `2026-10-01 write down "Company" to 5m` | The remaining cost and the value become 5m, and the rest is a loss |
| `2026-11-01 sell "Company" for 95m` | Sells everything that is left |
| `2026-11-01 expense 1m` | A cost of the fund, such as an audit |
| `2026-11-01 fee income 2m` | Fees that companies pay to the manager. They only count with `offset` |
| `2026-12-31 index 104.5` | The level of a stock index, to compare the fund with |
| `2026-12-31 end` | The end of the fund. Everything has to be sold or written down before it |

## The waterfall

Each payment from a company runs through the lines from top to bottom. A line takes money until its target is true, and
the rest falls to the next line. Every investor has an own waterfall, because one can pay no fee and another can join
later. A payment is divided among investors by commitment.

What the targets mean exactly:

- **Contributions are returned**: investors have received all contributions that count, fees and costs included. Once
  profit is divided, it stays profit: a later contribution is returned by later payments.
- **Investors earn 8% a year**: contributions and everything received, each with compound growth of 8% a year from its
  day, are worth the same. This is an internal rate of return (IRR) of 8%, with a year of 365 days, as in Excel's
  `XIRR`. With `simple`, interest runs on contributions that are not returned yet, and a payment returns contributions
  first.
- **Investors have 1.5x**: received money is 1.5 times the contributions that count.
- **The manager has 20% of the profit**: of everything that is paid beyond the return of contributions, until now.

Which contributions count is the difference between the two kinds of waterfall:

| | `waterfall for the whole fund` | `waterfall for each deal` |
| --- | --- | --- |
| Purchases | All until today | Those of companies that are sold, in the same part as the sale. A write-down counts as a sale for nothing. Income counts first as return of cost |
| Fees and costs | All until today | The same part as the cost of all sold companies in the cost of all companies |
| Hurdle | From the day of the contribution | From the day of the contribution |
| Common name | European | American, with losses carried forward |

The title of the fund's waterfall decides this for everyone. An investor with an own waterfall has other lines, with other
targets and shares, on the same contributions.

A waterfall for each deal pays the manager earlier. A loss that comes later can make that too much, and this is what the
clawback is for.

## When money moves

- **The fund holds no cash.** Investors pay on the day of a purchase, a fee or a cost, or later if there is a credit
  line. Money from companies is paid out on the same day.
- **A payment from a company repays the credit line first**, with a call on the same day.
- **Fees** are paid every so many months from the first closing on, and come before the events of that day. Whether the first
  or the second rate counts depends on the day of the payment.
- **Later investors** count as if they had joined at the first closing, as in section 5.1.6 of the
  [ILPA model agreement](https://ilpa.org/wp-content/uploads/2020/07/ILPA-Model-Limited-Partnership-Agreement-WOF.pdf).
  They pay their part of earlier purchases and costs to the investors who paid them, with interest, and the fees since
  the first closing to the manager, without interest. The interest is no contribution.
- **Rounding.** Amounts are whole cents. When an amount is split, the largest fractions get the cents that are left.
  Carried interest is rounded down, so a fraction of a cent goes to the investor.

## Clawback

At the `end`, the waterfall runs once more: over all contributions of the whole fund, and over everything that was paid to
the investor and to the manager. If the manager has more than this result, the difference goes back to the investor, but
never more than what is left after tax.

With full catch-up, this is the rule of the ILPA model agreement: the manager gives back what is above 20% of the profit
of the whole fund, or what investors need to reach their hurdle, whichever is more.

## Measures

| Measure | Meaning |
| --- | --- |
| Value | What investors would get if everything were sold today at its value, after repaying the credit line, carried interest and clawback |
| Net IRR | The yearly return of investors, from the days on which they paid and received |
| TVPI, DPI, RVPI | Received and value, only received, only value, each divided by paid in |
| Own terms | What an own fee or an own waterfall has brought an investor until today, received and value less paid in, compared with the same investor on the terms of the others |
| Without the credit line | As ILPA defines it: as if investors had paid when the line did, without its interest |
| Gross IRR, multiple | From the payments between the fund and the companies, before fees and carried interest |
| KS-PME | Received and value over paid in, after each amount has grown with the index until today. Above 1 is better than the index |
| Direct Alpha | The yearly return above the index, from the same amounts |

The workbook gives every cash flow the name of a transaction type in the
[ILPA performance template](https://ilpa.org/resources-tools/resource-library/ilpa-performance-template-granular-methodology-v-1-1/)
(granular methodology, version 1.1).

## Examples that other people calculated

Each of them is a test in [`tests/published.rs`](../tests/published.rs).

| Source | What it shows | Result |
| --- | --- | --- |
| [Ryan O'Connell](https://ryanoconnellfinance.com/private-equity-distribution-waterfall/) | The same two deals with both kinds of waterfall, 8% simple | The manager ends with 0.4m. For each deal, 0.6m were paid first and 0.2m come back |
| [Not Very Private Equity](https://www.notveryprivateequity.com/distribution-waterfall/) | 100m for five years, 8% with compounding, four prices | Carried interest of 0, 8.1m, 14m and 30m |
| [Allocations](https://www.allocations.com/insights/distribution-waterfall-worked-example-step-by-step) | 10m become 20m, line by line | 10m, 2m, 0.5m, then 6m and 1.5m |
| [Kirkland & Ellis, 2009](https://www.kirkland.com/siteFiles/Publications/8D341009F2A6FCFEC975F8DC5B655D5B.pdf) | Clawback after a good first sale, no hurdle | The manager gives back 0.4m |
| [EQT, prospectus of 2019](https://mb.cision.com/Public/87/2902836/a7f26f525c10d8cf.pdf), page 101 | 100 become 200, with 12 of fees and costs | Carried interest of 17.6, which the prospectus rounds to 18 |

## Limits

- An investor can have an own fee and an own waterfall, but no own offset, no waterfall for each deal in a fund with one for
  the whole fund, and no right to stay out of a single company.
- Investors have to join before the first company pays something back.
- A clawback happens once, at the end. There is no escrow account and no test in between.
- A waterfall for each deal always carries losses forward. A fund without that rule can't be written yet.
- Money that investors received can't be called back for a guarantee or a tax.
- At most 30 years, 200 investors and 2,000 events.
