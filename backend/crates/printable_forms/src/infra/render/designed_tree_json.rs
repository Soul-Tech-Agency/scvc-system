use serde_json::{Value, json};

use crate::enterprise::value_objects::designed_tree::{DesignedBlock, DesignedTree};
use crate::enterprise::value_objects::document_definition::HeadingLevel;
use crate::enterprise::value_objects::document_design::SectionLook;
use crate::enterprise::value_objects::render_tree::{RenderBlock, Run};

const NO_BREAK_SPACE: char = '\u{a0}';

fn joined(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (at, character) in text.char_indices() {
        let joins = character == ' '
            && (text[..at].ends_with("R$") || text[..at].ends_with("CEP"))
            && text[at + 1..].starts_with(|next: char| next.is_ascii_digit());
        out.push(if joins { NO_BREAK_SPACE } else { character });
    }
    out
}

fn run_json(run: &Run) -> Value {
    let flags = |bold: bool, italic: bool, underline: bool, highlight: bool| {
        u8::from(bold) + 2 * u8::from(italic) + 4 * u8::from(underline) + 8 * u8::from(highlight)
    };
    match run {
        Run::Text {
            text,
            bold,
            italic,
            underline,
            highlight,
        } => json!([joined(text), flags(*bold, *italic, *underline, *highlight)]),
        Run::Blank {
            bold,
            italic,
            underline,
        } => json!([null, flags(*bold, *italic, *underline, false)]),
        Run::Break => json!(0),
    }
}

fn runs_json(runs: &[Run]) -> Value {
    runs.iter().map(run_json).collect()
}

fn block_json(index: usize, block: &RenderBlock) -> Value {
    match block {
        RenderBlock::Heading { level, align, runs } => json!({
            "type": "heading",
            "index": index,
            "level": level.number(),
            "align": align.as_str(),
            "runs": runs_json(runs),
        }),
        RenderBlock::Paragraph { align, runs } => json!({
            "type": "paragraph",
            "index": index,
            "align": align.as_str(),
            "runs": runs_json(runs),
        }),
        RenderBlock::List {
            style,
            align,
            items,
        } => json!({
            "type": "list",
            "index": index,
            "style": style.as_str(),
            "align": align.as_str(),
            "items": items.iter().map(|item| runs_json(item)).collect::<Vec<_>>(),
        }),
        RenderBlock::PageBreak => json!({ "type": "page_break" }),
    }
}

fn blocks_json(tree: &DesignedTree) -> Vec<Value> {
    let boxed = tree.style().section == SectionLook::Boxed;
    let mut nodes = Vec::new();
    let mut section: Option<Vec<Value>> = None;
    let close = |section: &mut Option<Vec<Value>>| {
        section
            .take()
            .map(|blocks| json!({ "type": "section", "blocks": blocks }))
    };
    for (index, block) in tree.blocks().iter().enumerate() {
        let DesignedBlock::Text(block) = block else {
            continue;
        };
        let title = matches!(
            block,
            RenderBlock::Heading {
                level: HeadingLevel::Title,
                ..
            }
        );
        if title || *block == RenderBlock::PageBreak {
            nodes.extend(close(&mut section));
        }
        if title && boxed {
            section = Some(Vec::new());
        }
        section
            .as_mut()
            .unwrap_or(&mut nodes)
            .push(block_json(index, block));
    }
    nodes.extend(close(&mut section));
    nodes
}

pub fn designed_tree_json(tree: &DesignedTree) -> Value {
    let style = tree.style();
    json!({
        "style": {
            "accent": style.accent.hex(),
            "font": style.font.as_str(),
            "section": style.section.as_str(),
            "spacing": style.spacing.as_str(),
        },
        "blocks": blocks_json(tree),
        "signatures": tree.signatures().map(|lines| {
            lines
                .iter()
                .map(|line| json!({ "label": runs_json(&line.label), "caption": runs_json(&line.caption) }))
                .collect::<Vec<_>>()
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::document_definition::Align;
    use crate::enterprise::value_objects::document_design::DocumentDesign;

    #[test]
    fn joins_the_currency_and_the_postal_code_to_their_numbers_only() {
        assert_eq!(
            joined("total de R$ 1.200,00, CEP 75901-000"),
            "total de R$\u{a0}1.200,00, CEP\u{a0}75901-000"
        );
        for kept in ["R$ a fixar", "CEP do local", "R$", "5 sacas"] {
            assert_eq!(joined(kept), kept);
        }
    }

    #[test]
    fn the_largest_tree_the_budget_admits_fits_the_engine_input_limit() {
        let runs: Vec<Run> = (0..59_920)
            .map(|index| Run::Text {
                text: "ç".to_string(),
                bold: index % 2 == 0,
                italic: true,
                underline: true,
                highlight: true,
            })
            .collect();
        let block = DesignedBlock::Text(RenderBlock::Paragraph {
            align: Align::Justify,
            runs,
        });
        let bounded = DesignedTree::bound(&DocumentDesign::CLASSICO, vec![block], None);
        assert_eq!(bounded.cut_reason(), None);
        let size = designed_tree_json(bounded.tree()).to_string().len();
        assert!(size < shared_kernel::typeset::MAX_INPUT_BYTES, "{size}");
    }
}
