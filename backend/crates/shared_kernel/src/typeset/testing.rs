use typst::layout::{Frame, FrameItem};
use typst::utils::Scalar;
use typst_render::RenderOptions;

use super::{EVICT_MAX_AGE, Job, TypesetError, compile_document};

const SAME_LINE_PT: f64 = 1.0;

pub fn render_png(job: Job, pixel_per_pt: f64) -> Result<Vec<Vec<u8>>, TypesetError> {
    let document = compile_document(&job)?;
    let options = RenderOptions {
        pixel_per_pt: Scalar::new(pixel_per_pt),
        ..RenderOptions::default()
    };
    let pages = document
        .pages()
        .iter()
        .map(|page| {
            typst_render::render(page, &options)
                .encode_png()
                .map_err(|_| TypesetError::Png)
        })
        .collect();
    typst::comemo::evict(EVICT_MAX_AGE);
    pages
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextSpan {
    pub top: f64,
    pub left: f64,
    pub right: f64,
    pub text: String,
}

pub fn page_spans(job: Job) -> Result<Vec<Vec<TextSpan>>, TypesetError> {
    let document = compile_document(&job)?;
    let spans = document
        .pages()
        .iter()
        .map(|page| {
            let mut runs = Vec::new();
            collect_runs(&page.frame, 0.0, 0.0, &mut runs);
            runs
        })
        .collect();
    typst::comemo::evict(EVICT_MAX_AGE);
    Ok(spans)
}

pub fn page_texts(job: Job) -> Result<Vec<String>, TypesetError> {
    let pages = page_spans(job)?;
    Ok(pages
        .into_iter()
        .map(|spans| {
            join_lines(
                spans
                    .into_iter()
                    .map(|span| (span.top, span.left, span.text))
                    .collect(),
            )
        })
        .collect())
}

fn collect_runs(frame: &Frame, x: f64, y: f64, runs: &mut Vec<TextSpan>) {
    for (point, item) in frame.items() {
        let left = x + point.x.to_pt();
        let top = y + point.y.to_pt();
        match item {
            FrameItem::Group(group) => collect_runs(
                &group.frame,
                left + group.transform.tx.to_pt(),
                top + group.transform.ty.to_pt(),
                runs,
            ),
            FrameItem::Text(text) => runs.push(TextSpan {
                top,
                left,
                right: left + text.width().to_pt(),
                text: text.text.to_string(),
            }),
            _ => {}
        }
    }
}

fn join_lines(mut runs: Vec<(f64, f64, String)>) -> String {
    runs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut lines: Vec<(f64, Vec<(f64, String)>)> = Vec::new();
    for (top, left, text) in runs {
        match lines.last_mut() {
            Some((line_top, line)) if (top - *line_top).abs() <= SAME_LINE_PT => {
                line.push((left, text));
            }
            _ => lines.push((top, vec![(left, text)])),
        }
    }
    lines
        .into_iter()
        .map(|(_, mut line)| {
            line.sort_by(|a, b| a.0.total_cmp(&b.0));
            let joined: Vec<String> = line.into_iter().map(|(_, text)| text).collect();
            joined
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
