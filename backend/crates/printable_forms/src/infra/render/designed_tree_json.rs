use serde_json::{Value, json};

use crate::enterprise::value_objects::designed_tree::{DesignedBlock, DesignedTable, DesignedTree};
use crate::enterprise::value_objects::document_definition::HeadingLevel;
use crate::enterprise::value_objects::document_design::{
    DocumentHeader, HeaderLogo, ImageBlock, SectionLook,
};
use crate::enterprise::value_objects::page_images::{PageImages, PageLogo};
use crate::enterprise::value_objects::render_tree::{RenderBlock, Run};

const NO_BREAK_SPACE: char = '\u{a0}';
const LONG_WORD_IN_TEXT: usize = 13;
const LONG_WORD_IN_SIGNATURE: usize = 6;
const LONG_WORD_IN_CELL: usize = 3;
const LONGEST_KEPT_WHOLE: usize = 22;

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

fn flags(bold: bool, italic: bool, underline: bool, highlight: bool) -> u8 {
    u8::from(bold) + 2 * u8::from(italic) + 4 * u8::from(underline) + 8 * u8::from(highlight)
}

fn is_kept_whole(text: &str) -> bool {
    let value = text.strip_prefix("R$\u{a0}").unwrap_or(text);
    let mut digits = false;
    let only_value_characters = value.chars().all(|character| {
        digits |= character.is_ascii_digit();
        character.is_ascii_digit()
            || character.is_ascii_uppercase()
            || matches!(character, '.' | ',' | '/' | '-')
    });
    digits && only_value_characters && text.chars().count() <= LONGEST_KEPT_WHOLE
}

struct Piece {
    text: String,
    word: Option<usize>,
}

fn pieces(text: &str, words: &mut Vec<usize>, open: &mut bool) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    for character in text.chars() {
        let space = character.is_whitespace() && character != NO_BREAK_SPACE;
        if !space && !*open {
            words.push(0);
        }
        *open = !space;
        let word = (!space).then(|| words.len() - 1);
        if let Some(length) = word.and_then(|word| words.get_mut(word)) {
            *length += 1;
        }
        match pieces.last_mut() {
            Some(piece) if piece.word == word => piece.text.push(character),
            _ => pieces.push(Piece {
                text: character.to_string(),
                word,
            }),
        }
    }
    pieces
}

fn text_json(pieces: Vec<Piece>, words: &[usize], long_word: usize) -> Value {
    let mut parts: Vec<Value> = Vec::new();
    let mut plain = String::new();
    for piece in pieces {
        match piece.word {
            Some(word) if words[word] >= long_word => {
                if !plain.is_empty() {
                    parts.push(json!(std::mem::take(&mut plain)));
                }
                parts.push(if is_kept_whole(&piece.text) {
                    json!([piece.text, word, true])
                } else {
                    json!([piece.text, word])
                });
            }
            _ => plain.push_str(&piece.text),
        }
    }
    if parts.is_empty() {
        return json!(plain);
    }
    if !plain.is_empty() {
        parts.push(json!(plain));
    }
    Value::Array(parts)
}
fn runs_json(runs: &[Run], long_word: usize) -> Value {
    let mut words = Vec::new();
    let mut open = false;
    let split: Vec<_> = runs
        .iter()
        .map(|run| match run {
            Run::Text { text, .. } => pieces(&joined(text), &mut words, &mut open),
            Run::Blank { .. } | Run::Break => {
                open = false;
                Vec::new()
            }
        })
        .collect();
    runs.iter()
        .zip(split)
        .map(|(run, pieces)| match run {
            Run::Text {
                bold,
                italic,
                underline,
                highlight,
                ..
            } => json!([
                text_json(pieces, &words, long_word),
                flags(*bold, *italic, *underline, *highlight)
            ]),
            Run::Blank {
                bold,
                italic,
                underline,
            } => json!([null, flags(*bold, *italic, *underline, false)]),
            Run::Break => json!(0),
        })
        .collect()
}

/// A position no file has: the program can't draw it and the render fails.
fn no_file(images: &PageImages) -> usize {
    images.files().len()
}

fn picture_json(index: usize, block: &ImageBlock, images: &PageImages) -> Value {
    let width = f64::from(block.width_mm);
    let (file, height) = match images.find(block.image_id) {
        Some((file, image)) => (
            file,
            width * f64::from(image.height_px) / f64::from(image.width_px),
        ),
        None => (no_file(images), width),
    };
    json!({
        "type": "picture",
        "index": index,
        "align": block.align.as_str(),
        "file": file,
        "width": width,
        "height": height,
    })
}

fn header_json(header: &DocumentHeader, images: &PageImages) -> Value {
    let mut json = json!({
        "title": plain_json(&header.title),
        "subtitle": header.subtitle.as_deref().map(plain_json),
    });
    if header.logo != HeaderLogo::None {
        json["logo"] = match &images.logo {
            PageLogo::Empty if !matches!(header.logo, HeaderLogo::Template(Some(_))) => {
                json!({ "file": null })
            }
            PageLogo::Printed(logo) => json!({
                "file": 0,
                "width": logo.width_px,
                "height": logo.height_px,
            }),
            PageLogo::Empty | PageLogo::NotLoaded => {
                json!({ "file": no_file(images), "width": 1, "height": 1 })
            }
        };
    }
    json
}

fn table_json(index: usize, table: &DesignedTable) -> Value {
    json!({
        "type": "table",
        "index": index,
        "look": table.look.as_str(),
        "header_row": table.header_row,
        "columns": table
            .columns
            .iter()
            .map(|column| json!({ "width": column.width, "align": column.align.as_str() }))
            .collect::<Vec<_>>(),
        "rows": table
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| runs_json(cell, LONG_WORD_IN_CELL))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>(),
        "widest": table
            .widest
            .iter()
            .map(|value| {
                json!({
                    "path": value.path,
                    "column": value.column,
                    "text": joined(&value.text),
                    "flags": flags(value.bold, value.italic, false, false),
                    "refused": value.refused,
                })
            })
            .collect::<Vec<_>>(),
    })
}

fn block_json(index: usize, block: &RenderBlock) -> Value {
    match block {
        RenderBlock::Heading { level, align, runs } => json!({
            "type": "heading",
            "index": index,
            "level": level.number(),
            "align": align.as_str(),
            "runs": runs_json(runs, LONG_WORD_IN_TEXT),
        }),
        RenderBlock::Paragraph { align, runs } => json!({
            "type": "paragraph",
            "index": index,
            "align": align.as_str(),
            "runs": runs_json(runs, LONG_WORD_IN_TEXT),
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
            "items": items.iter().map(|item| runs_json(item, LONG_WORD_IN_TEXT)).collect::<Vec<_>>(),
        }),
        RenderBlock::PageBreak => json!({ "type": "page_break" }),
    }
}

fn plain_json(text: &str) -> Value {
    let run = Run::Text {
        text: text.to_string(),
        bold: false,
        italic: false,
        underline: false,
        highlight: false,
    };
    runs_json(&[run], LONG_WORD_IN_TEXT)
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
    let closing = tree.closing_start();
    for (index, block) in tree.blocks().iter().enumerate() {
        let mut node = match block {
            DesignedBlock::Text(text) => block_json(index, text),
            DesignedBlock::Table(table) => table_json(index, table),
            DesignedBlock::Image(image) => picture_json(index, image, tree.images()),
        };
        let title = matches!(
            block,
            DesignedBlock::Text(RenderBlock::Heading {
                level: HeadingLevel::Title,
                ..
            })
        );
        if index >= closing {
            node["closing"] = json!(true);
        }
        if tree.last_text() == Some(index) {
            node["last_text"] = json!(true);
        }
        if title || index == closing || *block == DesignedBlock::Text(RenderBlock::PageBreak) {
            nodes.extend(close(&mut section));
        }
        if title && boxed {
            section = Some(Vec::new());
        }
        section.as_mut().unwrap_or(&mut nodes).push(node);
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
        "header": tree.header().map(|header| header_json(header, tree.images())),
        "blocks": blocks_json(tree),
        "footer": tree
            .footer()
            .iter()
            .map(|line| runs_json(line, LONG_WORD_IN_TEXT))
            .collect::<Vec<_>>(),
        "signatures": tree.signatures().map(|lines| {
            lines
                .iter()
                .map(|line| {
                    json!({
                        "label": runs_json(&line.label, LONG_WORD_IN_SIGNATURE),
                        "caption": runs_json(&line.caption, LONG_WORD_IN_SIGNATURE),
                    })
                })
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

    fn run(text: &str) -> Run {
        Run::Text {
            text: text.to_string(),
            bold: false,
            italic: false,
            underline: false,
            highlight: false,
        }
    }

    #[test]
    fn a_long_word_is_marked_across_runs_and_short_ones_stay_in_the_text() {
        let runs = [
            run("de abc"),
            run("def e"),
            Run::Break,
            run("fghijk"),
            run(" l"),
        ];
        assert_eq!(
            runs_json(&runs, 6),
            json!([
                [["de ", ["abc", 1]], 0],
                [[["def", 1], " e"], 0],
                0,
                [[["fghijk", 3]], 0],
                [" l", 0]
            ])
        );
        assert_eq!(
            runs_json(&runs, 7),
            json!([["de abc", 0], ["def e", 0], 0, ["fghijk", 0], [" l", 0]])
        );
    }

    #[test]
    fn documents_money_and_dates_are_kept_whole_and_names_are_not() {
        for value in [
            "529.982.247-25",
            "12.ABC.345/01DE-35",
            "R$ 100.000.000.000,00",
            "31/12/2026",
        ] {
            assert_eq!(
                runs_json(&[run(value)], 3),
                json!([[[[joined(value), 0, true]], 0]])
            );
        }
        for value in ["CEREALISTA", "10.000-abc", "1234567890123456789012345"] {
            assert_eq!(runs_json(&[run(value)], 3), json!([[[[value, 0]], 0]]));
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
