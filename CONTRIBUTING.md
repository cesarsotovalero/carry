# Contributing to carry

Private equity fund terms as text that runs. Rust engine in `src`, React page in `web`, example funds in `examples`, public
numbers in `data`. The page runs the engine in the browser, so there is no server. Read `docs/terms.md` before changing what
a sentence means and `docs/architecture.md` before changing how the ledger works.

## Commands

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
cargo test --test excel -- --ignored           # needs LibreOffice, calculates 60 workbooks again
PROPTEST_CASES=5000 cargo test --release --test generated    # more generated funds, after changing the engine
cargo run -- run examples/nordic-buyout.fund

# The page. The wasm-bindgen program must have the same version as the library.
cargo install wasm-bindgen-cli --locked --version "$(cargo pkgid wasm-bindgen | cut -d@ -f2)"
cd web && npm ci && npm run engine             # again after every change in src
npm run dev
npm run lint && npm test && npm run build
```

### Reading contracts

`tests/read.rs` reads the made-up contract with stored replies. A reply belongs to the exact words of its question, so after
a change in `src/contract.rs` they have to be asked again, with a model such as the one in the [README](README.md):

```sh
python3 examples/contract/pdf.py web/public/nordic-buyout.pdf    # only after a change in contract.txt, needs reportlab
rm examples/contract/replies.json
cargo run -- read web/public/nordic-buyout.pdf --replies examples/contract/replies.json
```

The quotes in `examples/nordic-buyout.fund` come from its output. `data/contracts` has the right terms of real contracts, and
next to them what the reader found. How to add one is in [Reading contracts](docs/reading.md#add-a-contract).

## Terms

- **Investor**: a limited partner (LP). **Manager**: the general partner (GP) and everyone who shares its carried interest.
- **Commitment**: the most that an investor promises to pay. A **call** asks for a part of it.
- **Contribution**: a call as the waterfall sees it, with the day from which the hurdle counts.
- **Carried interest**: the part of the profit that goes to the manager.
- **Hurdle**: the return that investors get before the manager gets carried interest.
- **Catch-up**: a line that gives the manager more than its final share, until it has that share of the whole profit.
- **Clawback**: carried interest that the manager gives back at the end.
- **Draw**: money that the credit line pays before investors do.
- **Offset**: fees from companies that lower the management fee.
- **Side letter**: a contract in which the manager gives one investor other terms than the agreement of the fund.

## Rules

- Amounts between people are whole cents. Split them with `split`, so that no cent is lost.
- A report reads the entries of the ledger and calculates no amount again.
- A new sentence needs a line in `docs/terms.md`, where a test runs it, and a mistake with its message in `tests/terms.rs`.
- Every change of the waterfall also changes the second calculation in `tests/generated.rs`. Write that one from the
  description in `docs/terms.md`, without looking at the first.
- Numbers of real funds come from public documents only, with the address and the page in `data`. Say that the result is an
  estimate.
- Contracts of real funds stay out of the repository: only their address, their terms and short quotes. No names of people.
