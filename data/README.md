# Sources of the EQT VIII example

[`examples/eqt-viii.fund`](../examples/eqt-viii.fund) is an estimate from public documents. It is not the ledger of the
fund, and EQT has nothing to do with it.

## Terms

From the [prospectus of EQT AB of September 2019](https://mb.cision.com/Public/87/2902836/a7f26f525c10d8cf.pdf), page 102
(page 110 of the file):

| Term | Value |
| --- | --- |
| Commitments | EUR 10,921 million |
| Start | 16 May 2018 |
| Hurdle | 8% |
| Carried interest | 20%, with 100% catch-up |
| Part of the carried interest that belongs to EQT AB | 30% |

The investment period ended on 14 July 2020, according to the
[half-year report of 2020](https://mb.cision.com/Main/87/3176044/1294459.pdf).

## Numbers

[`eqt-viii.csv`](eqt-viii.csv) has a row for each of 14 reports of EQT AB, with the address and the page: what the fund had
invested, what came back, and the value of the rest, in billions of euros with one decimal. A test compares the example
with every row.

## Assumptions

No public document says the following, so the example assumes it:

| Assumption | Reason |
| --- | --- |
| Fee of 1.5% a year, first of commitments and then of invested capital | The prospectus uses 1.5% in a calculation for a typical fund. A fund of this size may pay less |
| All investors pay the same fee and carried interest | Side agreements are private |
| Each payment happens in the middle between two reports | The reports only have totals |
| All companies are one | The reports have totals for the fund. A waterfall for each deal then sees each sale as a part of one company |
| Calls up to 110% of commitments | The estimated fees and purchases are slightly more than 100% |
| 30% tax in the clawback | A round number |
| No credit line | Its use isn't published for this fund |

## Which waterfall is it?

The table of terms doesn't say whether the waterfall is for the whole fund or for each deal, and the difference is large.
EQT AB does publish what it received: the notes on guarantees in its annual reports have the carried interest that
EQT VIII has paid to it so far. EQT AB gets 30%, so the estimates below are 30% of the results of the example.

| Until the end of | [2021](https://mb.cision.com/Main/87/3743377/1953227.pdf) | [2022](https://mb.cision.com/Main/87/3743377/1953227.pdf) | [2023](https://mb.cision.com/Main/87/3947084/2674429.pdf) | [2024](https://mb.cision.com/Main/87/4118218/3318218.pdf) | [2025](https://mb.cision.com/Main/87/4324934/3996686.pdf) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Estimate, whole fund | 0 | 0 | 0 | 0 | 92 |
| **Reported by EQT AB, EUR million** | **49.0** | **75.2** | **104.1** | **122.4** | **144.7** |
| Estimate, each deal | 152 | 232 | 331 | 387 | 539 |

The numbers are on pages 94, 94, 78, 75 and 86 of these files, or on the page after it.

The reported payments lie between the two. They start before a waterfall for the whole fund would pay, and they are less
than a third of one for each deal. The prospectus mentions (page 158) that some funds pay partly by sold deals, and that
part of the carried interest can wait in an escrow account. The example does neither.
