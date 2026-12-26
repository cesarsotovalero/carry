//! Private equity fund terms as readable text that runs.
//!
//! ```
//! let fund = carry::parse::parse(carry::EXAMPLES[0].1)?;
//! let report = carry::report::report(&fund, None)?;
//! assert!(report.manager.carry_paid >= 0);
//! # anyhow::Ok(())
//! ```

pub mod excel;
pub mod fund;
pub mod ledger;
pub mod metrics;
pub mod money;
pub mod parse;
pub mod report;
#[cfg(target_arch = "wasm32")]
mod wasm;
pub mod waterfall;

/// Name and text of the example funds. The first one is real, from public reports.
pub const EXAMPLES: [(&str, &str); 2] = [
    ("eqt-viii", include_str!("../examples/eqt-viii.fund")),
    ("nordic-buyout", include_str!("../examples/nordic-buyout.fund")),
];
