use serde_json::{Value, json};

use crate::enterprise::value_objects::document_definition::Align;
use crate::enterprise::value_objects::render_tree::{RenderBlock, RenderTree, Run};

const BOLD: u8 = 1;
const ITALIC: u8 = 2;
const UNDERLINE: u8 = 4;
const HIGHLIGHT: u8 = 8;

fn flags(bold: bool, italic: bool, underline: bool, highlight: bool) -> u8 {
    [
        (bold, BOLD),
        (italic, ITALIC),
        (underline, UNDERLINE),
        (highlight, HIGHLIGHT),
    ]
    .into_iter()
    .filter_map(|(set, flag)| set.then_some(flag))
    .sum()
}

fn merged(runs: &[Run]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::with_capacity(runs.len());
    let mut pending: Option<(String, u8)> = None;
    for run in runs {
        if let Run::Text {
            text,
            bold,
            italic,
            underline,
            highlight,
        } = run
        {
            let run_flags = flags(*bold, *italic, *underline, *highlight);
            match &mut pending {
                Some((buffer, current)) if *current == run_flags => buffer.push_str(text),
                _ => {
                    if let Some((buffer, current)) = pending.take() {
                        out.push(json!([buffer, current]));
                    }
                    pending = Some((text.clone(), run_flags));
                }
            }
            continue;
        }
        if let Some((buffer, current)) = pending.take() {
            out.push(json!([buffer, current]));
        }
        out.push(match run {
            Run::Blank {
                bold,
                italic,
                underline,
            } => json!([null, flags(*bold, *italic, *underline, false)]),
            _ => json!(0),
        });
    }
    if let Some((buffer, current)) = pending {
        out.push(json!([buffer, current]));
    }
    out
}

fn runs_json(runs: &[Run]) -> Value {
    Value::Array(merged(runs))
}

fn align_name(align: Align) -> &'static str {
    align.as_str()
}

fn block_json(block: &RenderBlock) -> Value {
    match block {
        RenderBlock::Heading { level, align, runs } => json!({
            "type": "heading",
            "level": level.number(),
            "align": align_name(*align),
            "runs": runs_json(runs),
        }),
        RenderBlock::Paragraph { align, runs } => {
            json!({ "type": "paragraph", "align": align_name(*align), "runs": runs_json(runs) })
        }
        RenderBlock::List {
            style,
            align,
            items,
        } => json!({
            "type": "list",
            "style": style.as_str(),
            "align": align_name(*align),
            "items": items.iter().map(|item| runs_json(item)).collect::<Vec<_>>(),
        }),
        RenderBlock::PageBreak => json!({ "type": "page_break" }),
    }
}

pub fn tree_json(tree: &RenderTree) -> Value {
    json!({
        "blocks": tree.blocks().iter().map(block_json).collect::<Vec<_>>(),
        "signatures": tree.signatures().map(|lines| {
            lines
                .iter()
                .map(|line| json!({ "label": runs_json(&line.label), "caption": runs_json(&line.caption) }))
                .collect::<Vec<_>>()
        }),
    })
}

pub fn meta_json(number_text: &str, preview: bool, markers: bool) -> Value {
    json!({ "number_text": number_text, "preview": preview, "markers": markers })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::document_definition::Align;
    use crate::enterprise::value_objects::template_limits::TemplateLimits;

    fn text(value: &str, bold: bool) -> Run {
        Run::Text {
            text: value.to_string(),
            bold,
            italic: false,
            underline: false,
            highlight: false,
        }
    }

    #[test]
    fn merges_neighbouring_text_with_the_same_marks_and_packs_flags() {
        let runs = vec![
            text("a", false),
            text("b", false),
            text("c", true),
            Run::Break,
            Run::Blank {
                bold: true,
                italic: true,
                underline: false,
            },
            Run::Text {
                text: "d".to_string(),
                bold: false,
                italic: true,
                underline: true,
                highlight: true,
            },
        ];
        assert_eq!(
            runs_json(&runs),
            json!([["ab", 0], ["c", 1], 0, [null, 3], ["d", 14]])
        );
    }

    #[test]
    fn the_largest_tree_the_budget_admits_fits_the_engine_input_limit() {
        let limits = TemplateLimits::CURRENT.document;
        let runs: Vec<Run> = (0..59_920).map(|index| text("ç", index % 2 == 0)).collect();
        let bounded = RenderTree::bound(
            vec![RenderBlock::Paragraph {
                align: Align::Justify,
                runs,
            }],
            None,
            &limits,
        );
        assert_eq!(bounded.cut_reason(), None);
        let size = tree_json(bounded.tree()).to_string().len();
        assert!(size < shared_kernel::typeset::MAX_INPUT_BYTES, "{size}");
    }
}
