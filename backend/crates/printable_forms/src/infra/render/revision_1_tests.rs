use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::America::Sao_Paulo;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::typeset::{
    DEFAULT_CONCURRENCY, Job, PdfMeta, Program, Rendered, Typesetter, first_uncovered,
};
use shared_kernel::value_objects::{Address, AddressFields, Document, Phone};
use uuid::Uuid;

use super::document::{DOCUMENT_PROGRAM, DocumentRenderer, document_job, job_with_markers};
use super::tree_json::tree_json;
use crate::application::definition::json::{document_definition_json, parse_document_definition};
use crate::application::definition::values_json::{document_values_json, free_value_inputs};
use crate::application::ports::document_issuer::{DocumentIssuer, IssuedPages};
use crate::application::ports::document_pages::{DocumentPages, PreviewPages};
use crate::enterprise::format;
use crate::enterprise::services::document_snapshot::{PrintContext, freeze, resolve_variables};
use crate::enterprise::services::free_values::check_free_values;
use crate::enterprise::services::render_tree_builder::{RenderValues, build_render_tree};
use crate::enterprise::value_objects::document_definition::{Chip, DocumentDefinition};
use crate::enterprise::value_objects::document_values::DocumentValues;
use crate::enterprise::value_objects::print_sources::{
    Brokerage, Commission, CompanyPrint, ContractKind, ContractPrint, FiscalPrint, PartnerPrint,
    PaymentModality, Pricing, RecordPrint,
};
use crate::enterprise::value_objects::render_tree::RenderTree;
use crate::enterprise::value_objects::template_limits::{
    DocumentLimits, RenderBudget, RenderWeights, TemplateLimits,
};
use crate::enterprise::value_objects::variable_key::VariableKey;

const CASES: [&str; 16] = [
    "exactly_at_the_budget",
    "four_signatures",
    "free_fields",
    "heading_moved_to_next_page",
    "list_across_pages",
    "lists",
    "one_signature",
    "page_breaks",
    "paragraph_across_pages",
    "signatures_moved_to_next_page",
    "ten_pages",
    "text_formatting",
    "variables_none",
    "variables_partner",
    "variables_purchase",
    "variables_sale",
];
const INPUTS: [&str; 2] = ["definition.json", "prints.json"];
const NUMBER: i64 = 1;
const ISSUED_ID: Uuid = Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0071);

fn issued_at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 21, 13, 0, 0).unwrap()
}

pub(super) fn pin(path: &Path, bytes: &[u8]) {
    let expected = std::fs::read(path)
        .unwrap_or_else(|error| panic!("{}: {error}, restore it from git", path.display()));
    assert!(
        expected == bytes,
        "{} changed: layout revision 1 is frozen (ADR 0035 A3.1)",
        path.display()
    );
}

fn revision_1_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/documents/revision_1")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn day(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn address(complement: Option<&str>) -> Address {
    Address::new(AddressFields {
        street: "Avenida das Sementes".to_string(),
        number: "1500".to_string(),
        complement: complement.map(str::to_string),
        district: "Jardim Primavera".to_string(),
        city: "Rio Verde".to_string(),
        city_code: "5218805".to_string(),
        state: "GO".to_string(),
        zip: "75901000".to_string(),
    })
    .unwrap()
}

fn company(name: &str) -> CompanyPrint {
    let fiscal = |address| FiscalPrint {
        legal_name: "Cerealista Rio Verde Comércio de Grãos Ltda.".to_string(),
        trade_name: Some("Rio Verde Grãos".to_string()),
        state_registration: "123456789".to_string(),
        address,
    };
    CompanyPrint {
        name: "Cerealista Rio Verde".to_string(),
        document: Document::new("11222333000181").unwrap(),
        fiscal: match name {
            "full" => Some(fiscal(Some(address(Some("Galpão 3"))))),
            "blank_address" => Some(FiscalPrint {
                trade_name: None,
                ..fiscal(None)
            }),
            "without_profile" => None,
            other => panic!("{other}"),
        },
    }
}

fn person() -> PartnerPrint {
    PartnerPrint {
        id: Uuid::from_u128(1),
        name: "João da Silva".to_string(),
        document: Some(Document::new("52998224725").unwrap()),
        state_registration: Some("987654321".to_string()),
        address: Some(address(None)),
        phone: Some(Phone::new("64999991234").unwrap()),
        removed: false,
    }
}

fn blank_partner() -> PartnerPrint {
    PartnerPrint {
        document: None,
        state_registration: None,
        address: None,
        phone: None,
        ..person()
    }
}

fn contract(kind: ContractKind) -> ContractPrint {
    ContractPrint {
        id: Uuid::from_u128(4),
        kind,
        number: Some("004/2026".to_string()),
        partner_id: Uuid::from_u128(1),
        product_name: Some("Soja em grãos".to_string()),
        harvest_name: Some("2026/27".to_string()),
        quantity_grams: Some(61_234_567),
        pricing: Pricing::Fixed {
            price_per_sack: 12_345,
        },
        premium_per_sack: None,
        total_value: Some(12_599_012),
        payment_modality: PaymentModality::Term,
        payment_term_days: Some(30),
        payment_due_on: None,
        delivery_from: day(2027, 2, 1),
        delivery_until: day(2027, 3, 31),
        notes: Some("Primeira observação.\r\nSegunda\tobservação\u{200b}.".to_string()),
        brokerage: Some(brokerage(Commission::PerSack { cents: 150 })),
        created_at: Utc.with_ymd_and_hms(2026, 12, 6, 2, 30, 0).unwrap(),
        closed: false,
        removed: false,
    }
}

fn brokerage(commission: Commission) -> Brokerage {
    Brokerage {
        broker_id: Some(Uuid::from_u128(9)),
        broker_name: Some("Corretora Boa Safra".to_string()),
        commission,
    }
}

fn contract_record(name: &str) -> Option<ContractPrint> {
    let purchase = contract(ContractKind::Purchase);
    let sale = contract(ContractKind::Sale);
    let contract = match name {
        "purchase_fixed" | "purchase_without_partner" => purchase,
        "purchase_to_be_fixed" => ContractPrint {
            pricing: Pricing::ToBeFixed,
            premium_per_sack: Some(275),
            total_value: None,
            payment_modality: PaymentModality::OnFixation,
            payment_term_days: Some(0),
            brokerage: Some(brokerage(Commission::Percentage { hundredths: 125 })),
            ..purchase
        },
        "purchase_on_delivery" => ContractPrint {
            total_value: None,
            payment_modality: PaymentModality::OnDelivery,
            payment_term_days: None,
            brokerage: Some(brokerage(Commission::Fixed { cents: 250_000 })),
            ..purchase
        },
        "purchase_due_date" => ContractPrint {
            pricing: Pricing::Fixed { price_per_sack: 1 },
            total_value: Some(10_000_000_000_000),
            payment_term_days: None,
            payment_due_on: Some(day(2027, 4, 1)),
            brokerage: None,
            ..purchase
        },
        "purchase_term_without_days" => ContractPrint {
            payment_term_days: None,
            ..purchase
        },
        "purchase_blank" => ContractPrint {
            number: None,
            product_name: None,
            harvest_name: None,
            total_value: None,
            notes: None,
            brokerage: Some(Brokerage {
                broker_id: None,
                broker_name: None,
                commission: Commission::PerSack { cents: 0 },
            }),
            ..purchase
        },
        "sale_fixed" => ContractPrint {
            payment_term_days: Some(1),
            ..sale
        },
        "sale_to_be_fixed" => ContractPrint {
            pricing: Pricing::ToBeFixed,
            total_value: None,
            ..sale
        },
        "sale_on_fixation" => ContractPrint {
            pricing: Pricing::ToBeFixed,
            total_value: None,
            payment_modality: PaymentModality::OnFixation,
            payment_term_days: Some(15),
            ..sale
        },
        _ => return None,
    };
    Some(contract)
}

fn record(name: &str) -> RecordPrint {
    if let Some(contract) = contract_record(name) {
        return RecordPrint::Contract {
            contract: Box::new(contract),
            partner: match name {
                "purchase_without_partner" => None,
                "purchase_blank" => Some(blank_partner()),
                _ => Some(person()),
            },
        };
    }
    match name {
        "none" => RecordPrint::None,
        "partner_person" => RecordPrint::Partner(person()),
        "partner_company" => RecordPrint::Partner(PartnerPrint {
            id: Uuid::from_u128(2),
            name: "Agropecuária Boa Safra Ltda.".to_string(),
            document: Some(Document::new("11222333000181").unwrap()),
            state_registration: Some("ISENTO".to_string()),
            address: Some(address(Some("Sala 2"))),
            phone: Some(Phone::new("6436211234").unwrap()),
            removed: false,
        }),
        "partner_blank" => RecordPrint::Partner(blank_partner()),
        other => panic!("{other}"),
    }
}

struct Print {
    name: String,
    company: CompanyPrint,
    record: RecordPrint,
    free_values: Value,
}

struct Case {
    dir: PathBuf,
    source: Value,
    definition: DocumentDefinition,
    prints: Vec<Print>,
}

impl Case {
    fn read(name: &str) -> Self {
        let dir = revision_1_dir().join(name);
        let source = read_json(&dir.join("definition.json"));
        let definition = parse_document_definition(&source).unwrap();
        let prints = read_json(&dir.join("prints.json"))
            .as_array()
            .unwrap()
            .iter()
            .map(|print| {
                let text = |key: &str| print[key].as_str().unwrap();
                Print {
                    name: text("name").to_string(),
                    company: company(text("company")),
                    record: record(text("record")),
                    free_values: print["free_values"].clone(),
                }
            })
            .collect();
        Case {
            dir,
            source,
            definition,
            prints,
        }
    }

    fn values(&self, print: &Print, number: Option<i64>) -> DocumentValues {
        let context = PrintContext {
            company: &print.company,
            record: &print.record,
            today: day(2026, 12, 21),
            number,
        };
        let covers = |text: &str| first_uncovered(text);
        let variables = resolve_variables(&self.definition, &context, &covers).unwrap();
        let inputs = free_value_inputs(&print.free_values).unwrap();
        let checked = check_free_values(&self.definition, &inputs, &limits(), &covers).unwrap();
        freeze(&self.definition, &context, variables, &checked)
    }

    fn tree(&self, values: RenderValues<'_>) -> RenderTree {
        build_render_tree(&self.definition, values, &limits())
            .into_whole()
            .unwrap()
    }

    fn printed_tree(&self, print: &Print, number: Option<i64>) -> RenderTree {
        self.tree(RenderValues::Resolved(&self.values(print, number)))
    }

    fn pin_json(&self, file: &str, value: &Value) {
        let mut text = serde_json::to_string_pretty(value).unwrap();
        text.push('\n');
        pin(&self.dir.join(file), text.as_bytes());
    }
}

fn limits() -> DocumentLimits {
    TemplateLimits::CURRENT.document
}

fn typesetter() -> Typesetter {
    Typesetter::new(DEFAULT_CONCURRENCY)
        .unwrap()
        .with_compile_cap(Duration::from_secs(120))
}

async fn run(job: Job) -> Rendered {
    let typesetter = typesetter();
    let permit = typesetter
        .permit(Uuid::now_v7(), Duration::from_secs(10))
        .await
        .unwrap();
    typesetter.render(permit, job).await.unwrap()
}

async fn preview(tree: &RenderTree) -> PreviewPages {
    let pages: Box<dyn DocumentPages> = Box::new(DocumentRenderer::new(typesetter()));
    pages.preview(Uuid::now_v7(), tree).await.unwrap()
}

async fn issue(tree: &RenderTree) -> (Vec<u8>, usize) {
    let issuer: Box<dyn DocumentIssuer> = Box::new(DocumentRenderer::new(typesetter()));
    let permit = issuer.permit(Uuid::now_v7()).await.unwrap();
    let number_text = format::document_number(Some(NUMBER));
    match issuer
        .render(permit, tree, &number_text, ISSUED_ID, issued_at())
        .await
        .unwrap()
    {
        IssuedPages::Pdf { pdf, page_count } => (pdf, page_count),
        IssuedPages::TooLong { page_count } => panic!("{page_count} pages"),
    }
}

async fn block_pages(tree: &RenderTree) -> Vec<(Value, i64)> {
    let mut job = job_with_markers(tree, &format::document_number(None), true, true);
    job.metadata_label = Some("block");
    run(job)
        .await
        .metadata
        .iter()
        .map(|entry| (entry["block"].clone(), entry["page"].as_i64().unwrap()))
        .collect()
}

fn page_of(pages: &[(Value, i64)], block: &Value) -> i64 {
    pages
        .iter()
        .find_map(|(name, page)| (name == block).then_some(*page))
        .unwrap()
}

fn preview_lines(kind: &str, pages: &PreviewPages) -> String {
    let digests: String = pages
        .pages
        .iter()
        .map(|page| format!("{kind} page svg {}\n", sha256(page.as_bytes())))
        .collect();
    format!("{kind} pages {}\n{digests}", pages.page_count)
}

async fn check(name: &str) {
    let case = Case::read(name);
    let builder = case.tree(RenderValues::Bracketed);
    case.pin_json("builder.tree.json", &tree_json(&builder));
    let pages = preview(&builder).await;
    pin(
        &case.dir.join("builder.pinned"),
        preview_lines("builder", &pages).as_bytes(),
    );

    for print in &case.prints {
        let values = case.values(print, Some(NUMBER));
        let issued = case.tree(RenderValues::Resolved(&values));
        case.pin_json(
            &format!("{}.values.json", print.name),
            &document_values_json(&values),
        );
        case.pin_json(&format!("{}.tree.json", print.name), &tree_json(&issued));
        let (pdf, page_count) = issue(&issued).await;
        let previewed = preview(&case.printed_tree(print, None)).await;
        let pinned = format!(
            "issued pages {page_count}\nissued pdf {}\n{}",
            sha256(&pdf),
            preview_lines("preview", &previewed)
        );
        pin(
            &case.dir.join(format!("{}.pinned", print.name)),
            pinned.as_bytes(),
        );
    }
}

macro_rules! frozen_cases {
    ($($case:ident),+ $(,)?) => {
        const TESTED: &[&str] = &[$(stringify!($case)),+];

        $(
            #[tokio::test]
            async fn $case() {
                check(stringify!($case)).await;
            }
        )+
    };
}

frozen_cases! {
    exactly_at_the_budget,
    four_signatures,
    free_fields,
    heading_moved_to_next_page,
    list_across_pages,
    lists,
    one_signature,
    page_breaks,
    paragraph_across_pages,
    signatures_moved_to_next_page,
    ten_pages,
    text_formatting,
    variables_none,
    variables_partner,
    variables_purchase,
    variables_sale,
}

fn file_names(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

#[test]
fn no_reference_file_is_missing_or_left_over() {
    assert_eq!(TESTED, CASES);
    let expected: BTreeSet<String> = CASES.iter().map(|case| case.to_string()).collect();
    assert_eq!(file_names(&revision_1_dir()), expected);
    for name in CASES {
        let case = Case::read(name);
        let mut expected: BTreeSet<String> = INPUTS.iter().map(|file| file.to_string()).collect();
        expected.extend([
            "builder.tree.json".to_string(),
            "builder.pinned".to_string(),
        ]);
        for print in &case.prints {
            for suffix in ["values.json", "tree.json", "pinned"] {
                expected.insert(format!("{}.{suffix}", print.name));
            }
        }
        assert_eq!(file_names(&case.dir), expected, "{name}");
    }
}

#[test]
fn a_stored_definition_is_written_back_as_it_was() {
    let ac_71 = revision_1_dir().join("../ac_71_definition.json");
    let sources = CASES
        .iter()
        .map(|name| Case::read(name).source)
        .chain([read_json(&ac_71)]);
    for source in sources {
        let definition = parse_document_definition(&source).unwrap();
        assert_eq!(document_definition_json(&definition), source);
    }
}

#[test]
fn every_variable_is_pinned_with_a_value_and_every_blank_as_a_line() {
    let mut texts: BTreeMap<VariableKey, BTreeSet<Option<String>>> = BTreeMap::new();
    for name in CASES {
        let case = Case::read(name);
        for print in &case.prints {
            for (key, variable) in case.values(print, Some(NUMBER)).variables {
                texts.entry(key).or_default().insert(variable.text);
            }
        }
    }
    let with = |wanted: fn(&Option<String>) -> bool| -> BTreeSet<&str> {
        texts
            .iter()
            .filter(|(_, texts)| texts.iter().any(wanted))
            .map(|(key, _)| key.as_str())
            .collect()
    };
    let every: BTreeSet<&str> = VariableKey::ALL
        .iter()
        .filter(|key| **key != VariableKey::ContractQuantityOrValue)
        .map(|key| key.as_str())
        .collect();
    assert_eq!(
        with(|text| text.as_deref().is_some_and(|text| !text.is_empty())),
        every
    );
    assert_eq!(
        with(Option::is_none),
        BTreeSet::from([
            "company.address",
            "company.city",
            "company.state",
            "company.state_registration",
            "company.trade_name",
            "company.zip",
            "contract.broker",
            "contract.harvest",
            "contract.notes",
            "contract.number",
            "contract.product",
            "contract.total",
            "contract.total_words",
            "partner.address",
            "partner.city",
            "partner.document",
            "partner.name",
            "partner.phone",
            "partner.state",
            "partner.state_registration",
            "partner.zip",
        ])
    );
    assert_eq!(
        with(|text| text.as_deref() == Some("")),
        BTreeSet::from([
            "contract.broker",
            "contract.broker_commission",
            "contract.payment_due_on",
            "contract.payment_term_days",
            "contract.premium_per_sack",
        ])
    );
}

/// The revision was frozen before `contract.quantity_or_value`: its document is the one of the pinned
/// key it stands for.
#[test]
fn the_quantity_or_value_prints_as_the_pinned_key_it_stands_for() {
    let by_quantity = contract(ContractKind::Sale);
    let by_value = ContractPrint {
        quantity_grams: None,
        ..contract(ContractKind::Sale)
    };
    for (contract, pinned_key) in [
        (by_quantity, "contract.quantity_sacks"),
        (by_value, "contract.total"),
    ] {
        let print = Print {
            name: pinned_key.to_string(),
            company: company("full"),
            record: RecordPrint::Contract {
                contract: Box::new(contract),
                partner: Some(person()),
            },
            free_values: json!({}),
        };
        let pinned = Case::read("variables_sale");
        let source = pinned.source.to_string().replace(
            &format!(r#""key":"{pinned_key}""#),
            r#""key":"contract.quantity_or_value""#,
        );
        assert_ne!(source, pinned.source.to_string(), "{pinned_key}");
        let swapped = Case {
            definition: parse_document_definition(&serde_json::from_str(&source).unwrap()).unwrap(),
            ..Case::read("variables_sale")
        };

        assert_eq!(
            swapped.printed_tree(&print, None),
            pinned.printed_tree(&print, None),
            "{pinned_key}"
        );
    }
}

#[test]
fn every_free_field_type_is_pinned() {
    let case = Case::read("free_fields");
    let used: BTreeSet<_> = case
        .definition
        .chips()
        .into_iter()
        .filter_map(|(_, chip)| match chip {
            Chip::FreeField(id) => case.definition.free_field(id),
            Chip::Variable(_) => None,
        })
        .map(|field| format!("{:?}", field.field_type))
        .collect();
    assert_eq!(
        used.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "Date",
            "LongText { max_chars: 1000 }",
            "Money",
            "Number { decimals: 0 }",
            "Number { decimals: 1 }",
            "Number { decimals: 2 }",
            "Number { decimals: 3 }",
            "ShortText { max_chars: 200 }",
        ]
    );
}

#[tokio::test]
async fn the_page_crossing_cases_cross_a_page() {
    for (name, last_before, moved) in [
        ("heading_moved_to_next_page", 47, json!(48)),
        ("signatures_moved_to_next_page", 45, json!("signatures")),
    ] {
        let case = Case::read(name);
        let pages = block_pages(&case.printed_tree(&case.prints[0], None)).await;
        assert_eq!(page_of(&pages, &json!(last_before)), 1, "{name}");
        assert_eq!(page_of(&pages, &moved), 2, "{name}");
    }
    for (name, crossing) in [("paragraph_across_pages", 20), ("list_across_pages", 35)] {
        let case = Case::read(name);
        let pages = block_pages(&case.printed_tree(&case.prints[0], None)).await;
        assert_eq!(page_of(&pages, &json!(crossing)), 1, "{name}");
        assert!(page_of(&pages, &json!(crossing + 1)) > 1, "{name}");
    }
}

#[tokio::test]
async fn the_block_markers_change_no_byte() {
    for name in CASES {
        let case = Case::read(name);
        let tree = case.printed_tree(&case.prints[0], None);
        let number_text = format::document_number(None);
        let mut outputs = Vec::new();
        for mut job in [
            document_job(&tree, &number_text, true),
            job_with_markers(&tree, &number_text, true, true),
        ] {
            job.svg_pages = limits().pages as usize;
            job.pdf = Some(PdfMeta {
                ident: ISSUED_ID.to_string(),
                timestamp: issued_at().with_timezone(&Sao_Paulo).fixed_offset(),
            });
            let rendered = run(job).await;
            outputs.push((rendered.page_count, rendered.svg_pages, rendered.pdf));
        }
        assert!(outputs[0] == outputs[1], "{name}");
    }
}

#[test]
fn a_tree_exactly_at_the_budget_and_a_ten_page_document_still_issue() {
    let case = Case::read("exactly_at_the_budget");
    let budget = limits().render_budget;
    let tree = case.printed_tree(&case.prints[0], Some(NUMBER));
    assert_eq!(tree.weight(&budget.weights), budget.weighted_chars);
    let pinned = |name: &str| {
        std::fs::read_to_string(revision_1_dir().join(name).join("full.pinned")).unwrap()
    };
    assert!(pinned("exactly_at_the_budget").contains("\nissued pdf "));
    assert!(pinned("ten_pages").starts_with("issued pages 10\n"));
}

#[test]
fn the_limits_of_revision_1_never_change() {
    let limits = limits();
    assert_eq!((limits.pages, limits.page_breaks), (10, 9));
    assert_eq!(
        limits.render_budget,
        RenderBudget {
            weighted_chars: 60_000,
            weights: RenderWeights {
                char: 1,
                line_break: 40,
                block: 80,
                list_item: 80,
                signature_line: 200,
                blank: 12,
            },
        }
    );
    assert_eq!(limits.long_text_line_feeds, 50);
    assert_eq!((limits.number.min, limits.number.max), (0, 100_000_000_000));
    assert_eq!(limits.money_max_cents, 10_000_000_000_000);
}

#[test]
fn the_program_and_its_fonts_are_the_frozen_files() {
    for (file, bytes, expected) in [
        (
            "document.typ",
            include_bytes!("document.typ").as_slice(),
            "d46b476011d211f3e05acedec4043cecc3ed37d0ce4df60cd9dc936e049bab33",
        ),
        (
            "DejaVuSans.ttf",
            include_bytes!("../../../../shared_kernel/src/typeset/fonts/DejaVuSans.ttf").as_slice(),
            "7da195a74c55bef988d0d48f9508bd5d849425c1770dba5d7bfc6ce9ed848954",
        ),
        (
            "DejaVuSans-Bold.ttf",
            include_bytes!("../../../../shared_kernel/src/typeset/fonts/DejaVuSans-Bold.ttf")
                .as_slice(),
            "e6476c1b80502924294eed40894c5b18e06c181444ca953e5334262df9c27724",
        ),
        (
            "DejaVuSans-Oblique.ttf",
            include_bytes!("../../../../shared_kernel/src/typeset/fonts/DejaVuSans-Oblique.ttf")
                .as_slice(),
            "4af75fa16ee6d3ad43e1ecec41862c24954af26a55c6bb1ebb27bd486a50f5f4",
        ),
        (
            "DejaVuSans-BoldOblique.ttf",
            include_bytes!(
                "../../../../shared_kernel/src/typeset/fonts/DejaVuSans-BoldOblique.ttf"
            )
            .as_slice(),
            "eb436dca0c2594b73d8b603b892e374fdfd8d885d25ffb4f18df4c4c0b49e50f",
        ),
    ] {
        assert_eq!(sha256(bytes), expected, "{file}");
    }
}

#[tokio::test]
async fn one_changed_value_in_the_program_changes_the_output() {
    let source = include_str!("document.typ");
    let case = Case::read("text_formatting");
    let builder = (
        "builder",
        case.tree(RenderValues::Bracketed),
        std::fs::read_to_string(case.dir.join("builder.pinned")).unwrap(),
    );
    let blanks = (
        "preview",
        case.printed_tree(&case.prints[1], None),
        std::fs::read_to_string(case.dir.join("blank_registers.pinned")).unwrap(),
    );
    let signed_case = Case::read("signatures_moved_to_next_page");
    let signed = (
        "preview",
        signed_case.printed_tree(&signed_case.prints[0], None),
        std::fs::read_to_string(signed_case.dir.join("filled.pinned")).unwrap(),
    );
    let copies = [
        (&builder, "10.5pt", "10.5pt"),
        (&builder, "size: 10.5pt", "size: 10.6pt"),
        (&builder, "leading: 0.65em", "leading: 0.66em"),
        (&builder, "margin: 25mm", "margin: 25.1mm"),
        (&builder, "footer-descent: 10.9mm", "footer-descent: 11mm"),
        (&builder, "rgb(17, 17, 17)", "rgb(17, 17, 18)"),
        (&builder, "rgb(241, 247, 242)", "rgb(241, 247, 243)"),
        (&builder, "{ 14pt }", "{ 14.1pt }"),
        (&blanks, "0.5pt + ink", "0.6pt + ink"),
        (&signed, "breakable: false", "breakable: true"),
    ];
    for ((kind, tree, pinned), from, to) in copies {
        let changed = source.replace(from, to);
        assert_eq!(changed == source, from == to, "{to}");
        let mut job = document_job(tree, &format::document_number(None), true);
        job.program = Program::new(DOCUMENT_PROGRAM.name(), String::leak(changed));
        job.svg_pages = limits().pages as usize;
        let rendered = run(job).await;
        let lines = preview_lines(
            kind,
            &PreviewPages {
                pages: rendered.svg_pages,
                page_count: rendered.page_count,
            },
        );
        assert_eq!(pinned.ends_with(&lines), from == to, "{to}");
    }
}
