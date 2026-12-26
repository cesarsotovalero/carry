# Reading contracts

`carry read` makes a first version of a fund file from the contract of a fund and its side letters. A language model finds
the terms, and code checks them.

```sh
carry read agreement.pdf side-letter.pdf > my.fund
```

The file goes to `my.fund`. What was not found or can't be used is also shown on the screen.

## An example

The made-up Swedish fund of the [page](https://www.cesarsotovalero.net/carry/#nordic-buyout) has a made-up
[contract](https://www.cesarsotovalero.net/carry/nordic-buyout.pdf) with two side letters. The second one says:

> In paragraph (d), the share of the Founder Partner shall be fifteen (15) per cent. and the share of the Investor
> eighty-five (85) per cent. For distributions to the Investor under clause 8.2, the Founder Partner has no catch-up, so
> that paragraph (c) does not apply.

It becomes a waterfall of its own, without the line for the catch-up:

```text
waterfall for "Life Insurance Company"
  100% to investors until contributions are returned
  100% to investors until investors earn 8% a year
  # "In paragraph (d), the share of the Founder Partner shall be fifteen (15) per cent. and the share of the Investor eighty-five (85) per cent" (page 6)
  85% to investors, 15% to the manager
```

## Step by step

1. **Text.** The words of a PDF are read page by page. A scan has no words and needs text recognition first. A side letter is
   a file of its own, or starts on a new page of the agreement.
2. **Passages.** The contract is cut into its clauses and definitions. For each subject, such as the fee, the passages with
   the most words about it are chosen, at most 10,000 characters.
3. **Questions.** The model gets these passages and a form with a few questions. For each one it gives a value and the
   words that show it. An agreement needs five requests, and each side letter one.
4. **Checks.** The words have to be in the contract, at least six in a row or all of a shorter quote, and the number of
   the value has to be in them, in digits or in words. A rate of less than 0.5% a year is probably one for a quarter,
   and is not used.
5. **Sentences.** Code writes the sentences, each under its words and their page. What fails a check becomes a note, with an
   example of the sentence to write.

A contract doesn't say everything that a file needs. So the investors without a side letter, and one company that is bought
and sold, are made up. Both are marked, and with them the file runs right away.

## The model

Any server with the [chat interface of OpenAI](https://platform.openai.com/docs/api-reference/chat) works, such as
[Ollama](https://ollama.com), [llama.cpp](https://github.com/ggml-org/llama.cpp) or a paid service. The contract is sent to
that address, and nowhere else.

| Option | Environment variable | Without it |
| --- | --- | --- |
| `--model-url` | `CARRY_MODEL_URL` | `http://localhost:11434/v1`, which is Ollama on your own computer |
| `--model` | `CARRY_MODEL` | `gemma4:e4b-it-qat` |
| `--model-key` | `CARRY_MODEL_KEY` | No key |
| `--replies file.json` | | Keeps the replies, and doesn't ask the same question again |

## How well it works

The contracts are public. One is the [model
agreement](https://ilpa.org/industry-guidance/templates-standards-model-documents/model-limited-partnership-agreement/)
of the investor association ILPA. The others are funds that companies attached to their reports to the American
supervisor SEC, taken from the data set
[sec-material-contracts](https://huggingface.co/datasets/chenghao/sec-material-contracts). The right terms were written
down from the text of each contract. "Found" counts the sentences that are exactly right, and "wrong" those that should
not be there. What the reader leaves out has a note. The model was Gemma 4 E4B, a small open model, with four processor
cores and no graphics card. It needed three to five minutes for a contract.

**Contracts that were kept aside.** Nothing was changed after the reader saw them. This is what to expect from a new
contract:

| Contract | Sentences | Found | Wrong |
| --- | --- | --- | --- |
| ILPA Model Limited Partnership Agreement: [read](../data/contracts/ilpa-model.read.fund), [right](../data/contracts/ilpa-model.fund) | 9 | 8 | 1 |
| Greenhill Capital Partners Europe: [read](../data/contracts/greenhill.read.fund), [right](../data/contracts/greenhill.fund) | 11 | 4 | 3 |
| SeaView Mezzanine Fund: [read](../data/contracts/seaview.read.fund), [right](../data/contracts/seaview.fund) | 3 | 3 | 2 |
| Together | 23 | 15 | 6 |

ILPA's model has the form of a usual fund, and carry's sentences follow it, so it fits better than most. The reader
found its whole waterfall, missed the investment period, and took the title of the document for the name of the fund.
The Greenhill contract is for employees of the manager and has no paragraphs in its text. The reader missed its fee and
the last two lines of its waterfall. SeaView divides the profit through the accounts of the partners, which has no
sentence. The reader took the first step of that division for a waterfall. These two files don't run before a person has
completed them.

**Contracts that were used to write the questions and checks.** This is not a test. It shows what the sentences can say:

| Contract | Sentences | Found | Wrong |
| --- | --- | --- | --- |
| Thomas High Performance Green Fund: [read](../data/contracts/thomas-green.read.fund), [right](../data/contracts/thomas-green.fund) | 12 | 12 | 0 |
| Argyle Television Investors: [read](../data/contracts/argyle.read.fund), [right](../data/contracts/argyle.fund) | 9 | 9 | 0 |
| E*Trade eCommerce Fund II: [read](../data/contracts/etrade.read.fund), [right](../data/contracts/etrade.fund) | 9 | 9 | 0 |
| Alliance Ventures III: [read](../data/contracts/alliance.read.fund), [right](../data/contracts/alliance.fund) | 8 | 6 | 0 |
| @Ventures Foreign Fund III: [read](../data/contracts/at-ventures.read.fund), [right](../data/contracts/at-ventures.fund) | 7 | 7 | 1 |
| MMC C&I Employees' Securities Company: [read](../data/contracts/mmc-employees.read.fund), [right](../data/contracts/mmc-employees.fund) | 3 | 3 | 1 |
| Together | 48 | 46 | 2 |

Three contracts are a small test, and two of them are unusual ones. None of the nine has a side letter, so side letters
are only tested with the made-up contract, where the same model finds every term. A larger model was not tried.

## Limits

- It asks only for terms that carry has sentences for. Key persons, removal of the manager, taxes and many other clauses are
  not read.
- An amendment changes an agreement in words. Read the consolidated text instead.
- English contracts only.
- The contract decides. Compare every sentence with the words above it before you use the file.

## Add a contract

1. Take a public contract. Write its terms as `data/contracts/name.fund`, with the address in the first line. A term without
   a sentence becomes a comment.
2. Run `carry read contract.pdf > data/contracts/name.read.fund`.
3. `cargo test --test contracts` compares both and says which row this page needs.

Take new contracts to measure a change of the questions. One that was used to write them proves nothing.
