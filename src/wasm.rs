//! What the web page calls. Reports travel as JSON.

use crate::{EXAMPLES, excel, parse::parse, report};
use anyhow::Result;
use wasm_bindgen::prelude::*;

fn read(text: &str, date: Option<String>) -> Result<report::Report> {
    let date = date.map(|date| date.parse()).transpose()?;
    report::report(&parse(text)?, date)
}

fn error(error: anyhow::Error) -> JsError {
    JsError::new(&format!("{error:#}"))
}

/// The text of an example.
#[wasm_bindgen]
pub fn example(name: &str) -> Option<String> {
    EXAMPLES.iter().find(|example| example.0 == name).map(|example| example.1.to_string())
}

/// The fund on a day, or on the day of its last event.
#[wasm_bindgen]
pub fn report(text: &str, date: Option<String>) -> Result<String, JsError> {
    Ok(serde_json::to_string(&read(text, date).map_err(error)?)?)
}

#[wasm_bindgen]
pub fn workbook(text: &str, date: Option<String>) -> Result<Vec<u8>, JsError> {
    excel::workbook(&read(text, date).map_err(error)?, text).map_err(error)
}
