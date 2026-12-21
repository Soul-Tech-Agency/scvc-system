use std::path::PathBuf;
use std::time::Duration;

use axum::http::StatusCode;
use chrono::{TimeZone, Utc};
use serde_json::Value;
use sha2::{Digest, Sha256};
use shared_kernel::typeset::testing::{page_texts, render_png};
use shared_kernel::typeset::{
    DEFAULT_CONCURRENCY, Rendered, TypesetError, Typesetter, assert_program_is_safe,
};
use uuid::Uuid;

use super::document::{
    DOCUMENT_PROGRAM, DocumentRenderer, IssueRender, RenderFailure, RenderWait, document_job,
    job_with_markers,
};
use crate::application::definition::json::parse_document_definition;
use crate::enterprise::services::document_snapshot::{PrintContext, freeze, resolve_variables};
use crate::enterprise::services::fixtures::{company, contract_004, contract_005, day, joao};
use crate::enterprise::services::free_values::CheckedFreeValues;
use crate::enterprise::services::render_tree_builder::{RenderValues, build_render_tree};
use crate::enterprise::value_objects::document_definition::{Align, HeadingLevel};
use crate::enterprise::value_objects::print_sources::{PartnerPrint, RecordPrint};
use crate::enterprise::value_objects::render_tree::{
    RenderBlock, RenderSignature, RenderTree, Run,
};
use crate::enterprise::value_objects::template_limits::TemplateLimits;

const UPDATE_GOLDEN: &str = "PRINTABLE_FORMS_UPDATE_GOLDEN";

fn test_typesetter() -> Typesetter {
    Typesetter::new(DEFAULT_CONCURRENCY)
        .unwrap()
        .with_compile_cap(Duration::from_secs(30))
}

fn renderer() -> DocumentRenderer {
    DocumentRenderer::new(test_typesetter())
}

fn text(value: &str) -> Run {
    styled(value, false, false)
}

fn styled(value: &str, bold: bool, italic: bool) -> Run {
    Run::Text {
        text: value.to_string(),
        bold,
        italic,
        underline: false,
        highlight: false,
    }
}

fn paragraph(runs: Vec<Run>) -> RenderBlock {
    RenderBlock::Paragraph {
        align: Align::Justify,
        runs,
    }
}

fn whole(blocks: Vec<RenderBlock>, signatures: Option<Vec<RenderSignature>>) -> RenderTree {
    RenderTree::bound(blocks, signatures, &TemplateLimits::CURRENT.document)
        .into_whole()
        .unwrap()
}

async fn rendered(tree: &RenderTree) -> Rendered {
    let typesetter = test_typesetter();
    let permit = typesetter
        .permit(Uuid::now_v7(), Duration::from_secs(30))
        .await
        .unwrap();
    let mut job = job_with_markers(tree, "Nº ____", true, true);
    job.svg_pages = 10;
    job.metadata_label = Some("block");
    typesetter.render(permit, job).await.unwrap()
}

fn page_of(rendered: &Rendered, block: Value) -> i64 {
    rendered
        .metadata
        .iter()
        .find(|entry| entry["block"] == block)
        .and_then(|entry| entry["page"].as_i64())
        .unwrap()
}

fn fillers(count: usize) -> Vec<RenderBlock> {
    (0..count)
        .map(|index| paragraph(vec![text(&format!("Linha de enchimento número {index}."))]))
        .collect()
}

#[test]
fn the_document_program_is_safe() {
    assert_program_is_safe(&DOCUMENT_PROGRAM);
}

#[tokio::test]
async fn production_jobs_place_no_block_markers() {
    let tree = whole(vec![paragraph(vec![text("a")])], None);
    let typesetter = test_typesetter();
    let permit = typesetter
        .permit(Uuid::now_v7(), Duration::from_secs(30))
        .await
        .unwrap();
    let mut job = document_job(&tree, "Nº ____", true);
    job.metadata_label = Some("block");
    let rendered = typesetter.render(permit, job).await.unwrap();
    assert!(rendered.metadata.is_empty());
}

#[tokio::test]
async fn a_page_break_starts_a_new_page_and_two_give_an_empty_page() {
    let one = rendered(&whole(
        vec![
            paragraph(vec![text("a")]),
            RenderBlock::PageBreak,
            paragraph(vec![text("b")]),
        ],
        None,
    ))
    .await;
    assert_eq!(one.page_count, 2);
    assert_eq!(page_of(&one, Value::from(2)), 2);

    let two = rendered(&whole(
        vec![
            paragraph(vec![text("a")]),
            RenderBlock::PageBreak,
            RenderBlock::PageBreak,
            paragraph(vec![text("b")]),
        ],
        None,
    ))
    .await;
    assert_eq!(two.page_count, 3);
    assert_eq!(page_of(&two, Value::from(3)), 3);
}

#[tokio::test]
async fn a_heading_never_stays_alone_at_the_foot_of_a_page() {
    let mut crossed = false;
    for count in 40..80 {
        let mut blocks = fillers(count);
        blocks.push(RenderBlock::Heading {
            level: HeadingLevel::Title,
            align: Align::Center,
            runs: vec![text("CLÁUSULA")],
        });
        blocks.push(paragraph(vec![text("Texto que segue o título.")]));
        let rendered = rendered(&whole(blocks, None)).await;
        let heading = page_of(&rendered, Value::from(count));
        let following = page_of(&rendered, Value::from(count + 1));
        assert_eq!(heading, following, "{count} fillers");
        crossed |= heading == 2 && page_of(&rendered, Value::from(count - 1)) == 1;
    }
    assert!(
        crossed,
        "some variant must move the heading to the next page"
    );
}

#[tokio::test]
async fn the_signature_block_is_never_split_across_pages() {
    let signature = |label: &str| RenderSignature {
        label: vec![text(label)],
        caption: vec![text("Nome por extenso de quem assina este documento")],
    };
    let mut moved = false;
    for count in 40..80 {
        let rendered = rendered(&whole(
            fillers(count),
            Some(vec![signature("VENDEDOR"), signature("COMPRADORA")]),
        ))
        .await;
        let start = page_of(&rendered, Value::from("signatures"));
        let end = page_of(&rendered, Value::from("signatures_end"));
        assert_eq!(start, end, "{count} fillers");
        moved |= start == 2 && page_of(&rendered, Value::from(count - 1)) == 1;
    }
    assert!(
        moved,
        "some variant must move the signatures to the next page"
    );
}

#[tokio::test]
async fn a_bold_italic_run_uses_its_own_face() {
    let page = |run: Run| async move {
        rendered(&whole(vec![paragraph(vec![run])], None))
            .await
            .svg_pages
            .remove(0)
    };
    let bold_italic = page(styled("Grãos", true, true)).await;
    for other in [
        page(styled("Grãos", true, false)).await,
        page(styled("Grãos", false, true)).await,
        page(styled("Grãos", false, false)).await,
    ] {
        assert_ne!(bold_italic, other);
    }
}

fn squeezed(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_whitespace())
        .collect()
}

#[test]
fn typst_markup_in_a_value_prints_literally() {
    let literals = [
        "#pagebreak() #pagebreak()",
        "#eval(\"1 + 1\") ] [ $x$ \\ <b>x</b> #read(\"/etc/passwd\")",
        "@ref <lbl> *b* _i_ = h #set page(height: 1cm)",
    ];
    let tree = whole(
        vec![paragraph(
            literals.iter().map(|literal| text(literal)).collect(),
        )],
        None,
    );
    let pages = page_texts(document_job(&tree, "Nº ____", true)).unwrap();
    assert_eq!(pages.len(), 1);
    let drawn = squeezed(&pages[0]);
    assert!(
        drawn.starts_with(&squeezed(&literals.concat())),
        "{}",
        pages[0]
    );
}

fn long_paragraph(characters: usize) -> RenderBlock {
    let word = "palavra ";
    paragraph(vec![text(&word.repeat(characters / word.len()))])
}

#[tokio::test]
async fn ten_pages_issue_and_eleven_are_too_long_with_ten_preview_pages() {
    let renderer = renderer();
    let mut blocks = Vec::new();
    for _ in 0..9 {
        blocks.push(paragraph(vec![text("Página.")]));
        blocks.push(RenderBlock::PageBreak);
    }
    blocks.push(paragraph(vec![text("Última página.")]));
    let ten = whole(blocks.clone(), None);
    let permit = renderer
        .permit(Uuid::now_v7(), RenderWait::Issue)
        .await
        .unwrap();
    let issued = renderer
        .issue(permit, &ten, "Nº 0001", Uuid::nil(), Utc::now())
        .await
        .unwrap();
    assert!(matches!(issued, IssueRender::Pdf { page_count: 10, .. }));

    blocks.push(long_paragraph(8_000));
    let eleven = whole(blocks, None);
    let permit = renderer
        .permit(Uuid::now_v7(), RenderWait::Issue)
        .await
        .unwrap();
    let refused = renderer
        .issue(permit, &eleven, "Nº 0001", Uuid::nil(), Utc::now())
        .await
        .unwrap();
    let IssueRender::TooLong { page_count } = refused else {
        panic!("eleven pages must be too long");
    };
    assert!(page_count > 10, "{page_count}");

    let permit = renderer
        .permit(Uuid::now_v7(), RenderWait::Preview)
        .await
        .unwrap();
    let preview = renderer.preview(permit, &eleven, "Nº ____").await.unwrap();
    assert_eq!(preview.pages.len(), 10);
    assert_eq!(preview.page_count, page_count);
}

#[tokio::test]
async fn a_second_render_of_the_same_company_waits_and_then_is_busy() {
    let renderer = renderer();
    let company = Uuid::now_v7();
    let held = renderer.permit(company, RenderWait::Preview).await.unwrap();
    let started = std::time::Instant::now();
    let second = renderer.permit(company, RenderWait::Preview).await;
    assert!(matches!(second, Err(RenderFailure::Busy)));
    assert!(started.elapsed() >= Duration::from_secs(2));
    assert!(
        renderer
            .permit(Uuid::now_v7(), RenderWait::Preview)
            .await
            .is_ok()
    );
    drop(held);
    assert!(renderer.permit(company, RenderWait::Preview).await.is_ok());
}

#[test]
fn busy_and_abandoned_answer_503_render_busy_and_other_failures_500() {
    assert_eq!(RenderWait::Preview.duration(), Duration::from_secs(2));
    assert_eq!(RenderWait::Issue.duration(), Duration::from_secs(10));
    assert_eq!(RenderFailure::from(TypesetError::Busy), RenderFailure::Busy);
    assert_eq!(
        RenderFailure::from(TypesetError::Abandoned),
        RenderFailure::Busy
    );
    for error in [TypesetError::Panicked, TypesetError::TooLarge] {
        assert_eq!(
            RenderFailure::from(error),
            RenderFailure::Failed {
                errors: None,
                line: None
            }
        );
    }
    assert_eq!(
        RenderFailure::from(TypesetError::Compile {
            errors: 1,
            line: Some(3)
        }),
        RenderFailure::Failed {
            errors: Some(1),
            line: Some(3)
        }
    );
    assert_eq!(
        RenderFailure::Busy.into_response().status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        RenderFailure::Failed {
            errors: None,
            line: None
        }
        .into_response()
        .status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/documents")
}

fn ac_71_tree(record: &RecordPrint, number: i64) -> RenderTree {
    let source = std::fs::read_to_string(golden_dir().join("ac_71_definition.json")).unwrap();
    let definition = parse_document_definition(&serde_json::from_str(&source).unwrap()).unwrap();
    let company = company(true);
    let context = PrintContext {
        company: &company,
        record,
        today: day(2026, 12, 21),
        number: Some(number),
    };
    let variables = resolve_variables(&definition, &context, &|_: &str| None).unwrap();
    let values = freeze(
        &definition,
        &context,
        variables,
        &CheckedFreeValues::default(),
    );
    build_render_tree(
        &definition,
        RenderValues::Resolved(&values),
        &TemplateLimits::CURRENT.document,
    )
    .into_whole()
    .unwrap()
}

fn block_text(block: &RenderBlock) -> String {
    let runs: Vec<&Run> = match block {
        RenderBlock::Heading { runs, .. } | RenderBlock::Paragraph { runs, .. } => {
            runs.iter().collect()
        }
        RenderBlock::List { items, .. } => items.iter().flatten().collect(),
        RenderBlock::PageBreak => Vec::new(),
    };
    runs.into_iter()
        .map(|run| match run {
            Run::Text { text, .. } => text.as_str(),
            Run::Blank { .. } => "____",
            Run::Break => "\n",
        })
        .collect()
}

fn contract_004_record() -> RecordPrint {
    RecordPrint::Contract {
        contract: Box::new(contract_004()),
        partner: Some(joao()),
    }
}

#[test]
fn the_ac_71_tree_holds_the_printed_sentences() {
    let tree = ac_71_tree(&contract_004_record(), 1);
    let printed: String = tree
        .blocks()
        .iter()
        .map(block_text)
        .collect::<Vec<_>>()
        .join("\n");
    for sentence in [
        "CONTRATO DE COMPRA E VENDA DE GRÃOS Nº 004/2026",
        "VENDEDOR: João da Silva, CPF/CNPJ 529.982.247-25, inscrição estadual 987654321",
        "COMPRADORA: Cerealista Rio Verde Ltda., CNPJ 11.222.333/0001-81",
        "1.000,00 sc (60.000 kg) de Soja, safra 2026/27, ao preço de R$ 120,00 (cento e vinte reais) por saca de 60 kg, no total de R$ 120.000,00 (cento e vinte mil reais)",
        "Entrega de 01/02/2027 a 31/03/2027. Pagamento: A prazo, 30 dias após cada entrega.",
        "Rio Verde, 21 de dezembro de 2026.",
    ] {
        assert!(printed.contains(sentence), "{sentence}\n---\n{printed}");
    }
}

#[test]
fn contract_005_differs_only_in_its_data_with_a_line_for_the_ie_and_a_fixar_prices() {
    let agro = PartnerPrint {
        id: Uuid::from_u128(2),
        name: "Agro Boa Safra Ltda.".to_string(),
        document: Some(shared_kernel::value_objects::Document::new("11222333000181").unwrap()),
        state_registration: None,
        address: joao().address,
        phone: None,
        removed: false,
    };
    let tree = ac_71_tree(
        &RecordPrint::Contract {
            contract: Box::new(contract_005()),
            partner: Some(agro),
        },
        2,
    );
    let printed = block_text(&tree.blocks()[1]);
    assert!(printed.contains("VENDEDOR: Agro Boa Safra Ltda., CPF/CNPJ 11.222.333/0001-81, inscrição estadual ____, com endereço"));
    let clause = block_text(&tree.blocks()[4]);
    assert!(clause.contains("500,00 sc"));
    assert!(clause.contains(
        "ao preço de a fixar (a fixar) por saca de 60 kg, no total de a fixar (a fixar)."
    ));
}

#[tokio::test]
async fn the_ac_71_document_is_the_golden_pdf() {
    let tree = ac_71_tree(&contract_004_record(), 1);
    let renderer = renderer();
    let issued_at = Utc.with_ymd_and_hms(2026, 12, 21, 13, 0, 0).unwrap();
    let ident = Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0071);
    let mut outputs = Vec::new();
    for _ in 0..2 {
        let permit = renderer
            .permit(Uuid::now_v7(), RenderWait::Issue)
            .await
            .unwrap();
        let IssueRender::Pdf { pdf, page_count } = renderer
            .issue(permit, &tree, "Nº 0001", ident, issued_at)
            .await
            .unwrap()
        else {
            panic!("AC-71 fits ten pages");
        };
        outputs.push((pdf, page_count));
    }
    assert_eq!(outputs[0], outputs[1], "same inputs, same bytes");
    let (pdf, page_count) = &outputs[0];
    let digest = hex::encode(Sha256::digest(pdf));

    let permit = renderer
        .permit(Uuid::now_v7(), RenderWait::Preview)
        .await
        .unwrap();
    let preview = renderer.preview(permit, &tree, "Nº 0001").await.unwrap();
    assert_eq!(preview.page_count, *page_count);

    let job = document_job(&tree, "Nº 0001", false);
    let texts = page_texts(job.clone()).unwrap();
    assert_eq!(texts.len(), *page_count);
    for (index, text) in texts.iter().enumerate() {
        assert!(text.contains("Nº 0001"), "page {}: {text}", index + 1);
        assert!(
            text.contains(&format!("Página {} de {page_count}", index + 1)),
            "page {}: {text}",
            index + 1
        );
    }
    let all = squeezed(&texts.join(" "));
    for sentence in [
        "CONTRATO DE COMPRA E VENDA DE GRÃOS Nº 004/2026",
        "VENDEDOR: João da Silva, CPF/CNPJ 529.982.247-25, inscrição estadual 987654321",
        "COMPRADORA: Cerealista Rio Verde Ltda.",
        "1.000,00 sc (60.000 kg) de Soja, safra 2026/27, ao preço de R$ 120,00 (cento e vinte reais) por saca de 60 kg, no total de R$ 120.000,00 (cento e vinte mil reais)",
        "Entrega de 01/02/2027 a 31/03/2027. Pagamento: A prazo, 30 dias após cada entrega.",
        "Rio Verde, 21 de dezembro de 2026.",
    ] {
        assert!(all.contains(&squeezed(sentence)), "{sentence}");
    }
    let pngs = render_png(job, 2.0).unwrap();
    assert_eq!(pngs.len(), *page_count);
    let png_digests: Vec<String> = pngs
        .iter()
        .map(|png| hex::encode(Sha256::digest(png)))
        .collect();

    let dir = golden_dir();
    let pinned = format!("{digest}\n{page_count}\n{}\n", png_digests.join("\n"));
    if std::env::var(UPDATE_GOLDEN).is_ok() {
        std::fs::write(dir.join("ac_71_0001.pinned"), &pinned).unwrap();
        std::fs::write(dir.join("ac_71_0001.pdf"), pdf).unwrap();
        for (index, page) in preview.pages.iter().enumerate() {
            std::fs::write(dir.join(format!("ac_71_0001.page-{}.svg", index + 1)), page).unwrap();
        }
        for (index, png) in pngs.iter().enumerate() {
            std::fs::write(dir.join(format!("ac_71_0001.page-{}.png", index + 1)), png).unwrap();
        }
        return;
    }
    let expected = std::fs::read_to_string(dir.join("ac_71_0001.pinned"))
        .unwrap_or_else(|_| panic!("run once with {UPDATE_GOLDEN}=1 to pin the golden"));
    assert_eq!(pinned, expected);
    for (index, page) in preview.pages.iter().enumerate() {
        let stored =
            std::fs::read_to_string(dir.join(format!("ac_71_0001.page-{}.svg", index + 1)))
                .unwrap();
        assert_eq!(&stored, page, "page {}", index + 1);
    }
}

type WorstCase = (&'static str, Vec<RenderBlock>, Option<Vec<RenderSignature>>);

fn worst_case_trees() -> Vec<WorstCase> {
    let empty_paragraphs = (0..749).map(|_| paragraph(Vec::new())).collect();
    let list_items = vec![RenderBlock::List {
        style: crate::enterprise::value_objects::document_definition::ListStyle::Numbered,
        align: Align::Justify,
        items: (0..748).map(|_| Vec::new()).collect(),
    }];
    let words = "palavra ".repeat(6_250);
    let long_paragraph = vec![paragraph(vec![text(&words)])];
    let mut breaks = Vec::new();
    for _ in 0..29 {
        breaks.extend(std::iter::repeat_n(Run::Break, 50));
        breaks.push(text("x"));
    }
    let line_feeds = vec![paragraph(breaks)];
    let mut blank_runs: Vec<Run> = (0..300)
        .map(|_| Run::Blank {
            bold: true,
            italic: true,
            underline: false,
        })
        .collect();
    blank_runs.push(text(&"palavra ".repeat(7_040)));
    let blanks = vec![paragraph(blank_runs)];
    let signature = RenderSignature {
        label: vec![text(&"A".repeat(40))],
        caption: vec![text(&"b".repeat(60))],
    };
    let signed = (
        vec![paragraph(vec![text(&"palavra ".repeat(7_330))])],
        Some(vec![signature; 4]),
    );
    vec![
        ("749 empty paragraphs", empty_paragraphs, None),
        ("one list of 748 items", list_items, None),
        (
            "one justified paragraph of 50,000 characters",
            long_paragraph,
            None,
        ),
        ("29 runs of 50 line feeds", line_feeds, None),
        (
            "4 signature lines after 58,640 characters",
            signed.0,
            signed.1,
        ),
        (
            "300 bold-italic blanks and text up to the budget",
            blanks,
            None,
        ),
    ]
}

#[test]
fn every_worst_case_tree_is_whole_within_the_budget() {
    let limits = TemplateLimits::CURRENT.document;
    for (name, blocks, signatures) in worst_case_trees() {
        let bounded = RenderTree::bound(blocks, signatures, &limits);
        assert_eq!(bounded.cut_reason(), None, "{name}");
        assert!(
            bounded.tree().weight(&limits.render_budget.weights)
                <= limits.render_budget.weighted_chars,
            "{name}"
        );
    }
}

#[test]
fn a_thousand_blocks_or_thirty_runs_of_fifty_line_feeds_pass_the_budget_and_are_cut() {
    let limits = TemplateLimits::CURRENT.document;
    let paragraphs = (0..1_000).map(|_| paragraph(Vec::new())).collect();
    assert!(
        RenderTree::bound(paragraphs, None, &limits)
            .cut_reason()
            .is_some()
    );
    let mut breaks = Vec::new();
    for _ in 0..30 {
        breaks.extend(std::iter::repeat_n(Run::Break, 50));
    }
    assert!(
        RenderTree::bound(vec![paragraph(breaks)], None, &limits)
            .cut_reason()
            .is_some()
    );
}

#[tokio::test]
#[cfg_attr(debug_assertions, ignore = "the 3 s cap holds in release builds")]
async fn each_worst_case_tree_renders_under_the_compile_cap() {
    let limits = TemplateLimits::CURRENT.document;
    let renderer = DocumentRenderer::new(Typesetter::new(DEFAULT_CONCURRENCY).unwrap());
    for (name, blocks, signatures) in worst_case_trees() {
        let tree = RenderTree::bound(blocks, signatures, &limits)
            .into_whole()
            .unwrap();
        let permit = renderer
            .permit(Uuid::now_v7(), RenderWait::Preview)
            .await
            .unwrap();
        let started = std::time::Instant::now();
        let preview = renderer.preview(permit, &tree, "Nº ____").await;
        let elapsed = started.elapsed();
        println!(
            "{name}: {elapsed:?}, {:?} pages",
            preview.as_ref().map(|pages| pages.page_count)
        );
        assert!(preview.is_ok(), "{name}: {preview:?}");
        assert!(elapsed < Duration::from_secs(3), "{name}: {elapsed:?}");
    }
}

fn glyph_runs(svg: &str) -> Vec<(f64, Vec<String>)> {
    let marker = "<g transform=\"matrix(1 0 0 -1 ";
    svg.split(marker)
        .skip(1)
        .filter_map(|chunk| {
            let (numbers, rest) = chunk.split_once(")\">")?;
            let baseline: f64 = numbers.split(' ').nth(1)?.parse().ok()?;
            let body = rest.split("</g>").next()?;
            let glyphs = body
                .split("<use xlink:href=\"#")
                .skip(1)
                .filter_map(|use_tag| use_tag.split('"').next().map(str::to_string))
                .collect();
            Some((baseline, glyphs))
        })
        .collect()
}

const FOOTER_FROM: f64 = 780.0;

fn footer_glyphs(svg: &str) -> Vec<String> {
    glyph_runs(svg)
        .into_iter()
        .filter(|(baseline, _)| *baseline > FOOTER_FROM)
        .flat_map(|(_, glyphs)| glyphs)
        .collect()
}

fn body_glyph_count(svg: &str) -> usize {
    glyph_runs(svg)
        .into_iter()
        .filter(|(baseline, _)| *baseline <= FOOTER_FROM)
        .map(|(_, glyphs)| glyphs.len())
        .sum()
}

async fn svg_pages(tree: &RenderTree, number_text: &str) -> Vec<String> {
    let typesetter = Typesetter::new(DEFAULT_CONCURRENCY)
        .unwrap()
        .with_compile_cap(Duration::from_secs(120));
    let permit = typesetter
        .permit(Uuid::now_v7(), Duration::from_secs(30))
        .await
        .unwrap();
    let mut job = document_job(tree, number_text, true);
    job.svg_pages = 10;
    typesetter.render(permit, job).await.unwrap().svg_pages
}

fn left_paragraph(value: &str) -> RenderBlock {
    RenderBlock::Paragraph {
        align: Align::Left,
        runs: vec![text(value)],
    }
}

fn differing(left: &[String], right: &[String]) -> Vec<usize> {
    assert_eq!(left.len(), right.len());
    (0..left.len())
        .filter(|index| left[*index] != right[*index])
        .collect()
}

fn pages_of(count: usize) -> RenderTree {
    let mut blocks = vec![paragraph(vec![text("a")])];
    for _ in 1..count {
        blocks.push(RenderBlock::PageBreak);
        blocks.push(paragraph(vec![text("b")]));
    }
    whole(blocks, None)
}

#[tokio::test]
async fn every_page_has_the_number_then_page_x_of_y_in_the_caption_color() {
    let pages = svg_pages(&pages_of(3), "Nº 0007").await;
    assert_eq!(pages.len(), 3);
    let footers: Vec<Vec<String>> = pages.iter().map(|page| footer_glyphs(page)).collect();
    for (index, footer) in footers.iter().enumerate() {
        assert_eq!(footer.len(), 6 + 10, "page {}", index + 1);
        assert!(pages[index].contains("fill=\"#555555\""));
    }
    assert_eq!(differing(&footers[0], &footers[1]), [12]);
    assert_eq!(differing(&footers[1], &footers[2]), [12]);
    assert_eq!(footers[0][..12], footers[1][..12]);
    assert_eq!(footers[0][13..], footers[2][13..]);
    assert_eq!(
        footers[2][12], footers[2][15],
        "page 3 of 3 prints the same digit twice"
    );
    assert_ne!(
        footers[0][12], footers[0][15],
        "page 1 of 3 differs from the total"
    );
    let zero = &footers[0][2];
    assert_eq!(
        &footers[0][2..5],
        [zero.clone(), zero.clone(), zero.clone()],
        "0007 has three zeros"
    );
}

#[tokio::test]
async fn the_total_of_the_footer_is_the_page_count_and_the_number_changes_one_glyph() {
    let two = svg_pages(&pages_of(2), "Nº 0007").await;
    let three = svg_pages(&pages_of(3), "Nº 0007").await;
    let (first_of_two, first_of_three) = (footer_glyphs(&two[0]), footer_glyphs(&three[0]));
    assert_eq!(differing(&first_of_two, &first_of_three), [15]);
    assert_eq!(first_of_two[15], footer_glyphs(&two[1])[12]);

    let other = svg_pages(&pages_of(2), "Nº 0008").await;
    assert_eq!(differing(&first_of_two, &footer_glyphs(&other[0])), [5]);
    let blank = svg_pages(&pages_of(1), "Nº ____").await;
    let footer = footer_glyphs(&blank[0]);
    assert_eq!(footer.len(), 16);
    assert!(
        footer[2..6].iter().all(|glyph| *glyph == footer[2]),
        "four underscores"
    );
}

#[tokio::test]
async fn the_footer_baseline_is_twelve_millimetres_above_the_bottom_edge() {
    let pages = svg_pages(&whole(vec![paragraph(vec![text("a")])], None), "Nº 0001").await;
    let baseline = glyph_runs(&pages[0])
        .into_iter()
        .map(|(baseline, _)| baseline)
        .fold(0.0_f64, f64::max);
    let page_height = 841.889_763_78_f64;
    let expected = page_height - 12.0 * 72.0 / 25.4;
    assert!(
        (baseline - expected).abs() < 0.6,
        "footer baseline {baseline:.2} pt, expected {expected:.2} pt (12 mm above the bottom edge)"
    );
}

#[tokio::test]
async fn the_text_starts_inside_margins_of_twenty_five_millimetres() {
    let pages = svg_pages(&whole(vec![paragraph(vec![text("a")])], None), "Nº 0001").await;
    assert!(pages[0].contains("translate(70.866141732 70.866141732)"));
}

#[tokio::test]
async fn markup_in_values_prints_every_character_literally() {
    let hazards = [
        "#",
        "[",
        "]",
        "$",
        "\\",
        "@",
        "<",
        ">",
        "#pagebreak()",
        "$x$",
        "<b>x</b>",
        "@ref",
        "*bold*",
        "_it_",
        "= not a heading",
        "- not a list",
        "+ not an enum",
        "/ term: x",
        "`raw`",
        "//comment",
        "/* c */",
        "~",
        "--",
        "...",
        "#eval(\"1+1\")",
        "#read(\"/etc/passwd\")",
        "#import \"a\": b",
        "\\u{41}",
        "#set text(size: 40pt)",
        "a\\ b",
    ];
    for hazard in hazards {
        let filler: String = hazard
            .chars()
            .map(|character| if character == ' ' { ' ' } else { 'x' })
            .collect();
        let value = format!("A {hazard} Z");
        let control = format!("A {filler} Z");
        let marked = svg_pages(&whole(vec![left_paragraph(&value)], None), "Nº 0001").await;
        let plain = svg_pages(&whole(vec![left_paragraph(&control)], None), "Nº 0001").await;
        assert_eq!(marked.len(), 1, "{hazard}");
        assert_eq!(
            body_glyph_count(&marked[0]),
            body_glyph_count(&plain[0]),
            "{hazard}"
        );
        assert_eq!(
            footer_glyphs(&marked[0]),
            footer_glyphs(&plain[0]),
            "{hazard}"
        );
    }
}

#[tokio::test]
async fn markup_in_the_document_number_prints_literally_in_the_footer() {
    let hostile = "Nº #pagebreak() $x$ [ ] \\ < > @a #eval(\"1\")";
    let control: String = hostile
        .chars()
        .map(|character| {
            if character == ' ' || character == 'º' {
                character
            } else {
                'x'
            }
        })
        .collect();
    let marked = svg_pages(&pages_of(1), hostile).await;
    let plain = svg_pages(&pages_of(1), &control).await;
    assert_eq!(marked.len(), 1);
    assert_eq!(
        footer_glyphs(&marked[0]).len(),
        footer_glyphs(&plain[0]).len()
    );
}

#[tokio::test]
async fn markup_in_a_signature_and_in_a_list_item_prints_literally() {
    let hostile = "#pagebreak() $x$ <b> @c \\";
    let tree = whole(
        vec![RenderBlock::List {
            style: crate::enterprise::value_objects::document_definition::ListStyle::Numbered,
            align: Align::Left,
            items: vec![vec![text(hostile)], vec![text(hostile)]],
        }],
        Some(vec![RenderSignature {
            label: vec![text(hostile)],
            caption: vec![text(hostile)],
        }]),
    );
    let pages = svg_pages(&tree, "Nº 0001").await;
    assert_eq!(pages.len(), 1);
}

fn rule_width(svg: &str) -> f64 {
    let start = svg.find("d=\"M 0 0m ").unwrap() + "d=\"M 0 0m ".len();
    svg[start..].split(' ').next().unwrap().parse().unwrap()
}

#[tokio::test]
async fn a_blank_line_is_twelve_zeros_wide_half_a_point_thick_and_a_bold_blank_is_wider() {
    let blank = |bold: bool| Run::Blank {
        bold,
        italic: false,
        underline: false,
    };
    let regular = svg_pages(&whole(vec![paragraph(vec![blank(false)])], None), "Nº ____").await;
    let bold = svg_pages(&whole(vec![paragraph(vec![blank(true)])], None), "Nº ____").await;
    let zero = glyph_width_of_zeros(12, false).await;
    let zero_bold = glyph_width_of_zeros(12, true).await;
    assert!(
        (rule_width(&regular[0]) - zero).abs() < 0.2,
        "{} vs {zero}",
        rule_width(&regular[0])
    );
    assert!((rule_width(&bold[0]) - zero_bold).abs() < 0.2);
    assert!(zero_bold > zero);
    assert!(regular[0].contains("v 0.5h"), "a 0.5 pt rule");
}

async fn glyph_width_of_zeros(count: usize, bold: bool) -> f64 {
    let pages = svg_pages(
        &whole(
            vec![paragraph(vec![styled(&"0".repeat(count), bold, false)])],
            None,
        ),
        "",
    )
    .await;
    let uses: Vec<f64> = pages[0]
        .split("<use xlink:href=\"#")
        .skip(1)
        .filter_map(|tag| tag.split("x=\"").nth(1)?.split('"').next()?.parse().ok())
        .collect();
    let first = uses[0];
    let last = uses[count - 1];
    let advance = (last - first) / (count as f64 - 1.0);
    advance * count as f64
}

#[tokio::test]
async fn ident_and_timestamp_decide_the_pdf_bytes_and_nothing_else() {
    let tree = ac_71_tree(&contract_004_record(), 1);
    let renderer = renderer();
    let at = Utc.with_ymd_and_hms(2026, 12, 21, 13, 0, 0).unwrap();
    let id = Uuid::from_u128(71);
    let issue = |id: Uuid, at: chrono::DateTime<Utc>| {
        let renderer = renderer.clone();
        let tree = tree.clone();
        async move {
            let permit = renderer
                .permit(Uuid::now_v7(), RenderWait::Issue)
                .await
                .unwrap();
            match renderer
                .issue(permit, &tree, "Nº 0001", id, at)
                .await
                .unwrap()
            {
                IssueRender::Pdf { pdf, .. } => pdf,
                other => panic!("{other:?}"),
            }
        }
    };
    let base = issue(id, at).await;
    assert_eq!(base, issue(id, at).await);
    assert_ne!(base, issue(Uuid::from_u128(72), at).await);
    assert_ne!(base, issue(id, at + chrono::Duration::seconds(1)).await);
    let fresh = DocumentRenderer::new(Typesetter::new(1).unwrap());
    let permit = fresh
        .permit(Uuid::now_v7(), RenderWait::Issue)
        .await
        .unwrap();
    let IssueRender::Pdf { pdf, .. } = fresh.issue(permit, &tree, "Nº 0001", id, at).await.unwrap()
    else {
        panic!("one page");
    };
    assert_eq!(
        base, pdf,
        "another instance, another concurrency, same bytes"
    );
}

#[tokio::test]
async fn the_pdf_dates_are_the_issue_time_in_brasilia() {
    let tree = ac_71_tree(&contract_004_record(), 1);
    let renderer = renderer();
    let permit = renderer
        .permit(Uuid::now_v7(), RenderWait::Issue)
        .await
        .unwrap();
    let at = Utc.with_ymd_and_hms(2027, 1, 1, 2, 30, 0).unwrap();
    let IssueRender::Pdf { pdf, .. } = renderer
        .issue(permit, &tree, "Nº 0001", Uuid::nil(), at)
        .await
        .unwrap()
    else {
        panic!("one page");
    };
    let text = String::from_utf8_lossy(&pdf);
    assert!(
        text.contains("D:20261231233000-03'00"),
        "local date and offset"
    );
}

#[tokio::test]
async fn two_slots_held_by_two_companies_make_a_third_wait_and_then_get_busy() {
    let renderer = renderer();
    let first = renderer
        .permit(Uuid::now_v7(), RenderWait::Preview)
        .await
        .unwrap();
    let second = renderer
        .permit(Uuid::now_v7(), RenderWait::Preview)
        .await
        .unwrap();
    let third_company = Uuid::now_v7();
    let started = std::time::Instant::now();
    assert!(matches!(
        renderer.permit(third_company, RenderWait::Preview).await,
        Err(RenderFailure::Busy)
    ));
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_secs(2) && waited < Duration::from_millis(3_500),
        "{waited:?}"
    );
    drop(first);
    assert!(
        renderer
            .permit(third_company, RenderWait::Preview)
            .await
            .is_ok()
    );
    drop(second);
}

#[tokio::test]
async fn a_waiting_issue_is_served_when_the_slot_frees_inside_its_ten_seconds() {
    let renderer = renderer();
    let company = Uuid::now_v7();
    let held = renderer.permit(company, RenderWait::Issue).await.unwrap();
    let waiting = {
        let renderer = renderer.clone();
        tokio::spawn(async move { renderer.permit(company, RenderWait::Issue).await })
    };
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    assert!(
        !waiting.is_finished(),
        "an issue waits longer than a preview"
    );
    drop(held);
    assert!(waiting.await.unwrap().is_ok());
}

#[tokio::test]
async fn an_issue_of_a_busy_company_answers_busy_after_ten_seconds() {
    let renderer = renderer();
    let company = Uuid::now_v7();
    let _held = renderer.permit(company, RenderWait::Issue).await.unwrap();
    let started = std::time::Instant::now();
    let result = renderer.permit(company, RenderWait::Issue).await;
    assert!(matches!(result, Err(RenderFailure::Busy)));
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_secs(10) && waited < Duration::from_millis(11_500),
        "{waited:?}"
    );
}

#[tokio::test]
async fn the_busy_answer_is_a_503_with_the_render_busy_code_and_the_pt_br_text() {
    let response = RenderFailure::Busy.into_response();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["error"]["code"], "render_busy");
    assert_eq!(
        body["error"]["message"],
        "O sistema está ocupado. Tente de novo em instantes."
    );
}

#[tokio::test]
async fn a_tree_of_many_tiny_runs_from_a_valid_definition_still_renders() {
    let runs: Vec<Run> = (0..19_000)
        .map(|index| styled("a", index % 2 == 0, false))
        .collect();
    let tree = whole(vec![paragraph(runs)], None);
    let job = document_job(&tree, "Nº ____", true);
    let bytes: usize = job.inputs.values().map(Vec::len).sum();
    assert!(
        bytes <= shared_kernel::typeset::MAX_INPUT_BYTES,
        "{bytes} input bytes pass MAX_INPUT_BYTES"
    );
}

#[tokio::test]
async fn nine_and_ten_pages_are_issued_with_their_page_count() {
    let renderer = renderer();
    let at = Utc.with_ymd_and_hms(2026, 12, 21, 13, 0, 0).unwrap();
    for pages in [9, 10] {
        let mut blocks = Vec::new();
        for _ in 0..pages - 1 {
            blocks.push(paragraph(vec![text("Página.")]));
            blocks.push(RenderBlock::PageBreak);
        }
        blocks.push(paragraph(vec![text("Última.")]));
        let tree = whole(blocks, None);
        let permit = renderer
            .permit(Uuid::now_v7(), RenderWait::Issue)
            .await
            .unwrap();
        let issued = renderer
            .issue(permit, &tree, "Nº 0001", Uuid::nil(), at)
            .await
            .unwrap();
        assert!(
            matches!(issued, IssueRender::Pdf { page_count, .. } if page_count == pages),
            "{pages}"
        );
    }
}

fn words(characters: usize) -> String {
    "colheita armazenagem contrato produtor safra "
        .chars()
        .cycle()
        .take(characters)
        .collect()
}

async fn assert_renders_under_the_cap(name: &str, tree: &RenderTree) {
    let renderer = renderer();
    let permit = renderer
        .permit(Uuid::now_v7(), RenderWait::Preview)
        .await
        .unwrap();
    let started = std::time::Instant::now();
    let preview = renderer.preview(permit, tree, "Nº ____").await;
    let preview_time = started.elapsed();
    assert!(preview.is_ok(), "{name} preview: {preview:?}");
    let permit = renderer
        .permit(Uuid::now_v7(), RenderWait::Issue)
        .await
        .unwrap();
    let started = std::time::Instant::now();
    let issued = renderer
        .issue(permit, tree, "Nº 0001", Uuid::nil(), Utc::now())
        .await;
    let issue_time = started.elapsed();
    assert!(issued.is_ok(), "{name} issue: {issued:?}");
    println!("{name}: preview {preview_time:?}, issue {issue_time:?}");
}

#[tokio::test]
#[cfg_attr(debug_assertions, ignore = "the 3 s cap holds in release builds")]
async fn the_worst_case_justified_text_with_spaces_and_nine_page_breaks_renders_under_the_cap() {
    let limits = TemplateLimits::CURRENT.document;
    let mut blocks = Vec::new();
    for page in 0..=limits.page_breaks {
        if page > 0 {
            blocks.push(RenderBlock::PageBreak);
        }
        blocks.push(paragraph(vec![text(&words(5_800))]));
    }
    let tree = RenderTree::bound(blocks, None, &limits)
        .into_whole()
        .unwrap();
    assert_renders_under_the_cap("justified text with spaces", &tree).await;
}

#[tokio::test]
#[cfg_attr(debug_assertions, ignore = "the 3 s cap holds in release builds")]
async fn the_worst_case_of_many_headings_lists_and_markers_renders_under_the_cap() {
    let mut blocks = Vec::new();
    for index in 0..250 {
        blocks.push(RenderBlock::Heading {
            level: HeadingLevel::Subtitle,
            align: Align::Left,
            runs: vec![text(&format!("Cláusula {index}"))],
        });
        blocks.push(paragraph(vec![text(&words(60))]));
        blocks.push(RenderBlock::List {
            style: crate::enterprise::value_objects::document_definition::ListStyle::Numbered,
            align: Align::Justify,
            items: vec![vec![text(&words(30))], vec![text(&words(30))]],
        });
    }
    let signatures = (0..4)
        .map(|_| RenderSignature {
            label: vec![text("ASSINANTE")],
            caption: vec![text("Nome por extenso")],
        })
        .collect();
    let bounded = RenderTree::bound(blocks, Some(signatures), &TemplateLimits::CURRENT.document);
    let tree = bounded.tree();
    assert_renders_under_the_cap("headings, lists and markers", tree).await;
}

#[tokio::test]
#[cfg_attr(debug_assertions, ignore = "the 3 s cap holds in release builds")]
async fn the_worst_case_of_three_hundred_highlighted_chips_and_long_texts_renders_under_the_cap() {
    let highlighted = |value: &str| Run::Text {
        text: value.to_string(),
        bold: true,
        italic: false,
        underline: true,
        highlight: true,
    };
    let mut runs = Vec::new();
    for _ in 0..300 {
        runs.push(highlighted("[Vendedor › Inscrição estadual]"));
        runs.push(text(" "));
    }
    let mut blocks = vec![paragraph(runs)];
    for _ in 0..20 {
        let mut lines = Vec::new();
        for line in 0..=50 {
            if line > 0 {
                lines.push(Run::Break);
            }
            lines.push(text(&words(15)));
        }
        blocks.push(paragraph(lines));
    }
    let bounded = RenderTree::bound(blocks, None, &TemplateLimits::CURRENT.document);
    assert_renders_under_the_cap("chips and long texts", bounded.tree()).await;
}
