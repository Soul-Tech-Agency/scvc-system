use chrono::{NaiveDate, TimeZone, Utc};
use shared_kernel::value_objects::{Address, AddressFields, Document, Phone};
use uuid::Uuid;

use crate::enterprise::value_objects::document_definition::{
    Align, BodyBlock, DataSource, DocumentDefinition, FreeField, FreeFieldId, FreeFieldType,
    HeadingLevel, Inline, Marks, PartnerRole, PlainInline, SignatureLine,
};
use crate::enterprise::value_objects::document_design::{
    AccentColor, DocumentDesign, DocumentFont, DocumentFooter, DocumentHeader, DocumentStyle,
    FooterCompanyItem, HeaderLogo, ImageBlock, SectionLook, Spacing, StylePreset, TableBlock,
    TableColumn, TableLook,
};
use crate::enterprise::value_objects::print_sources::{
    CompanyPrint, ContractKind, ContractPrint, FiscalPrint, PartnerPrint, PaymentModality, Pricing,
};
use crate::enterprise::value_objects::variable_key::VariableKey;

pub fn day(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

pub fn palmeiras() -> Address {
    Address::new(AddressFields {
        street: "Rua das Palmeiras".to_string(),
        number: "100".to_string(),
        complement: None,
        district: "Centro".to_string(),
        city: "Rio Verde".to_string(),
        city_code: "5218805".to_string(),
        state: "GO".to_string(),
        zip: "75901000".to_string(),
    })
    .unwrap()
}

pub fn company(with_profile: bool) -> CompanyPrint {
    CompanyPrint {
        name: "Cerealista Rio Verde".to_string(),
        document: Document::new("11222333000181").unwrap(),
        fiscal: with_profile.then(|| FiscalPrint {
            legal_name: "Cerealista Rio Verde Ltda.".to_string(),
            trade_name: None,
            state_registration: "123456789".to_string(),
            address: Some(palmeiras()),
        }),
    }
}

pub fn joao() -> PartnerPrint {
    PartnerPrint {
        id: Uuid::from_u128(1),
        name: "João da Silva".to_string(),
        document: Some(Document::new("52998224725").unwrap()),
        state_registration: Some("987654321".to_string()),
        address: Some(palmeiras()),
        phone: Some(Phone::new("64999991234").unwrap()),
        removed: false,
    }
}

pub fn agro_boa_safra() -> PartnerPrint {
    PartnerPrint {
        id: Uuid::from_u128(2),
        name: "Agro Boa Safra Ltda.".to_string(),
        document: Some(Document::new("11222333000181").unwrap()),
        state_registration: None,
        address: None,
        phone: None,
        removed: false,
    }
}

pub fn contract_004() -> ContractPrint {
    ContractPrint {
        id: Uuid::from_u128(4),
        kind: ContractKind::Purchase,
        number: Some("004/2026".to_string()),
        partner_id: Uuid::from_u128(1),
        product_name: Some("Soja".to_string()),
        harvest_name: Some("2026/27".to_string()),
        quantity_grams: 60_000_000,
        pricing: Pricing::Fixed {
            price_per_sack: 12_000,
        },
        premium_per_sack: None,
        total_value: Some(12_000_000),
        payment_modality: PaymentModality::Term,
        payment_term_days: Some(30),
        payment_due_on: None,
        delivery_from: day(2027, 2, 1),
        delivery_until: day(2027, 3, 31),
        notes: None,
        brokerage: None,
        created_at: Utc.with_ymd_and_hms(2026, 12, 5, 15, 0, 0).unwrap(),
        closed: false,
        removed: false,
    }
}

pub fn contract_005() -> ContractPrint {
    ContractPrint {
        id: Uuid::from_u128(5),
        number: Some("005/2026".to_string()),
        partner_id: Uuid::from_u128(2),
        quantity_grams: 30_000_000,
        pricing: Pricing::ToBeFixed,
        total_value: None,
        ..contract_004()
    }
}

pub fn t(text: &str) -> Inline {
    Inline::Text {
        text: text.to_string(),
        marks: Marks::default(),
    }
}

pub fn v(key: VariableKey) -> Inline {
    Inline::Variable {
        key,
        marks: Marks::default(),
    }
}

pub fn f(id: &str) -> Inline {
    Inline::FreeField {
        id: FreeFieldId::parse(id).unwrap(),
        marks: Marks::default(),
    }
}

pub fn paragraph(content: Vec<Inline>) -> BodyBlock {
    BodyBlock::Paragraph {
        align: Align::Justify,
        content,
    }
}

pub fn ac_71(source: DataSource) -> DocumentDefinition {
    use VariableKey::*;
    let role = match source {
        DataSource::SaleContract => PartnerRole::Buyer,
        _ => PartnerRole::Seller,
    };
    DocumentDefinition {
        data_source: source,
        partner_role: Some(role),
        free_fields: Vec::new(),
        body: vec![
            BodyBlock::Heading {
                level: HeadingLevel::Title,
                align: Align::Center,
                content: vec![
                    t("CONTRATO DE COMPRA E VENDA DE GRÃOS Nº "),
                    v(ContractNumber),
                ],
            },
            paragraph(vec![
                t("VENDEDOR: "),
                v(PartnerName),
                t(", CPF/CNPJ "),
                v(PartnerDocument),
                t(", inscrição estadual "),
                v(PartnerStateRegistration),
                t(", com endereço em "),
                v(PartnerAddress),
                t("."),
            ]),
            paragraph(vec![
                t("COMPRADORA: "),
                v(CompanyLegalName),
                t(", CNPJ "),
                v(CompanyDocument),
            ]),
            paragraph(vec![
                t("CLÁUSULA PRIMEIRA — O VENDEDOR vende "),
                v(ContractQuantitySacks),
                t(" ("),
                v(ContractQuantityKg),
                t(") de "),
                v(ContractProduct),
                t(", safra "),
                v(ContractHarvest),
                t(", ao preço de "),
                v(ContractPricePerSack),
                t(" ("),
                v(ContractPricePerSackWords),
                t(") por saca de 60 kg, no total de "),
                v(ContractTotal),
                t(" ("),
                v(ContractTotalWords),
                t(")."),
            ]),
            paragraph(vec![
                t("CLÁUSULA SEGUNDA — Entrega "),
                v(ContractDeliveryPeriod),
                t(". Pagamento: "),
                v(ContractPaymentCondition),
                t("."),
            ]),
            paragraph(vec![v(CompanyCity), t(", "), v(DateTodayWords), t(".")]),
        ],
        signatures: Some(vec![
            SignatureLine {
                label: vec![PlainInline::Text("VENDEDOR".to_string())],
                caption: vec![PlainInline::Variable(PartnerName)],
            },
            SignatureLine {
                label: vec![PlainInline::Text("COMPRADORA".to_string())],
                caption: vec![PlainInline::Variable(CompanyLegalName)],
            },
        ]),
        design: None,
    }
}

pub fn free_field(id: &str, label: &str, field_type: FreeFieldType, required: bool) -> FreeField {
    FreeField {
        id: FreeFieldId::parse(id).unwrap(),
        label: label.to_string(),
        field_type,
        required,
    }
}

pub fn ac_72() -> DocumentDefinition {
    use VariableKey::*;
    DocumentDefinition {
        data_source: DataSource::Partner,
        partner_role: Some(PartnerRole::Producer),
        free_fields: vec![
            free_field(
                "f_produtox",
                "Produto",
                FreeFieldType::ShortText { max_chars: 60 },
                true,
            ),
            free_field(
                "f_qtdsacas",
                "Quantidade (sacas)",
                FreeFieldType::Number { decimals: 2 },
                true,
            ),
            free_field("f_precosca", "Preço por saca", FreeFieldType::Money, false),
            free_field("f_dataentr", "Data da entrega", FreeFieldType::Date, false),
            free_field(
                "f_formapag",
                "Forma de pagamento",
                FreeFieldType::ShortText { max_chars: 60 },
                false,
            ),
            free_field(
                "f_observac",
                "Observações",
                FreeFieldType::LongText { max_chars: 1_000 },
                false,
            ),
        ],
        body: vec![
            BodyBlock::Heading {
                level: HeadingLevel::Title,
                align: Align::Center,
                content: vec![t("FICHA DE COMPRA "), v(DocumentNumber)],
            },
            paragraph(vec![
                t("Produtor: "),
                v(PartnerName),
                t(" — CPF/CNPJ: "),
                v(PartnerDocument),
                t(" — IE: "),
                v(PartnerStateRegistration),
            ]),
            paragraph(vec![
                t("Endereço: "),
                v(PartnerAddress),
                t(" — Telefone: "),
                v(PartnerPhone),
            ]),
            paragraph(vec![
                t("Produto: "),
                f("f_produtox"),
                t(" — Quantidade: "),
                f("f_qtdsacas"),
                t(" sc — Preço: "),
                f("f_precosca"),
                t(" por saca"),
            ]),
            paragraph(vec![
                t("Entrega: "),
                f("f_dataentr"),
                t(" — Pagamento: "),
                f("f_formapag"),
            ]),
            paragraph(vec![t("Obs.: "), f("f_observac")]),
            paragraph(vec![v(CompanyCity), t(", "), v(DateToday), t(".")]),
        ],
        signatures: Some(vec![
            SignatureLine {
                label: vec![PlainInline::Text("PRODUTOR".to_string())],
                caption: vec![PlainInline::Variable(PartnerName)],
            },
            SignatureLine {
                label: vec![PlainInline::Text("COMPRADOR".to_string())],
                caption: vec![PlainInline::Variable(CompanyName)],
            },
        ]),
        design: None,
    }
}

pub fn table(rows: Vec<Vec<Vec<Inline>>>) -> TableBlock {
    TableBlock {
        look: TableLook::Bands,
        header_row: true,
        columns: vec![
            TableColumn {
                width: 1,
                align: Align::Left,
            };
            rows.first().map_or(1, Vec::len)
        ],
        rows,
    }
}

pub fn designed() -> DocumentDefinition {
    DocumentDefinition {
        data_source: DataSource::PurchaseContract,
        partner_role: Some(PartnerRole::Seller),
        body: vec![
            BodyBlock::Image(ImageBlock {
                image_id: Uuid::from_u128(11),
                width_mm: 60,
                align: Align::Center,
            }),
            BodyBlock::Table(table(vec![
                vec![vec![t("Vendedor")], vec![t("Documento")]],
                vec![
                    vec![v(VariableKey::PartnerName)],
                    vec![v(VariableKey::PartnerDocument)],
                ],
            ])),
        ],
        design: Some(DocumentDesign {
            style: DocumentStyle {
                preset: StylePreset::Campo,
                accent: AccentColor::parse("#1F6B3A").unwrap(),
                font: DocumentFont::DejavuSans,
                section: SectionLook::Boxed,
                spacing: Spacing::Normal,
            },
            header: Some(DocumentHeader {
                logo: HeaderLogo::Template(Some(Uuid::from_u128(12))),
                title: "Contrato de compra".to_string(),
                subtitle: None,
            }),
            footer: Some(DocumentFooter {
                company: vec![FooterCompanyItem::Name, FooterCompanyItem::Document],
                text: Some("Telefone (64) 3000-0000".to_string()),
            }),
        }),
        ..DocumentDefinition::empty()
    }
}

pub fn with_company_logo() -> DocumentDefinition {
    DocumentDefinition {
        design: Some(DocumentDesign {
            header: Some(DocumentHeader {
                logo: HeaderLogo::Company,
                title: "Ficha de compra".to_string(),
                subtitle: None,
            }),
            ..DocumentDesign::CLASSICO
        }),
        ..ac_72()
    }
}
