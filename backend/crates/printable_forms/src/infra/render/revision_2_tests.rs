use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{TimeZone, Utc};
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::print_image::{ImagePurpose, PRINT_BYTES, PrintImage, print_image};
use shared_kernel::typeset::testing::{TextSpan, page_spans, page_texts, render_png};
use shared_kernel::typeset::{
    DEFAULT_CONCURRENCY, MAX_FILE_BYTES, Rendered, Typesetter, assert_program_is_safe,
};
use uuid::Uuid;

use super::designed_tree_json::designed_tree_json;
use super::document::{
    DESIGNED_PROGRAM, DocumentRenderer, IssueRender, RenderWait, document_job, job_with_markers,
};
use crate::application::definition::json::{
    document_definition_json, parse_any_definition, parse_document_definition,
};
use crate::application::usecases::image::testing::{pages_of, picture, printed, see_through};
use crate::enterprise::services::render_tree_builder::{RenderValues, build_document_tree};
use crate::enterprise::value_objects::designed_tree::DocumentTree;
use crate::enterprise::value_objects::document_definition::{
    Align, BodyBlock, DocumentDefinition, HeadingLevel, Inline, ListStyle, Marks, PlainInline,
    SignatureLine,
};
use crate::enterprise::value_objects::document_design::{
    DocumentDesign, DocumentFont, DocumentFooter, DocumentHeader, FooterCompanyItem, HeaderLogo,
    ImageBlock, SectionLook, Spacing, StylePreset, TableBlock, TableColumn, TableLook,
};
use crate::enterprise::value_objects::page_images::{PageImage, PageImages, PageLogo};
use crate::enterprise::value_objects::render_tree::Run;
use crate::enterprise::value_objects::variable_key::VariableKey;

const LEFT_EDGE: f64 = 25.0 / 25.4 * 72.0;
const RIGHT_EDGE: f64 = 185.0 / 25.4 * 72.0;
const NAME: &str = "Maria Aparecida ABCDEFGHIJKLMNOPQRSTUVWXYZABCDEFGHIJKLMNOPQRSTUVWXYZABCDEFGH de Souza e Silva Comércio de Grãos Fictício Limitada";

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/documents")
}

fn read_json(path: PathBuf) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn reference(preset: StylePreset, file: &str) -> Value {
    read_json(golden_dir().join(format!("revision_2/{}.{file}.json", preset.as_str())))
}

fn first_layout_definition(case: &str) -> DocumentDefinition {
    let source = read_json(golden_dir().join(format!("revision_1/{case}/definition.json")));
    parse_document_definition(&source).unwrap()
}

fn tree(definition: &DocumentDefinition) -> DocumentTree {
    build_document_tree(definition, RenderValues::Bracketed)
        .into_whole()
        .unwrap()
}

fn text(value: &str) -> Inline {
    Inline::Text {
        text: value.to_string(),
        marks: Marks::default(),
    }
}

fn paragraph(value: &str) -> BodyBlock {
    BodyBlock::Paragraph {
        align: Align::Left,
        content: vec![text(value)],
    }
}

fn title(value: &str) -> BodyBlock {
    BodyBlock::Heading {
        level: HeadingLevel::Title,
        align: Align::Left,
        content: vec![text(value)],
    }
}

fn fillers(count: usize) -> Vec<BodyBlock> {
    (0..count)
        .map(|index| paragraph(&format!("Linha de enchimento número {index}.")))
        .collect()
}

fn styled(body: Vec<BodyBlock>, change: impl FnOnce(&mut DocumentDesign)) -> DocumentDefinition {
    let mut design = DocumentDesign::CLASSICO;
    change(&mut design);
    DocumentDefinition {
        body,
        design: Some(design),
        ..DocumentDefinition::empty()
    }
}

fn with_section(body: Vec<BodyBlock>, section: SectionLook) -> DocumentDefinition {
    styled(body, |design| design.style.section = section)
}

fn typesetter() -> Typesetter {
    Typesetter::new(DEFAULT_CONCURRENCY)
        .unwrap()
        .with_compile_cap(Duration::from_secs(120))
}

async fn rendered(tree: &DocumentTree) -> Rendered {
    let typesetter = typesetter();
    let permit = typesetter
        .permit(Uuid::now_v7(), Duration::from_secs(30))
        .await
        .unwrap();
    let mut job = job_with_markers(tree, "Nº ____", true, true);
    job.svg_pages = 10;
    job.metadata_label = Some("block");
    typesetter.render(permit, job).await.unwrap()
}

async fn issued(tree: &DocumentTree) -> IssueRender {
    let renderer = DocumentRenderer::new(typesetter());
    let permit = renderer
        .permit(Uuid::now_v7(), RenderWait::Issue)
        .await
        .unwrap();
    let at = Utc.with_ymd_and_hms(2026, 12, 21, 13, 0, 0).unwrap();
    renderer
        .issue(permit, tree, "Nº 0001", Uuid::from_u128(71), at)
        .await
        .unwrap()
}

fn page_of(rendered: &Rendered, block: Value) -> i64 {
    rendered
        .metadata
        .iter()
        .find(|entry| entry["block"] == block)
        .and_then(|entry| entry["page"].as_i64())
        .unwrap()
}

#[test]
fn the_designed_program_is_safe() {
    assert_program_is_safe(&DESIGNED_PROGRAM);
}

#[test]
fn each_ready_made_style_builds_its_reference_tree() {
    for preset in StylePreset::ALL {
        let source = reference(*preset, "definition");
        let definition = parse_any_definition(&source).unwrap();
        assert_eq!(document_definition_json(&definition), source);
        assert_eq!(definition.design.as_ref().unwrap().style, preset.style());
        let DocumentTree::Designed(tree) = tree(&definition) else {
            panic!("{preset:?} in the first layout");
        };
        assert_eq!(
            designed_tree_json(&tree),
            reference(*preset, "tree"),
            "{preset:?}"
        );
    }
}

#[tokio::test]
async fn each_ready_made_style_prints_every_text_in_its_accent_and_section_look() {
    for preset in StylePreset::ALL {
        let definition = parse_any_definition(&reference(*preset, "definition")).unwrap();
        let document = tree(&definition);
        let pages = page_texts(document_job(&document, "Nº 0001", true)).unwrap();
        assert_eq!(pages.len(), 2, "{preset:?}");
        for text in ["CLÁUSULA PRIMEIRA", "Grão limpo e seco.", "Página 1 de 2"] {
            assert!(pages[0].contains(text), "{preset:?} {text}\n{}", pages[0]);
        }
        for text in ["ANEXO", "Romaneio.", "VENDEDOR", "Página 2 de 2"] {
            assert!(pages[1].contains(text), "{preset:?} {text}\n{}", pages[1]);
        }

        let accent = preset.style().accent.hex().to_lowercase();
        let drawn = rendered(&document).await.svg_pages.concat();
        assert!(drawn.contains(&format!("fill=\"{accent}\"")), "{preset:?}");
        let mut plain = definition.clone();
        plain.design.as_mut().unwrap().style.section = SectionLook::Plain;
        let plain = rendered(&tree(&plain)).await;
        let plain = plain.svg_pages.concat();
        assert_eq!(
            drawn.matches(&accent).count() > plain.matches(&accent).count(),
            preset.style().section != SectionLook::Plain,
            "{preset:?}"
        );
    }
}

#[tokio::test]
async fn each_ready_made_style_embeds_its_own_font() {
    for (preset, font) in [
        (StylePreset::Classico, "DejaVuSans"),
        (StylePreset::Moderno, "LiberationSans"),
        (StylePreset::Campo, "DejaVuSans"),
        (StylePreset::Formal, "LiberationSerif"),
    ] {
        let definition = parse_any_definition(&reference(preset, "definition")).unwrap();
        let IssueRender::Pdf { pdf, .. } = issued(&tree(&definition)).await else {
            panic!("{preset:?} too long");
        };
        let pdf = String::from_utf8_lossy(&pdf);
        for family in ["DejaVuSans", "LiberationSans", "LiberationSerif"] {
            assert_eq!(pdf.contains(family), family == font, "{preset:?} {family}");
        }
    }
}

#[test]
fn the_liberation_files_are_the_ones_of_the_pinned_release() {
    let folder =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../shared_kernel/src/typeset/fonts");
    for (file, expected) in [
        (
            "LiberationSans-Regular.ttf",
            "76d04c18ea243f426b7de1f3ad208e927008f961dc5945e5aad352d0dfde8ee8",
        ),
        (
            "LiberationSans-Bold.ttf",
            "788abee4c806d660e8aee46689dd8540cd4bb98da03dcc9d171ce3efd99a9173",
        ),
        (
            "LiberationSans-Italic.ttf",
            "e5bae5c4cde31f22142753855f4f8fb86da6ff39955ed3c0a11248b0d16948b0",
        ),
        (
            "LiberationSans-BoldItalic.ttf",
            "698da70fc191cc5f33ad4d6d3fe830fe4624b898ea2e3169955928b7c491f1ee",
        ),
        (
            "LiberationSerif-Regular.ttf",
            "058ea80864aef09a23f45cbec2bb5400bc3dfbdea01c3f10538a21fcb497fb74",
        ),
        (
            "LiberationSerif-Bold.ttf",
            "d754ba427cfe0bca54ae052384baa8f842da5bd6550ad4da024ac441e7a7d5ce",
        ),
        (
            "LiberationSerif-Italic.ttf",
            "0e3dea9f8d613e006ccfa62201f33e265d19167bd0907725c3e145368b04fc2e",
        ),
        (
            "LiberationSerif-BoldItalic.ttf",
            "f17db8af71e24d2066b587546021d4f0b296be389512b658dec3c09affeb11a7",
        ),
    ] {
        let bytes = std::fs::read(folder.join(file)).unwrap();
        assert_eq!(hex::encode(Sha256::digest(&bytes)), expected, "{file}");
    }
}

#[tokio::test]
async fn a_converted_document_keeps_the_page_of_every_block() {
    for case in [
        "text_formatting",
        "lists",
        "page_breaks",
        "four_signatures",
        "heading_moved_to_next_page",
        "list_across_pages",
        "paragraph_across_pages",
        "ten_pages",
    ] {
        let definition = first_layout_definition(case);
        let first = rendered(&tree(&definition)).await;
        let designed = rendered(&tree(&definition.into_designed())).await;
        assert_eq!(first.page_count, designed.page_count, "{case}");
        assert_eq!(first.metadata, designed.metadata, "{case}");
    }
}

#[tokio::test]
async fn a_converted_document_takes_its_last_text_to_the_page_of_the_signatures() {
    let definition = first_layout_definition("signatures_moved_to_next_page");
    let last = definition.body.len() - 1;
    let first = rendered(&tree(&definition)).await;
    let designed = rendered(&tree(&definition.into_designed())).await;
    assert_eq!((first.page_count, designed.page_count), (2, 2));
    assert_eq!(page_of(&first, json!(last)), 1);
    assert_eq!(page_of(&designed, json!(last)), 2);
    assert_eq!(page_of(&designed, json!(last - 1)), 1);
    assert_eq!(page_of(&designed, json!("signatures")), 2);
}

#[test]
fn a_converted_justified_text_keeps_its_lines_without_hyphenation() {
    let definition = DocumentDefinition {
        body: vec![BodyBlock::Paragraph {
            align: Align::Justify,
            content: vec![text(
                &"responsabilidade comercialização international information ".repeat(20),
            )],
        }],
        ..DocumentDefinition::empty()
    };
    let lines = |definition: &DocumentDefinition| {
        page_texts(document_job(&tree(definition), "Nº 0001", false)).unwrap()
    };
    let first = lines(&definition);
    assert!(!first.concat().contains('-'), "{}", first[0]);
    assert_eq!(lines(&definition.into_designed()), first);
}

#[tokio::test]
async fn the_first_layout_is_the_same_after_the_designed_one_in_the_same_process() {
    let definition = first_layout_definition("text_formatting");
    let first = tree(&definition);
    let before = issued(&first).await;
    let designed = issued(&tree(&definition.into_designed())).await;
    assert!(matches!(before, IssueRender::Pdf { .. }));
    assert!(matches!(designed, IssueRender::Pdf { .. }));
    assert!(issued(&first).await == before);
}

#[tokio::test]
async fn the_same_designed_document_issues_the_same_bytes() {
    let definition = parse_any_definition(&reference(StylePreset::Campo, "definition")).unwrap();
    let tree = tree(&definition);
    assert!(issued(&tree).await == issued(&tree).await);
}

#[tokio::test]
async fn a_title_never_stays_alone_at_the_foot_of_a_page_in_any_section_look() {
    for section in SectionLook::ALL {
        let mut moved = false;
        for count in 40..60 {
            let mut body = fillers(count);
            body.push(title("CLÁUSULA"));
            body.push(paragraph("Texto que segue o título."));
            let rendered = rendered(&tree(&with_section(body, *section))).await;
            let heading = page_of(&rendered, json!(count));
            assert_eq!(
                heading,
                page_of(&rendered, json!(count + 1)),
                "{section:?} {count}"
            );
            moved |= heading == 2 && page_of(&rendered, json!(count - 1)) == 1;
        }
        assert!(moved, "{section:?}");
    }
}

#[tokio::test]
async fn a_box_continues_on_the_next_page_and_leaves_the_signatures_whole() {
    let mut body = vec![title("CLÁUSULA")];
    body.extend(fillers(60));
    let definition = DocumentDefinition {
        signatures: Some(vec![SignatureLine {
            label: vec![PlainInline::Text("VENDEDOR".to_string())],
            caption: Vec::new(),
        }]),
        ..styled(body, |design| design.style = StylePreset::Campo.style())
    };
    let rendered = rendered(&tree(&definition)).await;
    assert_eq!(rendered.page_count, 2);
    assert_eq!(page_of(&rendered, json!(0)), 1);
    assert_eq!(page_of(&rendered, json!(60)), 2);
    assert_eq!(page_of(&rendered, json!("signatures")), 2);
    for page in &rendered.svg_pages {
        assert!(page.contains("stroke=\"#1f6b3a\""));
    }
}

fn dated(count: usize, design: DocumentDesign) -> DocumentDefinition {
    let mut body = vec![title("CLÁUSULA")];
    body.extend(fillers(count));
    body.push(BodyBlock::Paragraph {
        align: Align::Right,
        content: vec![text("Rio Verde, 21 de dezembro de 2026.")],
    });
    DocumentDefinition {
        body,
        signatures: Some(vec![SignatureLine {
            label: vec![PlainInline::Text("VENDEDOR".to_string())],
            caption: Vec::new(),
        }]),
        design: Some(design),
        ..DocumentDefinition::empty()
    }
}

#[tokio::test]
async fn the_place_and_date_stay_with_the_signatures_in_every_style() {
    for preset in StylePreset::ALL {
        let design = DocumentDesign {
            style: preset.style(),
            ..DocumentDesign::CLASSICO
        };
        let mut moved = false;
        for count in 20..50 {
            let rendered = rendered(&tree(&dated(count, design.clone()))).await;
            let date = page_of(&rendered, json!(count + 1));
            assert_eq!(
                date,
                page_of(&rendered, json!("signatures")),
                "{preset:?} {count}"
            );
            moved |= date == 2 && page_of(&rendered, json!(count - 1)) == 1;
        }
        assert!(moved, "{preset:?}");
    }
}

fn ending(count: usize, last: BodyBlock, date: bool, preset: &StylePreset) -> DocumentDefinition {
    let mut definition = dated(
        count,
        DocumentDesign {
            style: preset.style(),
            ..DocumentDesign::CLASSICO
        },
    );
    let place_and_date = definition.body.pop();
    definition.body.push(title("CLÁUSULA FINAL"));
    definition.body.push(last);
    definition.body.extend(place_and_date.filter(|_| date));
    definition
}

fn last_texts() -> [(BodyBlock, bool); 3] {
    let paragraph = |repeated: usize| BodyBlock::Paragraph {
        align: Align::Justify,
        content: vec![text(&format!(
            "PRIMEIRA {}ULTIMA.",
            "palavra do texto da cláusula final ".repeat(repeated)
        ))],
    };
    let items = ["PRIMEIRA obrigação;", "segunda obrigação;", "ULTIMA."];
    let list = BodyBlock::List {
        style: ListStyle::Numbered,
        align: Align::Left,
        items: items.map(|item| vec![text(item)]).to_vec(),
    };
    [(paragraph(4), true), (paragraph(30), false), (list, false)]
}

#[test]
fn the_page_of_the_signatures_holds_the_end_of_the_text() {
    for preset in StylePreset::ALL {
        for (last, whole) in last_texts() {
            let mut split = false;
            let mut alone = false;
            for count in 12..52 {
                let definition = ending(count, last.clone(), count % 2 == 0, preset);
                let pages = page_texts(document_job(&tree(&definition), "Nº 0001", false)).unwrap();
                let page = |word: &str| pages.iter().position(|page| page.contains(word)).unwrap();
                let place = format!("{preset:?} {count} {last:?}");
                assert_eq!(page("ULTIMA"), page("VENDEDOR"), "{place}");
                let first = page("PRIMEIRA");
                assert!(!whole || first == page("ULTIMA"), "{place}");
                split |= first < page("VENDEDOR");
                alone |= page("CLÁUSULA FINAL") == 1;
            }
            assert!(alone, "{preset:?} {last:?}");
            assert!(whole || split, "{preset:?} {last:?}");
        }
    }
}

#[test]
fn the_room_kept_for_the_signatures_leaves_no_gap_after_the_text() {
    for preset in StylePreset::ALL {
        for (last, _) in last_texts() {
            let pages = spans(&ending(1, last, true, preset));
            let top = |word: &str| {
                let span = pages[0].iter().find(|span| span.text.contains(word));
                span.unwrap_or_else(|| panic!("{word}")).top
            };
            let (end, date, signature) = (top("ULTIMA"), top("Rio Verde"), top("VENDEDOR"));
            assert!(
                (18.5..45.0).contains(&(date - end)),
                "{preset:?} {end} {date}"
            );
            assert!(
                (40.0..90.0).contains(&(signature - date)),
                "{preset:?} {date} {signature}"
            );
        }
    }
}

#[test]
fn the_box_ends_before_the_place_and_date() {
    let design = DocumentDesign {
        style: StylePreset::Campo.style(),
        ..DocumentDesign::CLASSICO
    };
    let DocumentTree::Designed(tree) = tree(&dated(2, design)) else {
        panic!("the first layout");
    };
    let json = designed_tree_json(&tree);
    let blocks = json["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0]["type"], "section");
    assert_eq!(blocks[0]["blocks"].as_array().unwrap().len(), 3);
    assert_eq!(blocks[1]["index"], 3);
    assert_eq!(blocks[1]["closing"], true);
}

#[test]
fn punctuation_never_passes_the_right_margin() {
    for font in DocumentFont::ALL {
        for align in [Align::Right, Align::Justify] {
            let content = vec![text(&"um, dois. três, quatro; ".repeat(60))];
            let body = vec![BodyBlock::Paragraph { align, content }];
            let definition = styled(body, |design| design.style.font = *font);
            for span in spans(&definition).iter().flatten() {
                assert!(span.right < RIGHT_EDGE + 0.1, "{font:?} {align:?} {span:?}");
            }
        }
    }
}

#[tokio::test]
async fn the_spacing_changes_how_much_fits_on_a_page() {
    let mut last = 0;
    for spacing in [Spacing::Compact, Spacing::Normal, Spacing::Wide] {
        let definition = styled(vec![paragraph("a"); 600], |design| {
            design.style.spacing = spacing
        });
        let pages = rendered(&tree(&definition)).await.page_count;
        assert!(pages > last, "{spacing:?}: {pages} after {last}");
        last = pages;
    }
}

#[tokio::test]
async fn more_pages_than_the_revision_admits_are_too_long() {
    let definition = styled(vec![paragraph("a"); 740], |design| {
        design.style.spacing = Spacing::Wide
    });
    let tree = tree(&definition);
    let limit = tree.revision().limits().pages as usize;
    let IssueRender::TooLong { page_count } = issued(&tree).await else {
        panic!("issued");
    };
    assert!(page_count > limit, "{page_count}");
}

fn table(look: TableLook, widths: &[u32], rows: Vec<Vec<Vec<Inline>>>) -> TableBlock {
    TableBlock {
        look,
        header_row: true,
        columns: widths
            .iter()
            .map(|width| TableColumn {
                width: *width,
                align: Align::Left,
            })
            .collect(),
        rows,
    }
}

fn cells(values: &[&str]) -> Vec<Vec<Inline>> {
    values.iter().map(|value| vec![text(value)]).collect()
}

fn squeezed(spans: &[TextSpan]) -> String {
    let text: String = spans.iter().map(|span| span.text.as_str()).collect();
    text.split_whitespace().collect()
}

fn spans(definition: &DocumentDefinition) -> Vec<Vec<TextSpan>> {
    page_spans(document_job(&tree(definition), "Nº 0001", false)).unwrap()
}

#[test]
fn the_header_row_is_repeated_on_every_page_in_every_look() {
    for look in TableLook::ALL {
        let mut rows = vec![cells(&["Item", "Informação"])];
        rows.extend((0..60).map(|index| cells(&[&format!("Linha {index}"), "Valor da linha"])));
        let definition = styled(vec![BodyBlock::Table(table(*look, &[1, 2], rows))], |_| {});
        let pages = page_texts(document_job(&tree(&definition), "Nº 0001", false)).unwrap();
        assert!(pages.len() > 1, "{look:?}");
        for page in &pages {
            assert!(
                page.starts_with("Item Informação\nLinha "),
                "{look:?}\n{page}"
            );
        }
        for index in 0..60 {
            let line = format!("Linha {index} Valor da linha");
            let found = pages.iter().flat_map(|page| page.lines());
            assert_eq!(
                found.filter(|found| **found == line).count(),
                1,
                "{look:?} {index}"
            );
        }
    }
}

#[test]
fn no_long_word_passes_the_margins_of_the_page() {
    for font in DocumentFont::ALL {
        for look in TableLook::ALL {
            let rows = vec![cells(&["Nome", NAME, "Outro"]), cells(&["a", NAME, "b"])];
            let list = BodyBlock::List {
                style: ListStyle::Numbered,
                align: Align::Left,
                items: vec![vec![text(&NAME.replace(' ', "").repeat(2))]],
            };
            let line = SignatureLine {
                label: vec![PlainInline::Text("VENDEDORA".repeat(4))],
                caption: vec![PlainInline::Text(NAME.to_string())],
            };
            let definition = DocumentDefinition {
                signatures: Some(vec![line; 4]),
                ..styled(
                    vec![
                        title(&NAME.replace(' ', "")),
                        paragraph(&NAME.replace(' ', "")),
                        list,
                        BodyBlock::Table(table(*look, &[2, 1, 2], rows)),
                    ],
                    |design| {
                        design.style = StylePreset::Campo.style();
                        design.style.font = *font;
                    },
                )
            };
            for span in spans(&definition).iter().flatten() {
                assert!(
                    span.left > LEFT_EDGE - 0.1 && span.right < RIGHT_EDGE + 0.1,
                    "{font:?} {look:?} {span:?}"
                );
            }
        }
    }
}

#[test]
fn a_long_word_wraps_inside_a_narrow_cell_with_every_character() {
    for font in DocumentFont::ALL {
        let rows = vec![cells(&["a", NAME, "b"])];
        let block = TableBlock {
            header_row: false,
            ..table(TableLook::Grid, &[2, 1, 2], rows)
        };
        let definition = styled(vec![BodyBlock::Table(block)], |design| {
            design.style.font = *font;
        });
        let page = spans(&definition).remove(0);
        let last_cell = page.iter().find(|span| span.text == "b").unwrap().left;
        let column = LEFT_EDGE + (RIGHT_EDGE - LEFT_EDGE) * 2.0 / 5.0;
        let name: Vec<TextSpan> = page
            .into_iter()
            .filter(|span| span.left > column && span.left < last_cell - 0.1 && span.top < 700.0)
            .collect();
        assert!(name.iter().all(|span| span.right < last_cell), "{font:?}");
        assert_eq!(squeezed(&name), NAME.replace(' ', ""), "{font:?}");
    }
}

#[test]
fn ordinary_values_come_out_as_they_were_typed_in_a_paragraph_and_in_a_cell() {
    let values = [
        "Maria Aparecida de Souza",
        "529.982.247-25",
        "12.345.678/0001-95",
        "Rua das Flores, 120, Centro",
        "R$ 99.999,00",
    ];
    for font in DocumentFont::ALL {
        for value in values {
            let rows = vec![cells(&["Campo", "Valor"]), cells(&["x", value])];
            let definition = styled(
                vec![
                    paragraph(value),
                    BodyBlock::Table(table(TableLook::Lines, &[1, 1], rows)),
                ],
                |design| design.style.font = *font,
            );
            let text = page_texts(document_job(&tree(&definition), "Nº 0001", false)).unwrap();
            assert_eq!(text[0].matches(value).count(), 2, "{font:?}\n{}", text[0]);
            assert!(!text[0].contains('\u{200b}'));
        }
    }
}

#[test]
fn a_row_that_fits_on_a_page_is_never_split() {
    let tall = |index: usize| {
        let lines = (0..6).flat_map(|line| [text(&format!("r{index}l{line}")), Inline::LineBreak]);
        vec![vec![text(&format!("Linha {index}"))], lines.collect()]
    };
    let mut rows = vec![cells(&["Item", "Informação"])];
    rows.extend((0..30).map(tall));
    let definition = styled(
        vec![BodyBlock::Table(table(TableLook::Bands, &[1, 1], rows))],
        |_| {},
    );
    let pages = page_texts(document_job(&tree(&definition), "Nº 0001", false)).unwrap();
    assert!(pages.len() > 2);
    for index in 0..30 {
        let found = pages
            .iter()
            .filter(|page| (0..6).any(|line| page.contains(&format!("r{index}l{line}"))));
        assert_eq!(found.count(), 1, "row {index}");
    }
}

#[test]
fn a_row_taller_than_a_page_continues_on_the_next_one() {
    let tall = (0..120).flat_map(|line| [text(&format!("linha{line}.")), Inline::LineBreak]);
    let rows = vec![
        cells(&["Item", "Informação"]),
        vec![vec![text("Itens")], tall.collect()],
        cells(&["Depois", "Fim"]),
    ];
    let definition = styled(
        vec![BodyBlock::Table(table(TableLook::Grid, &[1, 2], rows))],
        |_| {},
    );
    let pages = page_texts(document_job(&tree(&definition), "Nº 0001", false)).unwrap();
    assert!(pages.len() > 2, "{}", pages.len());
    let printed = pages.concat();
    for line in 0..120 {
        assert!(printed.contains(&format!("linha{line}.")), "{line}");
    }
    assert!(pages.last().unwrap().contains("Depois Fim"));
}

#[tokio::test]
async fn the_preview_names_the_fields_whose_widest_value_does_not_fit_the_column() {
    let variable = |key| {
        vec![Inline::Variable {
            key,
            marks: Marks::default(),
        }]
    };
    let narrow = |widths: &'static [u32]| {
        let mut row = vec![
            variable(VariableKey::CompanyDocument),
            variable(VariableKey::DateToday),
            variable(VariableKey::CompanyName),
        ];
        row.extend(vec![Vec::new(); widths.len() - row.len()]);
        let rows = vec![vec![Vec::new(); widths.len()], row];
        styled(
            vec![
                title("Quadro"),
                BodyBlock::Table(table(TableLook::Lines, widths, rows)),
            ],
            |_| {},
        )
    };
    let renderer = DocumentRenderer::new(typesetter());
    const DOCUMENT: &str = "body.1.rows.1.0.content.0";
    let cases: [(&'static [u32], &[&str], &[&str]); 4] = [
        (&[2, 1, 1], &[], &[]),
        (&[1, 1, 1], &[], &[DOCUMENT]),
        (&[1, 1, 1, 1, 1], &[DOCUMENT], &[DOCUMENT]),
        (
            &[1, 1, 1, 1, 1, 12],
            &[DOCUMENT, "body.1.rows.1.1.content.0"],
            &[DOCUMENT],
        ),
    ];
    for (widths, narrow_columns, tight_columns) in cases {
        let permit = renderer
            .permit(Uuid::now_v7(), RenderWait::Preview)
            .await
            .unwrap();
        let preview = renderer
            .preview(permit, &tree(&narrow(widths)), "Nº ____")
            .await
            .unwrap();
        assert_eq!(preview.narrow_columns, narrow_columns, "{widths:?}");
        assert_eq!(preview.tight_columns, tight_columns, "{widths:?}");
    }
}

fn header(title: &str, subtitle: Option<&str>) -> Option<DocumentHeader> {
    Some(DocumentHeader {
        logo: HeaderLogo::None,
        title: title.to_string(),
        subtitle: subtitle.map(str::to_string),
    })
}

#[test]
fn the_header_prints_above_the_text_on_the_first_page_only() {
    let body = vec![
        paragraph("Primeiro parágrafo."),
        BodyBlock::PageBreak,
        paragraph("Outro."),
    ];
    let long = "TÍTULO COMPRIDO ".repeat(4);
    let definition = styled(body, |design| {
        design.header = header(long.trim(), Some("Safra 2026/2027"));
    });
    let pages = page_texts(document_job(&tree(&definition), "Nº 0001", false)).unwrap();
    assert_eq!(pages.len(), 2);
    let (before, _) = pages[0].split_once("Primeiro parágrafo.").unwrap();
    assert_eq!(before.matches("COMPRIDO").count(), 4);
    assert!(before.lines().count() > 2 && before.contains("Safra 2026/2027"));
    assert!(pages[1].starts_with("Outro."), "{}", pages[1]);
}

fn with_footer_lines(body: Vec<BodyBlock>, font: DocumentFont, lines: &[&str]) -> DocumentTree {
    let definition = styled(body, |design| design.style.font = font);
    let DocumentTree::Designed(tree) = tree(&definition) else {
        panic!("the first layout");
    };
    let run = |line: &&str| {
        vec![Run::Text {
            text: line.to_string(),
            bold: false,
            italic: false,
            underline: false,
            highlight: false,
        }]
    };
    DocumentTree::Designed(tree.with_footer(lines.iter().map(run).collect()))
}

#[test]
fn the_footer_with_every_item_at_its_longest_never_covers_the_text() {
    let word = "B".repeat(60);
    let name = format!("{word} {}", "Fazenda ".repeat(7));
    let address = format!("{word} {}", "Rua Exemplo ".repeat(12));
    let numbers = "CPF/CNPJ: 12.345.678/0001-95 · Inscrição estadual: 10.123.456-7";
    let typed = "Telefone (64) 3000-0000 ".repeat(5);
    let lines = [name.trim(), numbers, address.trim(), typed.trim()];
    for font in DocumentFont::ALL {
        let tree = with_footer_lines(fillers(120), *font, &lines);
        let pages = page_spans(document_job(&tree, "Nº 0001", false)).unwrap();
        assert!(pages.len() > 2);
        for spans in pages {
            let text_foot = spans
                .iter()
                .filter(|span| span.text.starts_with("Linha"))
                .map(|span| span.top)
                .fold(0.0, f64::max);
            let footer: Vec<TextSpan> = spans
                .iter()
                .filter(|span| span.top > text_foot + 0.1)
                .cloned()
                .collect();
            let printed = squeezed(&footer);
            for line in lines {
                assert!(printed.contains(&line.replace(' ', "")), "{font:?} {line}");
            }
            assert!(printed.contains("Nº0001Página"), "{font:?} {printed}");
            let first = footer.iter().map(|span| span.top).fold(f64::MAX, f64::min);
            let last = footer.iter().map(|span| span.top).fold(0.0, f64::max);
            assert!(first - text_foot > 11.0, "{font:?}");
            assert!(last < (297.0 - 9.0) / 25.4 * 72.0, "{font:?}");
            assert!(first > (297.0 - 45.0) / 25.4 * 72.0, "{font:?} {first}");
            assert!(footer.iter().all(|span| span.right < RIGHT_EDGE + 0.1));
        }
    }
}

#[test]
fn the_footer_of_the_builder_preview_names_the_items_of_the_company() {
    let definition = styled(vec![paragraph("Texto.")], |design| {
        design.footer = Some(DocumentFooter {
            company: vec![FooterCompanyItem::Name],
            text: Some("Telefone (64) 3000-0000".to_string()),
        });
    });
    let pages = page_texts(document_job(&tree(&definition), "Nº 0001", true)).unwrap();
    assert_eq!(
        pages,
        ["Texto.\n[Empresa › Nome]\nTelefone (64) 3000-0000\nNº 0001 Página 1 de 1"]
    );
}

#[tokio::test]
async fn the_preview_answers_the_first_block_that_begins_on_each_page() {
    let mut rows = vec![cells(&["Item", "Informação"])];
    rows.extend((0..150).map(|index| cells(&[&format!("Linha {index}"), "Valor"])));
    let definition = DocumentDefinition {
        signatures: Some(vec![SignatureLine {
            label: vec![PlainInline::Text("VENDEDOR".to_string())],
            caption: Vec::new(),
        }]),
        ..styled(
            vec![
                paragraph("Texto."),
                BodyBlock::Table(table(TableLook::Bands, &[1, 2], rows)),
                BodyBlock::PageBreak,
                paragraph("Outro."),
                BodyBlock::PageBreak,
            ],
            |design| design.header = header("Contrato", None),
        )
    };
    let renderer = DocumentRenderer::new(typesetter());
    let permit = renderer
        .permit(Uuid::now_v7(), RenderWait::Preview)
        .await
        .unwrap();
    let preview = renderer
        .preview(permit, &tree(&definition), "Nº ____")
        .await
        .unwrap();
    let starts: Vec<Option<&str>> = preview.page_starts.iter().map(Option::as_deref).collect();
    assert_eq!(starts.len(), preview.page_count);
    assert!(starts.len() > 4, "{starts:?}");
    let (table_pages, rest) = starts.split_at(starts.len() - 2);
    assert_eq!(table_pages[0], Some("body.0"));
    assert!(table_pages[1..].iter().all(Option::is_none), "{starts:?}");
    assert_eq!(rest, [Some("body.3"), Some("signatures")]);
}

#[tokio::test]
#[cfg_attr(debug_assertions, ignore = "the 3 s cap holds in release builds")]
async fn the_worst_cases_of_tables_and_long_words_render_under_the_compile_cap() {
    let grid = |rows: usize, columns: usize, value: &str| {
        BodyBlock::Table(TableBlock {
            header_row: true,
            ..table(
                TableLook::Grid,
                &vec![1; columns],
                vec![vec![vec![text(value)]; columns]; rows],
            )
        })
    };
    let narrow = |rows: usize, words: usize| {
        let letter = |index: usize| char::from(b'a' + (index % 26) as u8);
        let mut index = 0;
        let mut cell = || {
            let text_of_cell: String = (0..words)
                .flat_map(|_| {
                    index += 1;
                    [letter(index), letter(index / 26), letter(index / 676), ' ']
                })
                .collect();
            vec![text(&text_of_cell)]
        };
        let mut tables = Vec::new();
        for _ in 0..2 {
            let rows = (0..rows)
                .map(|_| {
                    let mut row: Vec<_> = (0..5).map(|_| cell()).collect();
                    row.push(vec![text("a")]);
                    row
                })
                .collect();
            tables.push(BodyBlock::Table(TableBlock {
                header_row: false,
                ..table(TableLook::Grid, &[1, 1, 1, 1, 1, 30], rows)
            }));
        }
        tables
    };
    let mut failed = Vec::new();
    for (name, body) in [
        ("many narrow cells of distinct short words", narrow(33, 26)),
        ("long narrow cells of distinct short words", narrow(10, 125)),
        (
            "400 cells",
            vec![grid(33, 6, "palavra comum em uma célula"); 2],
        ),
        ("400 long words", vec![grid(33, 6, &"W".repeat(75)); 2]),
        ("one word", vec![paragraph(&"W".repeat(59_000))]),
        (
            "many long words",
            vec![paragraph(&format!("{} ", "W".repeat(480)).repeat(120))],
        ),
        (
            "many texts of one long word",
            vec![paragraph(&"W".repeat(480)); 105],
        ),
        (
            "many ordinary words",
            vec![paragraph(&"desenvolvimentista ".repeat(3_100))],
        ),
    ] {
        let tree = tree(&with_section(body, SectionLook::Boxed));
        let renderer = DocumentRenderer::new(Typesetter::new(DEFAULT_CONCURRENCY).unwrap());
        let permit = renderer
            .permit(Uuid::now_v7(), RenderWait::Preview)
            .await
            .unwrap();
        let started = std::time::Instant::now();
        let preview = renderer.preview(permit, &tree, "Nº ____").await;
        println!("{name}: {:?}", started.elapsed());
        if let Err(failure) = preview {
            failed.push((name, failure));
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[tokio::test]
#[cfg_attr(debug_assertions, ignore = "the 3 s cap holds in release builds")]
async fn the_worst_cases_of_boxed_sections_render_under_the_compile_cap() {
    let mut one_box = vec![title("CLÁUSULA")];
    one_box.push(paragraph(&"palavra ".repeat(6_200)));
    let mut many_boxes = Vec::new();
    for index in 0..320 {
        many_boxes.push(title(&format!("{index}")));
        many_boxes.push(paragraph("a"));
    }
    let one_word = vec![title("CLÁUSULA"), paragraph(&"W".repeat(58_000))];
    let mut one_long_box = vec![title("CLÁUSULA")];
    one_long_box.extend((0..700).map(|_| paragraph("a")));
    let mut failed = Vec::new();
    for (name, body) in [
        ("one box", one_box),
        ("many boxes", many_boxes),
        ("one box of many paragraphs", one_long_box),
        ("one long word before the signatures", one_word),
    ] {
        let mut definition = with_section(body, SectionLook::Boxed);
        definition.signatures = dated(0, DocumentDesign::CLASSICO).signatures;
        let tree = tree(&definition);
        let renderer = DocumentRenderer::new(Typesetter::new(DEFAULT_CONCURRENCY).unwrap());
        let permit = renderer
            .permit(Uuid::now_v7(), RenderWait::Preview)
            .await
            .unwrap();
        let started = std::time::Instant::now();
        let preview = renderer.preview(permit, &tree, "Nº ____").await;
        println!("{name}: {:?}", started.elapsed());
        if let Err(failure) = preview {
            failed.push((name, failure));
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

const PIXELS_PER_PT: f64 = 2.0;
const PHOTO_ID: Uuid = Uuid::from_u128(11);

async fn magenta(width: u32, height: u32, purpose: ImagePurpose) -> PrintImage {
    let mut png = Cursor::new(Vec::new());
    RgbImage::from_pixel(width, height, Rgb([255, 0, 255]))
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
    print_image(png.into_inner().into(), purpose).await.unwrap()
}

fn drawn(width_mm: u32, align: Align) -> BodyBlock {
    BodyBlock::Image(ImageBlock {
        image_id: PHOTO_ID,
        width_mm,
        align,
    })
}

fn with_photo(definition: &DocumentDefinition, image: PageImage) -> DocumentTree {
    let images = PageImages {
        body: vec![(PHOTO_ID, image)],
        ..PageImages::default()
    };
    tree(definition).with_images(images)
}

/// The left, top, right and bottom of the magenta in each page, in points.
fn painted(tree: &DocumentTree) -> Vec<Option<[f64; 4]>> {
    let job = document_job(tree, "Nº 0001", false);
    let pages = render_png(job, PIXELS_PER_PT).unwrap();
    pages
        .iter()
        .map(|page| {
            let page = image::load_from_memory(page).unwrap().into_rgb8();
            let mut found: Option<[u32; 4]> = None;
            for (x, y, Rgb([red, green, blue])) in page.enumerate_pixels() {
                if *red > 200 && *green < 60 && *blue > 200 {
                    let [left, top, right, bottom] = found.unwrap_or([x, y, x, y]);
                    found = Some([left.min(x), top.min(y), right.max(x), bottom.max(y)]);
                }
            }
            found.map(|[left, top, right, bottom]| {
                [left, top, right + 1, bottom + 1].map(|side| f64::from(side) / PIXELS_PER_PT)
            })
        })
        .collect()
}

fn assert_near(value: f64, expected: f64, name: &str) {
    assert!(
        (value - expected).abs() < 1.6,
        "{name}: {value}, not {expected}"
    );
}

#[tokio::test]
async fn an_image_has_the_width_chosen_and_the_alignment_and_never_leaves_its_section() {
    let [print, _] = pages_of(&magenta(90, 60, ImagePurpose::Image).await);
    let width = 60.0 / 25.4 * 72.0;
    for (align, left) in [
        (Align::Left, LEFT_EDGE),
        (Align::Center, (LEFT_EDGE + RIGHT_EDGE - width) / 2.0),
        (Align::Right, RIGHT_EDGE - width),
    ] {
        let definition = with_section(vec![drawn(60, align)], SectionLook::Plain);
        let pages = painted(&with_photo(&definition, print.clone()));
        let [x, top, right, bottom] = pages[0].unwrap();
        assert_near(x, left, "left");
        assert_near(right - x, width, "width");
        assert_near(bottom - top, width * 2.0 / 3.0, "height");
    }

    let body = vec![title("CLÁUSULA"), drawn(160, Align::Center)];
    let boxed = with_section(body, SectionLook::Boxed);
    let [left, top, right, bottom] = painted(&with_photo(&boxed, print))[0].unwrap();
    assert!(left > LEFT_EDGE && right < RIGHT_EDGE, "{left} {right}");
    assert_near(bottom - top, (right - left) * 2.0 / 3.0, "height");
}

#[tokio::test]
async fn an_image_stays_whole_on_one_page_even_when_it_is_taller_than_it() {
    let [tall, _] = pages_of(&magenta(200, 1_600, ImagePurpose::Image).await);
    let [wide, _] = pages_of(&magenta(90, 60, ImagePurpose::Image).await);
    for (image, width_mm, ratio) in [(tall, 160, 8.0), (wide, 160, 2.0 / 3.0)] {
        for before in [0, 30] {
            let mut body = fillers(before);
            body.push(drawn(width_mm, Align::Left));
            let definition = with_section(body, SectionLook::Plain);
            let pages: Vec<[f64; 4]> = painted(&with_photo(&definition, image.clone()))
                .into_iter()
                .flatten()
                .collect();
            assert_eq!(pages.len(), 1);
            let [left, top, right, bottom] = pages[0];
            assert!(top > 0.0 && bottom < 842.0 - 40.0, "{top} {bottom}");
            assert_near(right - left, (bottom - top) / ratio, "width");
        }
    }
}

fn logo_header(logo: HeaderLogo) -> DocumentDefinition {
    let body = vec![
        paragraph("Primeiro parágrafo."),
        BodyBlock::PageBreak,
        paragraph("Outro."),
    ];
    styled(body, |design| {
        design.header = Some(DocumentHeader {
            logo,
            title: "Contrato".to_string(),
            subtitle: None,
        });
    })
}

#[tokio::test]
async fn the_logo_keeps_its_proportions_up_to_45_by_18_mm_on_the_first_page_only() {
    for (width, height, printed) in [
        (600, 100, (127.56, 21.26)),
        (300, 300, (51.02, 51.02)),
        (300, 600, (25.51, 51.02)),
        (60, 10, (127.56, 21.26)),
    ] {
        let [logo, _] = pages_of(&magenta(width, height, ImagePurpose::Logo).await);
        let images = PageImages {
            logo: PageLogo::Printed(logo),
            ..PageImages::default()
        };
        let tree = tree(&logo_header(HeaderLogo::Company)).with_images(images);
        let pages = painted(&tree);
        let [left, top, right, bottom] = pages[0].unwrap();
        assert_near(left, LEFT_EDGE, "left");
        assert_near(right - left, printed.0, "width");
        assert_near(bottom - top, printed.1, "height");
        assert_eq!(pages[1..], [None]);
    }
}

#[tokio::test]
async fn the_title_starts_right_after_the_logo_or_at_the_margin_without_one() {
    let place = |logo: PageLogo, source: HeaderLogo| {
        let images = PageImages {
            logo,
            ..PageImages::default()
        };
        let tree = tree(&logo_header(source)).with_images(images);
        let pages = page_spans(document_job(&tree, "Nº 0001", false)).unwrap();
        let title = pages[0].iter().find(|span| span.text.contains("Contrato"));
        title.map(|span| (span.left, span.top)).unwrap()
    };
    for (width, printed) in [(300, 51.02), (150, 25.51), (1_200, 127.56)] {
        let [logo, _] = pages_of(&magenta(width, 300, ImagePurpose::Logo).await);
        let (left, _) = place(PageLogo::Printed(logo), HeaderLogo::Company);
        assert_near(left, LEFT_EDGE + printed + 12.0, "title");
    }
    let without = place(PageLogo::default(), HeaderLogo::None);
    assert_near(without.0, LEFT_EDGE, "title");
    for source in [HeaderLogo::Company, HeaderLogo::Template(None)] {
        assert_eq!(place(PageLogo::Empty, source), without);
    }
}

#[test]
fn a_document_without_its_images_fails_instead_of_leaving_a_hole() {
    for definition in [
        with_section(vec![drawn(60, Align::Left)], SectionLook::Plain),
        logo_header(HeaderLogo::Company),
        logo_header(HeaderLogo::Template(Some(PHOTO_ID))),
    ] {
        assert!(page_texts(document_job(&tree(&definition), "Nº 0001", false)).is_err());
    }
}

#[tokio::test]
async fn the_preview_file_and_the_print_file_give_the_same_pages() {
    let made = printed(1_500, 1_000, ImagePurpose::Image).await;
    let mut body = fillers(20);
    body.extend([
        drawn(160, Align::Center),
        paragraph("Depois."),
        drawn(90, Align::Right),
    ]);
    body.extend(fillers(30));
    let definition = with_section(body, SectionLook::Boxed);
    let mut seen = Vec::new();
    for image in pages_of(&made) {
        let tree = with_photo(&definition, image);
        let texts = page_texts(document_job(&tree, "Nº 0001", false)).unwrap();
        seen.push((rendered(&tree).await.metadata, texts));
    }
    assert!(seen[0].1.len() > 1);
    assert_eq!(seen[0], seen[1]);
}

#[tokio::test]
async fn a_document_with_images_issues_the_same_bytes_each_time() {
    let [print, _] = pages_of(&printed(600, 400, ImagePurpose::Image).await);
    let definition = with_section(vec![drawn(100, Align::Left)], SectionLook::Plain);
    let tree = with_photo(&definition, print);
    assert_eq!(issued(&tree).await, issued(&tree).await);
}

/// The most and heaviest images a definition admits, with the company's logo.
async fn heaviest(transparent: bool) -> DocumentTree {
    let [logo, _] = pages_of(&printed(600, 600, ImagePurpose::Logo).await);
    let mut images = PageImages {
        logo: PageLogo::Printed(logo),
        ..PageImages::default()
    };
    let mut body = Vec::new();
    let mut bytes = 0;
    for index in 0..10_u8 {
        let file = if transparent {
            see_through(1_600, 1_600, index)
        } else {
            picture(1_600, 1_600, index * 20)
        };
        let made = print_image(file.into(), ImagePurpose::Image).await.unwrap();
        let [print, _] = pages_of(&made);
        if bytes + print.file.len() > MAX_FILE_BYTES - PRINT_BYTES {
            break;
        }
        bytes += print.file.len();
        let id = Uuid::from_u128(100 + u128::from(index));
        images.body.push((id, print));
        body.push(BodyBlock::Image(ImageBlock {
            image_id: id,
            width_mm: 160,
            align: Align::Center,
        }));
        body.push(paragraph(&"palavra ".repeat(100)));
    }
    println!("{} images of {bytes} bytes", images.body.len());
    let mut definition = logo_header(HeaderLogo::Company);
    definition.body = body;
    tree(&definition).with_images(images)
}

#[tokio::test]
#[cfg_attr(debug_assertions, ignore = "the 3 s cap holds in release builds")]
async fn the_worst_cases_of_images_render_under_the_compile_cap() {
    for transparent in [false, true] {
        let tree = heaviest(transparent).await;
        let renderer = DocumentRenderer::new(Typesetter::new(DEFAULT_CONCURRENCY).unwrap());
        let permit = renderer
            .permit(Uuid::now_v7(), RenderWait::Issue)
            .await
            .unwrap();
        let at = Utc.with_ymd_and_hms(2026, 12, 21, 13, 0, 0).unwrap();
        let started = std::time::Instant::now();
        let issued = renderer
            .issue(permit, &tree, "Nº 0001", Uuid::from_u128(71), at)
            .await;
        println!("transparent {transparent}: {:?}", started.elapsed());
        let pages = match issued {
            Ok(IssueRender::Pdf { page_count, .. }) => page_count,
            Ok(IssueRender::TooLong { page_count }) => panic!("{page_count} pages"),
            Err(failure) => panic!("{failure:?}"),
        };
        assert!(pages <= 10);
    }
}
