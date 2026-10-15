pub mod barcode;
pub mod data;
pub mod font;
pub mod layout;

use krilla::Document;
use krilla::color::luma;
use krilla::geom::{PathBuilder, Rect};
use krilla::page::PageSettings;
use krilla::paint::{Fill, LineCap, LineJoin, Stroke};
use krilla::surface::Surface;

use self::font::{CAP_HEIGHT, advance, glyph};
use self::layout::{Op, PAGE_HEIGHT, PAGE_WIDTH, Page, layout};

fn stroke(width: f32, shade: u8) -> Stroke {
    Stroke {
        paint: luma::Color::new(shade).into(),
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

fn draw_text(surface: &mut Surface<'_>, x: f32, y: f32, size: f32, text: &str, shade: u8) {
    let scale = size * 0.7 / CAP_HEIGHT;
    let mut builder = PathBuilder::new();
    for (index, character) in text.chars().enumerate() {
        let left = x + index as f32 * advance(size);
        for line in glyph(character) {
            let mut points = line.iter();
            if let Some((gx, gy)) = points.next() {
                builder.move_to(left + gx * scale, y - gy * scale);
                for (gx, gy) in points {
                    builder.line_to(left + gx * scale, y - gy * scale);
                }
            }
        }
    }
    if let Some(path) = builder.finish() {
        surface.set_fill(None);
        surface.set_stroke(Some(stroke((size * 0.09).max(0.3), shade)));
        surface.draw_path(&path);
    }
}

fn draw(surface: &mut Surface<'_>, page: &Page) {
    let mut lines = PathBuilder::new();
    let mut bars = PathBuilder::new();
    for op in &page.ops {
        match op {
            Op::Rect { x, y, w, h } => {
                if let Some(rect) = Rect::from_xywh(*x, *y, *w, *h) {
                    lines.push_rect(rect);
                }
            }
            Op::Line { x1, y1, x2, y2 } => {
                lines.move_to(*x1, *y1);
                lines.line_to(*x2, *y2);
            }
            Op::Bar { x, y, w, h } => {
                if let Some(rect) = Rect::from_xywh(*x, *y, *w, *h) {
                    bars.push_rect(rect);
                }
            }
            Op::Text { .. } => {}
        }
    }
    if let Some(path) = lines.finish() {
        surface.set_fill(None);
        surface.set_stroke(Some(stroke(0.5, 0)));
        surface.draw_path(&path);
    }
    if let Some(path) = bars.finish() {
        surface.set_stroke(None);
        surface.set_fill(Some(Fill {
            paint: luma::Color::black().into(),
            ..Fill::default()
        }));
        surface.draw_path(&path);
    }
    for op in &page.ops {
        if let Op::Text {
            x,
            y,
            size,
            text,
            shade,
        } = op
        {
            draw_text(surface, *x, *y, *size, text, *shade);
        }
    }
}

pub fn render(authorized_xml: &str) -> Result<Vec<u8>, String> {
    let data = data::read(authorized_xml)?;
    let settings = PageSettings::from_wh(PAGE_WIDTH, PAGE_HEIGHT).ok_or("invalid page size")?;
    let mut document = Document::new();
    for page in layout(&data) {
        let mut pdf_page = document.start_page_with(settings.clone());
        let mut surface = pdf_page.surface();
        draw(&mut surface, &page);
        surface.finish();
        pdf_page.finish();
    }
    document.finish().map_err(|error| format!("{error:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_the_authorized_note_as_a_pdf() {
        let pdf = render(&data::tests::authorized_xml()).unwrap();

        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 1_000);
    }

    #[test]
    fn refuses_what_is_not_an_authorized_note() {
        assert!(render("<html/>").is_err());
    }
}
