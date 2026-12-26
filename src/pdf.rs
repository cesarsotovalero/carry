//! The text of a PDF file, page by page.

use anyhow::{Result, anyhow, ensure};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache,
    InterpreterSettings, SoftMask,
    font::{Glyph, GlyphRun},
    hayro_cmap::BfString,
    interpret_page,
    kurbo::{BezPath, Point, Rect},
    util::TransformExt,
};
use hayro_syntax::Pdf;
use regex::Regex;
use std::collections::HashMap;

/// Reads the pages without their numbers, and without what stands at the edge of many pages.
pub fn pages(data: &[u8]) -> Result<Vec<String>> {
    let pdf =
        Pdf::new(data.to_vec()).map_err(|e| anyhow!("this is not a PDF file that can be read: {e:?}"))?;
    let cache = InterpreterCache::new();
    let mut pages = Vec::new();
    for page in pdf.pages().iter() {
        let (width, height) = page.render_dimensions();
        let area = Rect::new(0.0, 0.0, width.into(), height.into());
        let start = page.initial_transform(true).to_kurbo();
        let mut context = Context::new(start, area, &cache, pdf.xref(), InterpreterSettings::default());
        let mut letters = Letters::default();
        interpret_page(page, &mut context, &mut letters);
        let edge = |y: f32| y < 0.09 * height || y > 0.9 * height;
        pages.push(rows(letters.0).into_iter().map(|(y, text)| (edge(y), text)).collect::<Vec<_>>());
    }
    let shape = |text: &str| text.replace(|c: char| c.is_ascii_digit(), "0");
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (_, text) in pages.iter().flatten().filter(|row| row.0) {
        *seen.entry(shape(text)).or_default() += 1;
    }
    let often = (pages.len() / 4).max(3);
    let number = Regex::new(r"(?i)^(page )?[-–]?\s*(\d{1,3}|[ivxl]+)\s*[-–]?$")?;
    let keep = |(edge, text): &(bool, String)| {
        !edge || !number.is_match(text) && seen.get(&shape(text)).is_none_or(|&times| times <= often)
    };
    let pages: Vec<String> = pages
        .into_iter()
        .map(|rows| rows.into_iter().filter(keep).map(|row| row.1).collect::<Vec<_>>().join("\n"))
        .collect();
    ensure!(
        pages.iter().map(String::len).sum::<usize>() > 200,
        "the PDF file has no text. It may be a scan, and pictures of text can't be read"
    );
    Ok(pages)
}

struct Letter {
    text: String,
    left: f32,
    right: f32,
    y: f32,
    size: f32,
}

#[derive(Default)]
struct Letters(Vec<Letter>);

impl Device<'_> for Letters {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let place = props.transform * glyph.transform();
            let [a, b, _, d, ..] = place.as_coeffs();
            if b.abs() > a.abs() {
                continue; // text along the edge of the page
            }
            let width = match &**glyph {
                Glyph::Outline(g) => g.advance_width(),
                Glyph::Type3(g) => g.advance_width(),
            };
            let start = place * Point::ZERO;
            let end = place * Point::new(width.unwrap_or(500.0).into(), 0.0);
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(text)) => text,
                // Many fonts without a table of letters keep the usual order, where the space is number 3.
                None => match glyph.char_code() {
                    code @ 3..=97 => char::from(code as u8 + 29).to_string(),
                    _ => char::REPLACEMENT_CHARACTER.to_string(),
                },
            };
            self.0.push(Letter {
                text,
                left: start.x as f32,
                right: end.x as f32,
                y: start.y as f32,
                size: (d.abs() * 1000.0) as f32,
            });
        }
    }
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode, _: bool, _: bool) {}
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// Letters on about the same height belong to one row. Files often leave out spaces, so wide gaps become one.
fn rows(mut letters: Vec<Letter>) -> Vec<(f32, String)> {
    letters.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut lines: Vec<Vec<Letter>> = Vec::new();
    for letter in letters {
        match lines.last_mut() {
            Some(line) if letter.y - line[line.len() - 1].y < 0.35 * letter.size.max(4.0) => {
                line.push(letter)
            }
            _ => lines.push(vec![letter]),
        }
    }
    let row = |mut line: Vec<Letter>| {
        line.sort_by(|a, b| a.left.total_cmp(&b.left));
        let size = line.iter().map(|l| l.size).fold(0.0, f32::max);
        let mut text = String::new();
        let mut right = f32::MIN;
        for letter in &line {
            let blank = letter.text.trim().is_empty();
            if (blank || letter.left - right > 0.18 * size) && !text.is_empty() && !text.ends_with(' ') {
                text.push(' ');
            }
            if !blank {
                text.extend(letter.text.chars().filter(|c| !c.is_control() && *c != '\u{ad}'));
            }
            right = letter.right;
        }
        (line[0].y, text.trim_end().to_string())
    };
    lines.into_iter().map(row).filter(|(_, text)| !text.is_empty()).collect()
}
