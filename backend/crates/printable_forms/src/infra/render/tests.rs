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
