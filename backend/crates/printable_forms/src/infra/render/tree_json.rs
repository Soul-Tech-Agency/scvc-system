use serde_json::{Value, json};

use crate::enterprise::value_objects::document_definition::Align;
use crate::enterprise::value_objects::render_tree::{RenderBlock, RenderTree, Run};

fn run_json(run: &Run) -> Value {
    match run {
        Run::Text {
            text,
            bold,
            italic,
            underline,
            highlight,
        } => json!({
            "kind": "text", "text": text, "bold": bold, "italic": italic,
            "underline": underline, "highlight": highlight,
        }),
        Run::Blank {
            bold,
            italic,
            underline,
        } => json!({ "kind": "blank", "bold": bold, "italic": italic, "underline": underline }),
        Run::Break => json!({ "kind": "break" }),
    }
}

fn runs_json(runs: &[Run]) -> Value {
    Value::Array(runs.iter().map(run_json).collect())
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
