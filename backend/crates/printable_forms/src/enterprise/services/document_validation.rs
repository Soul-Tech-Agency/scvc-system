use std::collections::{BTreeSet, HashMap, HashSet};

use shared_kernel::PathMessage;
use shared_kernel::print_image::{ImagePurpose, PRINT_BYTES};
use shared_kernel::text::normalize_for_search;
use shared_kernel::typeset::MAX_FILE_BYTES;
use shared_kernel::value_objects::CompanyKind;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};
use uuid::Uuid;

use crate::enterprise::value_objects::document_catalog::DocumentCatalog;
use crate::enterprise::value_objects::document_definition::{
    Chip, DataSource, DocumentDefinition, FreeFieldId, FreeFieldType, Inline, PartnerRole,
    PlainInline, plain_text_chars,
};
use crate::enterprise::value_objects::document_design::{DocumentDesign, HeaderLogo};
use crate::enterprise::value_objects::template_limits::{
    DocumentLimits, TemplateLimits, pt_br_count,
};

pub const INVALID_VALUE: &str = "Valor inválido.";
pub const KIND_UNAVAILABLE: &str = "Este tipo de modelo ainda não está disponível.";
pub const UNPRINTABLE_TEXT: &str = "O texto tem caracteres que não podem ser impressos.";
pub const VARIABLE_NOT_OFFERED: &str = "Esta variável não existe para os dados escolhidos.";
pub const FREE_FIELD_REMOVED: &str = "Este campo livre foi removido.";
pub const FREE_FIELD_IN_TEXT: &str = "Este campo está no texto. Remova-o do texto antes.";
pub const FREE_FIELD_REPEATED: &str = "Este campo livre está repetido.";
pub const FREE_FIELD_TYPE_CHANGED: &str =
    "Este campo já teve outro tipo em uma versão publicada. Crie um campo novo.";
pub const FREE_FIELD_LABEL_REPEATED: &str = "Já existe um campo livre com este rótulo.";
pub const FREE_FIELD_LABEL_EMPTY: &str = "Escreva o rótulo do campo livre.";
pub const EMPTY_BODY: &str = "Escreva o texto do documento.";
pub const SIGNATURE_LABEL_EMPTY: &str = "Escreva o rótulo da assinatura.";
pub const TOO_MANY_PAGES_ON_PUBLISH: &str =
    "O documento passa de 10 páginas. Encurte o texto ou divida em dois modelos.";
pub const ACCENT_TOO_LIGHT: &str =
    "Esta cor é clara demais para ler no papel. Escolha uma cor mais escura.";
pub const IMAGE_NOT_FOUND: &str = "Imagem não encontrada. Envie a imagem de novo.";
pub const HEADER_TITLE_EMPTY: &str = "Escreva o título do cabeçalho.";
pub const HEADER_LOGO_EMPTY: &str = "Escolha o logotipo do cabeçalho.";
pub const IMAGES_TOO_HEAVY: &str = "As imagens do documento passam do limite de 6 MB no total. Remova uma imagem ou use uma menor.";
const REMOVED_FIELD: &str = "este campo";
const MIN_ACCENT_CONTRAST: f64 = 4.5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelOneRefusal {
    NotFound,
    Invalid(Vec<PathMessage>),
}

pub fn unprintable_offset(text: &str, covers: &dyn Fn(&str) -> Option<usize>) -> Option<usize> {
    let control = text.chars().position(|character| {
        matches!(
            character.general_category(),
            GeneralCategory::Control
                | GeneralCategory::Format
                | GeneralCategory::LineSeparator
                | GeneralCategory::ParagraphSeparator
        )
    });
    match (control, covers(text)) {
        (Some(control), Some(uncovered)) => Some(control.min(uncovered)),
        (control, uncovered) => control.or(uncovered),
    }
}

pub fn narrow_columns(definition: &DocumentDefinition, paths: &[String]) -> Vec<PathMessage> {
    column_messages(definition, paths, |label| {
        format!("Coluna estreita demais para {label}. Aumente a largura.")
    })
}

pub fn tight_columns(definition: &DocumentDefinition, paths: &[String]) -> Vec<PathMessage> {
    column_messages(definition, paths, |label| {
        format!(
            "Um CNPJ com letras ocupa duas linhas na coluna de {label}. Para evitar, aumente a largura."
        )
    })
}

fn column_messages(
    definition: &DocumentDefinition,
    paths: &[String],
    message: impl Fn(&str) -> String,
) -> Vec<PathMessage> {
    definition
        .chips()
        .into_iter()
        .filter(|(path, _)| paths.contains(path))
        .map(|(path, chip)| {
            let label = match chip {
                Chip::Variable(key) => DocumentCatalog::CURRENT
                    .variable(key)
                    .map(|variable| variable.label),
                Chip::FreeField(id) => definition.free_field(id).map(|field| field.label.as_str()),
            };
            let label = label.unwrap_or(REMOVED_FIELD);
            PathMessage::new(path, message(label))
        })
        .collect()
}

pub fn check_level_one(
    definition: &DocumentDefinition,
    company_kind: CompanyKind,
    stored_draft: Option<&DocumentDefinition>,
    limits: &DocumentLimits,
    covers: &dyn Fn(&str) -> Option<usize>,
) -> Result<(), LevelOneRefusal> {
    if definition.data_source == DataSource::PurchaseContract && company_kind == CompanyKind::Farm {
        return Err(LevelOneRefusal::NotFound);
    }

    let mut details = Vec::new();
    if !PartnerRole::fits(definition.partner_role, definition.data_source) {
        details.push(PathMessage::new("partner_role", INVALID_VALUE));
    }
    check_free_fields(definition, limits, covers, &mut details);
    check_body(definition, limits, covers, &mut details);
    check_signatures(definition, limits, covers, &mut details);
    if let Some(design) = &definition.design {
        check_design(design, covers, &mut details);
        check_images_and_tables(definition, &mut details);
    }
    if definition.chips().len() > limits.chips {
        details.push(PathMessage::new(
            "body",
            format!(
                "O texto pode ter no máximo {} variáveis.",
                pt_br_count(limits.chips as u64)
            ),
        ));
    }
    if let Some(stored) = stored_draft {
        details.extend(removal_guard(definition, stored));
    }

    if details.is_empty() {
        Ok(())
    } else {
        Err(LevelOneRefusal::Invalid(details))
    }
}

fn check_free_fields(
    definition: &DocumentDefinition,
    limits: &DocumentLimits,
    covers: &dyn Fn(&str) -> Option<usize>,
    details: &mut Vec<PathMessage>,
) {
    if definition.free_fields.len() > limits.free_fields {
        details.push(PathMessage::new(
            "free_fields",
            format!(
                "O modelo pode ter no máximo {} campos livres.",
                pt_br_count(limits.free_fields as u64)
            ),
        ));
    }
    let mut seen = HashSet::new();
    for field in &definition.free_fields {
        let base = format!("free_fields.{}", field.id.as_str());
        if !seen.insert(&field.id) {
            details.push(PathMessage::new(base.clone(), FREE_FIELD_REPEATED));
        }
        if field.label.chars().count() > limits.free_field_label {
            details.push(PathMessage::new(
                format!("{base}.label"),
                format!(
                    "O rótulo pode ter no máximo {} caracteres.",
                    pt_br_count(limits.free_field_label as u64)
                ),
            ));
        }
        if unprintable_offset(&field.label, covers).is_some() {
            details.push(PathMessage::new(format!("{base}.label"), UNPRINTABLE_TEXT));
        }
        match field.field_type {
            FreeFieldType::ShortText { max_chars } => {
                let range = limits.short_text_max_chars;
                if !(range.min..=range.max).contains(&max_chars) {
                    details.push(PathMessage::new(
                        format!("{base}.max_chars"),
                        format!(
                            "O limite do texto curto é de {} a {} caracteres.",
                            pt_br_count(range.min.into()),
                            pt_br_count(range.max.into())
                        ),
                    ));
                }
            }
            FreeFieldType::LongText { max_chars } => {
                let range = limits.long_text_max_chars;
                if !(range.min..=range.max).contains(&max_chars) {
                    details.push(PathMessage::new(
                        format!("{base}.max_chars"),
                        format!(
                            "O limite do texto longo é de {} a {} caracteres.",
                            pt_br_count(range.min.into()),
                            pt_br_count(range.max.into())
                        ),
                    ));
                }
            }
            FreeFieldType::Number { decimals } => {
                if decimals > limits.number.max_decimals {
                    details.push(PathMessage::new(
                        format!("{base}.decimals"),
                        format!(
                            "Use no máximo {} casas decimais.",
                            limits.number.max_decimals
                        ),
                    ));
                }
            }
            FreeFieldType::Money | FreeFieldType::Date => {}
        }
    }
}

fn check_body(
    definition: &DocumentDefinition,
    limits: &DocumentLimits,
    covers: &dyn Fn(&str) -> Option<usize>,
    details: &mut Vec<PathMessage>,
) {
    if definition.body_chars() > limits.chars {
        details.push(PathMessage::new(
            "body",
            format!(
                "O texto pode ter no máximo {} caracteres.",
                pt_br_count(limits.chars as u64)
            ),
        ));
    }
    if definition.body_blocks() > limits.body_blocks {
        details.push(PathMessage::new(
            "body",
            format!(
                "O texto pode ter no máximo {} parágrafos.",
                pt_br_count(limits.body_blocks as u64)
            ),
        ));
    }
    for (path, node) in definition.body_nodes() {
        if let Inline::Text { text, .. } = node
            && let Some(offset) = unprintable_offset(text, covers)
        {
            details.push(PathMessage::new(path, UNPRINTABLE_TEXT).at_offset(offset));
        }
    }
}

fn check_signatures(
    definition: &DocumentDefinition,
    limits: &DocumentLimits,
    covers: &dyn Fn(&str) -> Option<usize>,
    details: &mut Vec<PathMessage>,
) {
    let Some(lines) = &definition.signatures else {
        return;
    };
    let range = limits.signature_lines;
    if !(range.min as usize..=range.max as usize).contains(&lines.len()) {
        details.push(PathMessage::new(
            "signatures.lines",
            format!(
                "As assinaturas têm de {} a {} linhas.",
                range.min, range.max
            ),
        ));
    }
    for (i, line) in lines.iter().enumerate() {
        if plain_text_chars(&line.label) > limits.signature_label {
            details.push(PathMessage::new(
                format!("signatures.lines.{i}.label"),
                format!(
                    "O rótulo pode ter no máximo {} caracteres.",
                    pt_br_count(limits.signature_label as u64)
                ),
            ));
        }
        if plain_text_chars(&line.caption) > limits.signature_caption {
            details.push(PathMessage::new(
                format!("signatures.lines.{i}.caption"),
                format!(
                    "A legenda pode ter no máximo {} caracteres.",
                    pt_br_count(limits.signature_caption as u64)
                ),
            ));
        }
    }
    for (path, node) in definition.signature_nodes() {
        if let PlainInline::Text(text) = node
            && let Some(offset) = unprintable_offset(text, covers)
        {
            details.push(PathMessage::new(path, UNPRINTABLE_TEXT).at_offset(offset));
        }
    }
}

fn check_design(
    design: &DocumentDesign,
    covers: &dyn Fn(&str) -> Option<usize>,
    details: &mut Vec<PathMessage>,
) {
    if design.style.accent.contrast_on_white() < MIN_ACCENT_CONTRAST {
        details.push(PathMessage::new("style.accent", ACCENT_TOO_LIGHT));
    }
    let limits = TemplateLimits::CURRENT.designed;
    let header = design.header.as_ref();
    let texts = [
        (
            "header.title",
            "O título",
            header.map(|header| &header.title),
            limits.header_title,
        ),
        (
            "header.subtitle",
            "O subtítulo",
            header.and_then(|header| header.subtitle.as_ref()),
            limits.header_subtitle,
        ),
        (
            "footer.text",
            "O texto do rodapé",
            design
                .footer
                .as_ref()
                .and_then(|footer| footer.text.as_ref()),
            limits.footer_text,
        ),
    ];
    for (path, name, text, max) in texts {
        let Some(text) = text else {
            continue;
        };
        if text.chars().count() > max {
            details.push(PathMessage::new(
                path,
                format!(
                    "{name} pode ter no máximo {} caracteres.",
                    pt_br_count(max as u64)
                ),
            ));
        }
        if let Some(offset) = unprintable_offset(text, covers) {
            details.push(PathMessage::new(path, UNPRINTABLE_TEXT).at_offset(offset));
        }
    }
}

fn check_images_and_tables(definition: &DocumentDefinition, details: &mut Vec<PathMessage>) {
    let limits = TemplateLimits::CURRENT.designed;
    if definition.images().count() > limits.images {
        details.push(PathMessage::new(
            "body",
            format!(
                "O documento pode ter no máximo {} imagens.",
                pt_br_count(limits.images as u64)
            ),
        ));
    }
    let width = limits.image_width_mm;
    for (i, image) in definition.images() {
        if !(width.min..=width.max).contains(&image.width_mm) {
            details.push(PathMessage::new(
                format!("body.{i}.width_mm"),
                format!(
                    "A largura da imagem deve ficar entre {} e {} mm.",
                    width.min, width.max
                ),
            ));
        }
    }
    let mut cells = 0;
    for (i, table) in definition.tables() {
        cells += table.cells();
        for (count, max, unit) in [
            (table.columns.len(), limits.table_columns, "colunas"),
            (table.rows.len(), limits.table_rows, "linhas"),
            (table.cells(), limits.table_cells, "células"),
        ] {
            if count > max {
                details.push(PathMessage::new(
                    format!("body.{i}"),
                    format!(
                        "A tabela pode ter no máximo {} {unit}.",
                        pt_br_count(max as u64)
                    ),
                ));
            }
        }
    }
    if cells > limits.document_cells {
        details.push(PathMessage::new(
            "body",
            format!(
                "O documento pode ter no máximo {} células de tabela.",
                pt_br_count(limits.document_cells as u64)
            ),
        ));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibraryImage {
    pub purpose: ImagePurpose,
    pub size_bytes: usize,
}

/// What a definition's images break: one the company doesn't have for that place, or files too
/// heavy together. The company's logo counts as the heaviest one it may be.
pub fn refused_images(
    definition: &DocumentDefinition,
    company_images: &HashMap<Uuid, LibraryImage>,
) -> Vec<PathMessage> {
    let used = definition.image_ids();
    let missing: Vec<PathMessage> = used
        .iter()
        .filter(|(_, id, purpose)| {
            company_images.get(id).map(|image| image.purpose) != Some(*purpose)
        })
        .map(|(path, _, _)| PathMessage::new(path.clone(), IMAGE_NOT_FOUND))
        .collect();
    if !missing.is_empty() {
        return missing;
    }
    let ids: HashSet<Uuid> = used.iter().map(|(_, id, _)| *id).collect();
    let bytes: usize = ids
        .iter()
        .filter_map(|id| company_images.get(id))
        .map(|image| image.size_bytes)
        .sum();
    let company_logo = if definition.header_logo() == Some(HeaderLogo::Company) {
        PRINT_BYTES
    } else {
        0
    };
    if bytes + company_logo > MAX_FILE_BYTES {
        return vec![PathMessage::new("body", IMAGES_TOO_HEAVY)];
    }
    Vec::new()
}

fn removal_guard(definition: &DocumentDefinition, stored: &DocumentDefinition) -> Vec<PathMessage> {
    let used: HashSet<&FreeFieldId> = definition
        .chips()
        .into_iter()
        .filter_map(|(_, chip)| match chip {
            Chip::FreeField(id) => Some(id),
            Chip::Variable(_) => None,
        })
        .collect();
    let removed: BTreeSet<&FreeFieldId> = stored
        .free_fields
        .iter()
        .map(|field| &field.id)
        .filter(|id| definition.free_field(id).is_none() && used.contains(id))
        .collect();
    removed
        .into_iter()
        .map(|id| PathMessage::new(format!("free_fields.{}", id.as_str()), FREE_FIELD_IN_TEXT))
        .collect()
}

pub fn incomplete_items(definition: &DocumentDefinition) -> Vec<PathMessage> {
    let mut details = Vec::new();
    let header = definition
        .design
        .as_ref()
        .and_then(|design| design.header.as_ref());
    if let Some(header) = header {
        match header.logo {
            HeaderLogo::Template(None) => {
                details.push(PathMessage::new("header.logo.logo_id", HEADER_LOGO_EMPTY));
            }
            HeaderLogo::Template(Some(_)) | HeaderLogo::Company | HeaderLogo::None => {}
        }
        if header.title.trim().is_empty() {
            details.push(PathMessage::new("header.title", HEADER_TITLE_EMPTY));
        }
    }
    if !definition.has_text() {
        details.push(PathMessage::new("body", EMPTY_BODY));
    }
    for (path, chip) in definition.chips() {
        match chip {
            Chip::Variable(key) if !key.offered_by(definition.data_source) => {
                details.push(PathMessage::new(path, VARIABLE_NOT_OFFERED));
            }
            Chip::FreeField(id) if definition.free_field(id).is_none() => {
                details.push(PathMessage::new(path, FREE_FIELD_REMOVED));
            }
            Chip::Variable(_) | Chip::FreeField(_) => {}
        }
    }
    let mut labels = HashSet::new();
    for field in &definition.free_fields {
        let path = format!("free_fields.{}.label", field.id.as_str());
        let normalized = normalize_for_search(&field.label);
        let key = if normalized.is_empty() {
            field.label.trim().to_string()
        } else {
            normalized
        };
        if field.label.trim().is_empty() {
            details.push(PathMessage::new(path, FREE_FIELD_LABEL_EMPTY));
        } else if !labels.insert(key) {
            details.push(PathMessage::new(path, FREE_FIELD_LABEL_REPEATED));
        }
    }
    for (i, line) in definition.signatures.iter().flatten().enumerate() {
        let has_label = line.label.iter().any(|node| match node {
            PlainInline::Text(text) => !text.trim().is_empty(),
            PlainInline::Variable(_) | PlainInline::FreeField(_) => true,
        });
        if !has_label {
            details.push(PathMessage::new(
                format!("signatures.lines.{i}.label"),
                SIGNATURE_LABEL_EMPTY,
            ));
        }
    }
    details
}

pub fn ids_stable(
    definition: &DocumentDefinition,
    published: &[DocumentDefinition],
) -> Vec<PathMessage> {
    definition
        .free_fields
        .iter()
        .filter(|field| {
            published.iter().any(|earlier| {
                earlier
                    .free_field(&field.id)
                    .is_some_and(|old| old.field_type.key() != field.field_type.key())
            })
        })
        .map(|field| {
            PathMessage::new(
                format!("free_fields.{}", field.id.as_str()),
                FREE_FIELD_TYPE_CHANGED,
            )
        })
        .collect()
}

pub fn page_break_overflow(
    definition: &DocumentDefinition,
    limits: &DocumentLimits,
) -> Option<PathMessage> {
    (definition.page_breaks() > limits.page_breaks)
        .then(|| PathMessage::new("body", TOO_MANY_PAGES_ON_PUBLISH))
}

pub fn check_level_two(
    definition: &DocumentDefinition,
    published: &[DocumentDefinition],
    limits: &DocumentLimits,
) -> Vec<PathMessage> {
    let mut details = incomplete_items(definition);
    details.extend(ids_stable(definition, published));
    details.extend(page_break_overflow(definition, limits));
    details
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::services::fixtures;
    use crate::enterprise::value_objects::document_definition::{
        Align, BodyBlock, FreeField, HeadingLevel, ListStyle, Marks, SignatureLine,
    };
    use crate::enterprise::value_objects::document_design::{AccentColor, ImageBlock};
    use crate::enterprise::value_objects::template_limits::TemplateLimits;
    use crate::enterprise::value_objects::variable_key::VariableKey;

    const LIMITS: DocumentLimits = TemplateLimits::CURRENT.document;

    fn all_covered(_: &str) -> Option<usize> {
        None
    }

    fn id(value: &str) -> FreeFieldId {
        FreeFieldId::parse(value).unwrap()
    }

    fn text(value: &str) -> Inline {
        Inline::Text {
            text: value.to_string(),
            marks: Marks::default(),
        }
    }

    fn variable(key: VariableKey) -> Inline {
        Inline::Variable {
            key,
            marks: Marks::default(),
        }
    }

    fn chip(value: &str) -> Inline {
        Inline::FreeField {
            id: id(value),
            marks: Marks::default(),
        }
    }

    fn paragraph(content: Vec<Inline>) -> BodyBlock {
        BodyBlock::Paragraph {
            align: Align::Justify,
            content,
        }
    }

    fn field(value: &str, label: &str, field_type: FreeFieldType) -> FreeField {
        FreeField {
            id: id(value),
            label: label.to_string(),
            field_type,
            required: false,
        }
    }

    fn short(value: &str, label: &str) -> FreeField {
        field(value, label, FreeFieldType::ShortText { max_chars: 60 })
    }

    fn document(body: Vec<BodyBlock>) -> DocumentDefinition {
        DocumentDefinition {
            body,
            ..DocumentDefinition::empty()
        }
    }

    fn line(label: &str, caption: Vec<PlainInline>) -> SignatureLine {
        SignatureLine {
            label: if label.is_empty() {
                Vec::new()
            } else {
                vec![PlainInline::Text(label.to_string())]
            },
            caption,
        }
    }

    fn level_one(definition: &DocumentDefinition) -> Vec<PathMessage> {
        match check_level_one(
            definition,
            CompanyKind::GrainMerchant,
            None,
            &LIMITS,
            &all_covered,
        ) {
            Ok(()) => Vec::new(),
            Err(LevelOneRefusal::Invalid(details)) => details,
            Err(LevelOneRefusal::NotFound) => panic!("not found"),
        }
    }

    fn messages(details: &[PathMessage]) -> Vec<(&str, &str)> {
        details
            .iter()
            .map(|detail| (detail.path.as_str(), detail.message.as_str()))
            .collect()
    }

    #[test]
    fn the_empty_document_passes_level_one() {
        assert!(level_one(&DocumentDefinition::empty()).is_empty());
    }

    #[test]
    fn a_purchase_contract_on_a_farm_is_not_found_and_on_a_merchant_passes() {
        let definition = DocumentDefinition {
            data_source: DataSource::PurchaseContract,
            partner_role: Some(PartnerRole::Seller),
            ..DocumentDefinition::empty()
        };
        assert_eq!(
            check_level_one(&definition, CompanyKind::Farm, None, &LIMITS, &all_covered),
            Err(LevelOneRefusal::NotFound)
        );
        assert!(level_one(&definition).is_empty());
    }

    #[test]
    fn a_sale_contract_serves_a_farm() {
        let definition = DocumentDefinition {
            data_source: DataSource::SaleContract,
            partner_role: Some(PartnerRole::Buyer),
            ..DocumentDefinition::empty()
        };
        assert_eq!(
            check_level_one(&definition, CompanyKind::Farm, None, &LIMITS, &all_covered),
            Ok(())
        );
    }

    #[test]
    fn refuses_a_partner_role_that_does_not_fit_the_source() {
        let definition = DocumentDefinition {
            data_source: DataSource::SaleContract,
            partner_role: Some(PartnerRole::Seller),
            ..DocumentDefinition::empty()
        };
        assert_eq!(
            messages(&level_one(&definition)),
            [("partner_role", INVALID_VALUE)]
        );
    }

    #[test]
    fn refuses_more_than_fifty_thousand_body_characters() {
        let at_limit = document(vec![paragraph(vec![
            text(&"a".repeat(49_998)),
            variable(VariableKey::CompanyName),
            Inline::LineBreak,
        ])]);
        assert!(level_one(&at_limit).is_empty());
        let over = document(vec![paragraph(vec![
            text(&"ã".repeat(49_999)),
            variable(VariableKey::CompanyName),
            Inline::LineBreak,
        ])]);
        assert_eq!(
            messages(&level_one(&over)),
            [("body", "O texto pode ter no máximo 50.000 caracteres.")]
        );
    }

    #[test]
    fn refuses_more_than_three_hundred_chips_across_body_and_signatures() {
        let chips: Vec<Inline> = (0..299)
            .map(|_| variable(VariableKey::CompanyName))
            .collect();
        let mut definition = document(vec![paragraph(chips)]);
        definition.signatures = Some(vec![line(
            "VENDEDOR",
            vec![PlainInline::Variable(VariableKey::CompanyName)],
        )]);
        assert!(level_one(&definition).is_empty());
        definition.signatures = Some(vec![line(
            "VENDEDOR",
            vec![
                PlainInline::Variable(VariableKey::CompanyName),
                PlainInline::Variable(VariableKey::CompanyCity),
            ],
        )]);
        assert_eq!(
            messages(&level_one(&definition)),
            [("body", "O texto pode ter no máximo 300 variáveis.")]
        );
    }

    #[test]
    fn refuses_more_than_a_thousand_body_blocks_counting_list_items_and_breaks() {
        let mut body: Vec<BodyBlock> = (0..998).map(|_| paragraph(Vec::new())).collect();
        body.push(BodyBlock::List {
            style: ListStyle::Bulleted,
            align: Align::Left,
            items: vec![Vec::new(), Vec::new()],
        });
        assert!(level_one(&document(body.clone())).is_empty());
        body.push(BodyBlock::PageBreak);
        assert_eq!(
            messages(&level_one(&document(body))),
            [("body", "O texto pode ter no máximo 1.000 parágrafos.")]
        );
    }

    #[test]
    fn refuses_more_than_thirty_free_fields() {
        let ids = [
            "f_aaaaaaaa",
            "f_aaaaaaab",
            "f_aaaaaaac",
            "f_aaaaaaad",
            "f_aaaaaaae",
            "f_aaaaaaaf",
            "f_aaaaaaag",
            "f_aaaaaaah",
            "f_aaaaaaai",
            "f_aaaaaaaj",
            "f_aaaaaaak",
            "f_aaaaaaal",
            "f_aaaaaaam",
            "f_aaaaaaan",
            "f_aaaaaaao",
            "f_aaaaaaap",
            "f_aaaaaaaq",
            "f_aaaaaaar",
            "f_aaaaaaas",
            "f_aaaaaaat",
            "f_aaaaaaau",
            "f_aaaaaaav",
            "f_aaaaaaaw",
            "f_aaaaaaax",
            "f_aaaaaaay",
            "f_aaaaaaaz",
            "f_aaaaaaa2",
            "f_aaaaaaa3",
            "f_aaaaaaa4",
            "f_aaaaaaa5",
            "f_aaaaaaa6",
        ];
        let mut definition = DocumentDefinition::empty();
        definition.free_fields = ids[..30]
            .iter()
            .enumerate()
            .map(|(index, value)| short(value, &format!("Campo {index}")))
            .collect();
        assert!(level_one(&definition).is_empty());
        definition.free_fields.push(short(ids[30], "Campo 30"));
        assert_eq!(
            messages(&level_one(&definition)),
            [(
                "free_fields",
                "O modelo pode ter no máximo 30 campos livres."
            )]
        );
    }

    #[test]
    fn refuses_a_repeated_free_field_id() {
        let mut definition = DocumentDefinition::empty();
        definition.free_fields = vec![short("f_localent", "Local"), short("f_localent", "Lugar")];
        assert_eq!(
            messages(&level_one(&definition)),
            [("free_fields.f_localent", FREE_FIELD_REPEATED)]
        );
    }

    #[test]
    fn refuses_a_free_field_label_over_forty_characters() {
        let mut definition = DocumentDefinition::empty();
        definition.free_fields = vec![short("f_localent", &"ç".repeat(40))];
        assert!(level_one(&definition).is_empty());
        definition.free_fields = vec![short("f_localent", &"ç".repeat(41))];
        assert_eq!(
            messages(&level_one(&definition)),
            [(
                "free_fields.f_localent.label",
                "O rótulo pode ter no máximo 40 caracteres."
            )]
        );
    }

    #[test]
    fn refuses_free_field_settings_outside_their_ranges() {
        let mut definition = DocumentDefinition::empty();
        definition.free_fields = vec![
            field(
                "f_aaaaaaaa",
                "A",
                FreeFieldType::ShortText { max_chars: 200 },
            ),
            field(
                "f_bbbbbbbb",
                "B",
                FreeFieldType::LongText { max_chars: 1_000 },
            ),
            field("f_cccccccc", "C", FreeFieldType::Number { decimals: 3 }),
            field("f_dddddddd", "D", FreeFieldType::ShortText { max_chars: 1 }),
        ];
        assert!(level_one(&definition).is_empty());
        definition.free_fields = vec![
            field(
                "f_aaaaaaaa",
                "A",
                FreeFieldType::ShortText { max_chars: 201 },
            ),
            field(
                "f_bbbbbbbb",
                "B",
                FreeFieldType::LongText { max_chars: 1_001 },
            ),
            field("f_cccccccc", "C", FreeFieldType::Number { decimals: 4 }),
            field("f_dddddddd", "D", FreeFieldType::ShortText { max_chars: 0 }),
        ];
        assert_eq!(
            messages(&level_one(&definition)),
            [
                (
                    "free_fields.f_aaaaaaaa.max_chars",
                    "O limite do texto curto é de 1 a 200 caracteres."
                ),
                (
                    "free_fields.f_bbbbbbbb.max_chars",
                    "O limite do texto longo é de 1 a 1.000 caracteres."
                ),
                (
                    "free_fields.f_cccccccc.decimals",
                    "Use no máximo 3 casas decimais."
                ),
                (
                    "free_fields.f_dddddddd.max_chars",
                    "O limite do texto curto é de 1 a 200 caracteres."
                ),
            ]
        );
    }

    #[test]
    fn refuses_control_format_and_separator_characters_in_a_text_node_with_the_offset() {
        for (sample, offset) in [
            ("ab\ncd", 2),
            ("a\tb", 1),
            ("ab\u{200B}", 2),
            ("\u{202E}x", 0),
            ("x\u{2028}", 1),
            ("x\u{2029}", 1),
            ("sí\u{AD}laba", 2),
        ] {
            let definition = document(vec![paragraph(vec![text("ok"), text(sample)])]);
            assert_eq!(
                level_one(&definition),
                [PathMessage::new("body.0.content.1", UNPRINTABLE_TEXT).at_offset(offset)],
                "{sample:?}"
            );
        }
    }

    #[test]
    fn refuses_a_character_the_fonts_cannot_draw_with_its_scalar_offset() {
        let definition = document(vec![
            paragraph(vec![text("Olá")]),
            BodyBlock::List {
                style: ListStyle::Numbered,
                align: Align::Justify,
                items: vec![
                    vec![text("ok")],
                    vec![variable(VariableKey::CompanyName), text("ção 😀")],
                ],
            },
        ]);
        let emoji = |value: &str| value.chars().position(|character| character == '😀');
        assert_eq!(
            check_level_one(&definition, CompanyKind::Farm, None, &LIMITS, &emoji),
            Err(LevelOneRefusal::Invalid(vec![
                PathMessage::new("body.1.items.1.content.1", UNPRINTABLE_TEXT).at_offset(4)
            ]))
        );
    }

    #[test]
    fn the_first_offending_character_wins_between_control_and_coverage() {
        let emoji = |value: &str| value.chars().position(|character| character == '😀');
        assert_eq!(unprintable_offset("a😀\tb", &emoji), Some(1));
        assert_eq!(unprintable_offset("a\t😀b", &emoji), Some(1));
        assert_eq!(unprintable_offset("ação", &emoji), None);
    }

    #[test]
    fn refuses_unprintable_characters_in_free_field_labels_and_signatures() {
        let mut definition = DocumentDefinition::empty();
        definition.free_fields = vec![short("f_localent", "Lo\u{200B}cal")];
        definition.signatures = Some(vec![line("VEN\tDEDOR", Vec::new())]);
        assert_eq!(
            level_one(&definition),
            [
                PathMessage::new("free_fields.f_localent.label", UNPRINTABLE_TEXT),
                PathMessage::new("signatures.lines.0.label.0", UNPRINTABLE_TEXT).at_offset(3),
            ]
        );
    }

    #[test]
    fn refuses_signatures_with_no_line_or_more_than_four() {
        let mut definition = DocumentDefinition::empty();
        definition.signatures = Some(Vec::new());
        assert_eq!(
            messages(&level_one(&definition)),
            [("signatures.lines", "As assinaturas têm de 1 a 4 linhas.")]
        );
        definition.signatures = Some((0..5).map(|_| line("A", Vec::new())).collect());
        assert_eq!(
            messages(&level_one(&definition)),
            [("signatures.lines", "As assinaturas têm de 1 a 4 linhas.")]
        );
        definition.signatures = Some((0..4).map(|_| line("A", Vec::new())).collect());
        assert!(level_one(&definition).is_empty());
    }

    #[test]
    fn refuses_a_signature_label_over_forty_and_a_caption_over_sixty_without_counting_chips() {
        let mut definition = DocumentDefinition::empty();
        definition.signatures = Some(vec![SignatureLine {
            label: vec![
                PlainInline::Text("a".repeat(40)),
                PlainInline::Variable(VariableKey::PartnerName),
            ],
            caption: vec![
                PlainInline::Text("b".repeat(60)),
                PlainInline::FreeField(id("f_localent")),
            ],
        }]);
        assert!(level_one(&definition).is_empty());
        definition.signatures = Some(vec![line(
            "a".repeat(41).as_str(),
            vec![PlainInline::Text("b".repeat(61))],
        )]);
        assert_eq!(
            messages(&level_one(&definition)),
            [
                (
                    "signatures.lines.0.label",
                    "O rótulo pode ter no máximo 40 caracteres."
                ),
                (
                    "signatures.lines.0.caption",
                    "A legenda pode ter no máximo 60 caracteres."
                ),
            ]
        );
    }

    #[test]
    fn the_removal_guard_refuses_dropping_a_field_whose_chip_stays() {
        let mut stored = document(vec![paragraph(vec![chip("f_localent")])]);
        stored.free_fields = vec![short("f_localent", "Local"), short("f_otherfld", "Outro")];
        let saved = document(vec![paragraph(vec![chip("f_localent")])]);
        assert_eq!(
            check_level_one(
                &saved,
                CompanyKind::Farm,
                Some(&stored),
                &LIMITS,
                &all_covered
            ),
            Err(LevelOneRefusal::Invalid(vec![PathMessage::new(
                "free_fields.f_localent",
                FREE_FIELD_IN_TEXT
            )]))
        );
    }

    #[test]
    fn the_removal_guard_sees_chips_in_signatures() {
        let mut stored = DocumentDefinition::empty();
        stored.free_fields = vec![short("f_localent", "Local")];
        let mut saved = DocumentDefinition::empty();
        saved.signatures = Some(vec![line(
            "A",
            vec![PlainInline::FreeField(id("f_localent"))],
        )]);
        assert!(matches!(
            check_level_one(
                &saved,
                CompanyKind::Farm,
                Some(&stored),
                &LIMITS,
                &all_covered
            ),
            Err(LevelOneRefusal::Invalid(_))
        ));
    }

    #[test]
    fn removing_a_field_no_chip_uses_is_allowed() {
        let mut stored = DocumentDefinition::empty();
        stored.free_fields = vec![short("f_localent", "Local")];
        let saved = document(vec![paragraph(vec![text("Sem campos")])]);
        assert_eq!(
            check_level_one(
                &saved,
                CompanyKind::Farm,
                Some(&stored),
                &LIMITS,
                &all_covered
            ),
            Ok(())
        );
    }

    #[test]
    fn an_empty_body_is_incomplete() {
        let definition = document(vec![
            paragraph(vec![Inline::LineBreak]),
            BodyBlock::PageBreak,
        ]);
        assert_eq!(
            messages(&incomplete_items(&definition)),
            [("body", EMPTY_BODY)]
        );
        assert_eq!(
            messages(&incomplete_items(&DocumentDefinition::empty())),
            [("body", EMPTY_BODY)]
        );
    }

    #[test]
    fn a_variable_the_source_does_not_offer_is_incomplete_on_its_chip() {
        let mut definition = document(vec![BodyBlock::Heading {
            level: HeadingLevel::Title,
            align: Align::Center,
            content: vec![
                variable(VariableKey::ContractNumber),
                variable(VariableKey::PartnerName),
                variable(VariableKey::CompanyName),
            ],
        }]);
        definition.data_source = DataSource::Partner;
        definition.partner_role = Some(PartnerRole::Partner);
        definition.signatures = Some(vec![line(
            "A",
            vec![PlainInline::Variable(VariableKey::ContractPremiumPerSack)],
        )]);
        assert_eq!(
            messages(&incomplete_items(&definition)),
            [
                ("body.0.content.0", VARIABLE_NOT_OFFERED),
                ("signatures.lines.0.caption.0", VARIABLE_NOT_OFFERED),
            ]
        );
    }

    #[test]
    fn the_premium_is_incomplete_on_a_sale_contract() {
        let mut definition = document(vec![paragraph(vec![variable(
            VariableKey::ContractPremiumPerSack,
        )])]);
        definition.data_source = DataSource::SaleContract;
        definition.partner_role = Some(PartnerRole::Buyer);
        assert_eq!(
            messages(&incomplete_items(&definition)),
            [("body.0.content.0", VARIABLE_NOT_OFFERED)]
        );
        definition.data_source = DataSource::PurchaseContract;
        definition.partner_role = Some(PartnerRole::Seller);
        assert!(incomplete_items(&definition).is_empty());
    }

    #[test]
    fn a_chip_of_a_missing_free_field_is_incomplete() {
        let definition = document(vec![paragraph(vec![
            text("Entrega em "),
            chip("f_localent"),
        ])]);
        assert_eq!(
            messages(&incomplete_items(&definition)),
            [("body.0.content.1", FREE_FIELD_REMOVED)]
        );
    }

    #[test]
    fn an_empty_free_field_label_is_incomplete() {
        let mut definition = document(vec![paragraph(vec![text("x")])]);
        definition.free_fields = vec![short("f_localent", "  ")];
        assert_eq!(
            messages(&incomplete_items(&definition)),
            [("free_fields.f_localent.label", FREE_FIELD_LABEL_EMPTY)]
        );
        assert!(level_one(&definition).is_empty());
    }

    #[test]
    fn a_label_repeated_ignoring_case_and_accents_is_incomplete_on_the_second() {
        let mut definition = document(vec![paragraph(vec![text("x")])]);
        definition.free_fields = vec![short("f_aaaaaaaa", "Preço"), short("f_bbbbbbbb", "PRECO ")];
        assert_eq!(
            messages(&incomplete_items(&definition)),
            [("free_fields.f_bbbbbbbb.label", FREE_FIELD_LABEL_REPEATED)]
        );
    }

    #[test]
    fn labels_without_letters_or_digits_repeat_by_their_trimmed_text() {
        let mut definition = document(vec![paragraph(vec![text("x")])]);
        definition.free_fields = vec![
            short("f_aaaaaaaa", "!!!"),
            short("f_bbbbbbbb", "???"),
            short("f_cccccccc", " !!! "),
        ];
        assert_eq!(
            messages(&incomplete_items(&definition)),
            [("free_fields.f_cccccccc.label", FREE_FIELD_LABEL_REPEATED)]
        );
    }

    #[test]
    fn a_signature_line_without_label_is_incomplete() {
        let mut definition = document(vec![paragraph(vec![text("x")])]);
        definition.signatures = Some(vec![
            line("VENDEDOR", Vec::new()),
            line("", vec![PlainInline::Variable(VariableKey::CompanyName)]),
            SignatureLine {
                label: vec![PlainInline::Text("  ".to_string())],
                caption: Vec::new(),
            },
            SignatureLine {
                label: vec![PlainInline::Variable(VariableKey::CompanyName)],
                caption: Vec::new(),
            },
        ]);
        assert_eq!(
            messages(&incomplete_items(&definition)),
            [
                ("signatures.lines.1.label", SIGNATURE_LABEL_EMPTY),
                ("signatures.lines.2.label", SIGNATURE_LABEL_EMPTY),
            ]
        );
    }

    #[test]
    fn a_free_field_id_published_with_another_type_is_refused_at_publish() {
        let mut earlier = DocumentDefinition::empty();
        earlier.free_fields = vec![
            short("f_aaaaaaaa", "Quantidade"),
            short("f_bbbbbbbb", "Local"),
        ];
        let mut definition = document(vec![paragraph(vec![text("x")])]);
        definition.free_fields = vec![
            field(
                "f_aaaaaaaa",
                "Quantidade",
                FreeFieldType::Number { decimals: 2 },
            ),
            field(
                "f_bbbbbbbb",
                "Local",
                FreeFieldType::ShortText { max_chars: 120 },
            ),
        ];
        assert_eq!(
            messages(&check_level_two(&definition, &[earlier], &LIMITS)),
            [("free_fields.f_aaaaaaaa", FREE_FIELD_TYPE_CHANGED)]
        );
    }

    #[test]
    fn nine_page_breaks_pass_and_ten_are_over_ten_pages() {
        let mut body = vec![paragraph(vec![text("x")])];
        body.extend((0..9).map(|_| BodyBlock::PageBreak));
        let mut definition = document(body);
        assert!(page_break_overflow(&definition, &LIMITS).is_none());
        definition.body.push(BodyBlock::PageBreak);
        assert_eq!(
            check_level_two(&definition, &[], &LIMITS),
            [PathMessage::new("body", TOO_MANY_PAGES_ON_PUBLISH)]
        );
    }

    #[test]
    fn level_two_answers_every_item_at_once() {
        let mut definition = document(vec![paragraph(vec![chip("f_localent")])]);
        definition.free_fields = vec![short("f_otherfld", "")];
        definition.signatures = Some(vec![line("", Vec::new())]);
        assert_eq!(
            messages(&check_level_two(&definition, &[], &LIMITS)),
            [
                ("body.0.content.0", FREE_FIELD_REMOVED),
                ("free_fields.f_otherfld.label", FREE_FIELD_LABEL_EMPTY),
                ("signatures.lines.0.label", SIGNATURE_LABEL_EMPTY),
            ]
        );
    }

    #[test]
    fn a_complete_document_has_no_level_two_problem() {
        let mut definition = document(vec![paragraph(vec![
            text("VENDEDOR: "),
            variable(VariableKey::PartnerName),
            chip("f_localent"),
        ])]);
        definition.data_source = DataSource::PurchaseContract;
        definition.partner_role = Some(PartnerRole::Seller);
        definition.free_fields = vec![short("f_localent", "Local")];
        definition.signatures = Some(vec![line(
            "VENDEDOR",
            vec![PlainInline::Variable(VariableKey::PartnerName)],
        )]);
        assert!(check_level_two(&definition, &[definition.clone()], &LIMITS).is_empty());
    }

    fn body_chars_message() -> [(&'static str, &'static str); 1] {
        [("body", "O texto pode ter no máximo 50.000 caracteres.")]
    }

    #[test]
    fn counts_body_characters_as_unicode_scalars_for_emoji_and_combining_marks() {
        let emoji = |count: usize| document(vec![paragraph(vec![text(&"😀".repeat(count))])]);
        assert!(level_one(&emoji(50_000)).is_empty());
        assert_eq!(messages(&level_one(&emoji(50_001))), body_chars_message());

        let decomposed = |pairs: usize, extra: &str| {
            document(vec![paragraph(vec![text(&format!(
                "{}{extra}",
                "e\u{0301}".repeat(pairs)
            ))])])
        };
        assert!(level_one(&decomposed(25_000, "")).is_empty());
        assert_eq!(
            messages(&level_one(&decomposed(25_000, "a"))),
            body_chars_message()
        );
        assert_eq!(
            messages(&level_one(&decomposed(25_000, "\u{0301}"))),
            body_chars_message()
        );
    }

    #[test]
    fn sums_body_characters_across_headings_paragraphs_and_list_items_to_the_limit() {
        let build = |last_item: usize| {
            document(vec![
                BodyBlock::Heading {
                    level: HeadingLevel::Title,
                    align: Align::Center,
                    content: vec![text(&"a".repeat(10_000))],
                },
                paragraph(vec![
                    text(&"b".repeat(20_000)),
                    Inline::LineBreak,
                    variable(VariableKey::CompanyName),
                ]),
                BodyBlock::List {
                    style: ListStyle::Numbered,
                    align: Align::Left,
                    items: vec![
                        vec![text(&"c".repeat(15_000))],
                        vec![text(&"d".repeat(last_item))],
                    ],
                },
            ])
        };
        assert!(level_one(&build(4_998)).is_empty());
        assert_eq!(messages(&level_one(&build(4_999))), body_chars_message());
    }

    #[test]
    fn signature_text_does_not_count_toward_the_body_characters() {
        let mut definition = document(vec![paragraph(vec![text(&"a".repeat(50_000))])]);
        definition.signatures = Some(vec![SignatureLine {
            label: vec![PlainInline::Text("a".repeat(40))],
            caption: vec![PlainInline::Text("b".repeat(60))],
        }]);
        assert!(level_one(&definition).is_empty());
    }

    #[test]
    fn three_hundred_body_chips_pass_and_the_next_is_refused_counting_both_kinds() {
        let mut chips: Vec<Inline> = Vec::new();
        for index in 0..300 {
            chips.push(if index % 2 == 0 {
                variable(VariableKey::CompanyName)
            } else {
                chip("f_localent")
            });
        }
        let mut definition = document(vec![paragraph(chips.clone())]);
        assert!(level_one(&definition).is_empty());
        chips.push(chip("f_localent"));
        definition.body = vec![paragraph(chips)];
        assert_eq!(
            messages(&level_one(&definition)),
            [("body", "O texto pode ter no máximo 300 variáveis.")]
        );
    }

    #[test]
    fn chips_in_headings_list_items_and_signature_captions_share_the_same_three_hundred() {
        let heading_chips = vec![variable(VariableKey::CompanyName); 100];
        let item_chips = vec![chip("f_localent"); 100];
        let mut definition = document(vec![
            BodyBlock::Heading {
                level: HeadingLevel::Subtitle,
                align: Align::Left,
                content: heading_chips,
            },
            BodyBlock::List {
                style: ListStyle::Bulleted,
                align: Align::Left,
                items: vec![item_chips, vec![variable(VariableKey::CompanyCity); 92]],
            },
        ]);
        definition.signatures = Some(
            (0..4)
                .map(|_| SignatureLine {
                    label: vec![PlainInline::Variable(VariableKey::PartnerName)],
                    caption: vec![PlainInline::FreeField(id("f_localent"))],
                })
                .collect(),
        );
        assert_eq!(definition.chips().len(), 300);
        assert!(level_one(&definition).is_empty());
        if let Some(lines) = definition.signatures.as_mut() {
            lines[0]
                .caption
                .push(PlainInline::Variable(VariableKey::CompanyZip));
        }
        assert_eq!(
            messages(&level_one(&definition)),
            [("body", "O texto pode ter no máximo 300 variáveis.")]
        );
    }

    #[test]
    fn a_thousand_blocks_pass_and_the_next_heading_is_refused() {
        let heading = || BodyBlock::Heading {
            level: HeadingLevel::Title,
            align: Align::Center,
            content: Vec::new(),
        };
        let mut body: Vec<BodyBlock> = (0..1_000).map(|_| heading()).collect();
        assert!(level_one(&document(body.clone())).is_empty());
        body.push(heading());
        assert_eq!(
            messages(&level_one(&document(body))),
            [("body", "O texto pode ter no máximo 1.000 parágrafos.")]
        );
    }

    #[test]
    fn a_list_of_a_thousand_items_is_a_thousand_blocks_and_one_more_item_is_refused() {
        let list = |items: usize| BodyBlock::List {
            style: ListStyle::Numbered,
            align: Align::Justify,
            items: vec![Vec::new(); items],
        };
        assert!(level_one(&document(vec![list(1_000)])).is_empty());
        assert_eq!(
            messages(&level_one(&document(vec![list(1_001)]))),
            [("body", "O texto pode ter no máximo 1.000 parágrafos.")]
        );
    }

    #[test]
    fn page_breaks_are_never_a_level_one_refusal_only_a_publish_one() {
        let definition = document(vec![BodyBlock::PageBreak; 10]);
        assert!(level_one(&definition).is_empty());
        assert!(page_break_overflow(&definition, &LIMITS).is_some());
        let nine = document(vec![BodyBlock::PageBreak; 9]);
        assert!(page_break_overflow(&nine, &LIMITS).is_none());
    }

    #[test]
    fn counts_label_and_signature_lengths_in_scalars_for_combining_marks_and_emoji() {
        let decomposed =
            |pairs: usize, extra: &str| format!("{}{extra}", "e\u{0301}".repeat(pairs));
        let mut definition = DocumentDefinition::empty();
        definition.free_fields = vec![short("f_aaaaaaaa", &decomposed(20, ""))];
        assert!(level_one(&definition).is_empty());
        definition.free_fields = vec![short("f_aaaaaaaa", &decomposed(20, "a"))];
        assert_eq!(
            messages(&level_one(&definition)),
            [(
                "free_fields.f_aaaaaaaa.label",
                "O rótulo pode ter no máximo 40 caracteres."
            )]
        );
        definition.free_fields = vec![short("f_aaaaaaaa", &"😀".repeat(40))];
        assert!(level_one(&definition).is_empty());
        definition.free_fields = vec![short("f_aaaaaaaa", &"😀".repeat(41))];
        assert_eq!(level_one(&definition).len(), 1);

        definition.free_fields = Vec::new();
        definition.signatures = Some(vec![line(
            &"😀".repeat(40),
            vec![PlainInline::Text(decomposed(30, ""))],
        )]);
        assert!(level_one(&definition).is_empty());
        definition.signatures = Some(vec![line(
            &"😀".repeat(41),
            vec![PlainInline::Text(decomposed(30, "a"))],
        )]);
        assert_eq!(
            messages(&level_one(&definition)),
            [
                (
                    "signatures.lines.0.label",
                    "O rótulo pode ter no máximo 40 caracteres."
                ),
                (
                    "signatures.lines.0.caption",
                    "A legenda pode ter no máximo 60 caracteres."
                ),
            ]
        );
    }

    #[test]
    fn the_offset_counts_unicode_scalars_not_bytes_or_graphemes() {
        for (sample, offset) in [
            ("😀\t", 1),
            ("😀😀\n", 2),
            ("e\u{0301}\t", 2),
            ("日本語\n", 3),
            ("\u{1F468}\u{200D}\u{1F469}", 1),
            ("ç\u{200B}", 1),
        ] {
            let definition = document(vec![paragraph(vec![text(sample)])]);
            assert_eq!(
                level_one(&definition),
                [PathMessage::new("body.0.content.0", UNPRINTABLE_TEXT).at_offset(offset)],
                "{sample:?}"
            );
        }
    }

    #[test]
    fn refuses_every_control_and_format_character_wherever_it_sits() {
        for character in [
            '\u{0}',
            '\u{B}',
            '\u{C}',
            '\r',
            '\u{7F}',
            '\u{85}',
            '\u{9F}',
            '\u{AD}',
            '\u{61C}',
            '\u{200B}',
            '\u{200C}',
            '\u{200D}',
            '\u{200E}',
            '\u{200F}',
            '\u{2028}',
            '\u{2029}',
            '\u{202A}',
            '\u{202E}',
            '\u{2060}',
            '\u{2066}',
            '\u{2069}',
            '\u{FEFF}',
            '\u{E0001}',
        ] {
            let sample = format!("ab{character}cd");
            let definition = document(vec![paragraph(vec![text(&sample)])]);
            assert_eq!(
                level_one(&definition),
                [PathMessage::new("body.0.content.0", UNPRINTABLE_TEXT).at_offset(2)],
                "U+{:04X}",
                character as u32
            );
        }
    }

    #[test]
    fn accepts_spaces_marks_and_punctuation_that_are_not_controls() {
        let sample =
            "a\u{A0}b\u{2003}c\u{FE0F}d\u{0301}e \u{2013} \u{201C}q\u{201D} R$ 1.000,00 ª º ç ã";
        let definition = document(vec![paragraph(vec![text(sample)])]);
        assert!(level_one(&definition).is_empty());
    }

    #[test]
    fn the_offset_restarts_in_each_node_and_each_node_is_reported() {
        let definition = document(vec![
            BodyBlock::Heading {
                level: HeadingLevel::Title,
                align: Align::Center,
                content: vec![text("a\tb")],
            },
            paragraph(vec![text("ok"), text("bb\u{200B}"), text("\u{FEFF}")]),
        ]);
        assert_eq!(
            level_one(&definition),
            [
                PathMessage::new("body.0.content.0", UNPRINTABLE_TEXT).at_offset(1),
                PathMessage::new("body.1.content.1", UNPRINTABLE_TEXT).at_offset(2),
                PathMessage::new("body.1.content.2", UNPRINTABLE_TEXT).at_offset(0),
            ]
        );
    }

    #[test]
    fn the_coverage_offset_counts_scalars_after_emoji_and_combining_marks() {
        let missing_cjk = |value: &str| value.chars().position(|character| character == '語');
        let definition = document(vec![paragraph(vec![text("😀e\u{0301}語")])]);
        assert_eq!(
            check_level_one(
                &definition,
                CompanyKind::GrainMerchant,
                None,
                &LIMITS,
                &missing_cjk
            ),
            Err(LevelOneRefusal::Invalid(vec![
                PathMessage::new("body.0.content.0", UNPRINTABLE_TEXT).at_offset(3)
            ]))
        );
    }

    #[test]
    fn the_fonts_are_asked_about_each_text_label_and_signature_node_but_never_a_chip() {
        use std::cell::RefCell;
        let seen = RefCell::new(Vec::new());
        let recorder = |value: &str| {
            seen.borrow_mut().push(value.to_string());
            None
        };
        let mut definition = document(vec![paragraph(vec![
            text("Olá"),
            variable(VariableKey::CompanyName),
            chip("f_localent"),
            text("fim"),
        ])]);
        definition.free_fields = vec![short("f_localent", "Local")];
        definition.signatures = Some(vec![SignatureLine {
            label: vec![PlainInline::Text("VENDEDOR".to_string())],
            caption: vec![
                PlainInline::Variable(VariableKey::PartnerName),
                PlainInline::Text("CPF".to_string()),
            ],
        }]);
        assert_eq!(
            check_level_one(&definition, CompanyKind::Farm, None, &LIMITS, &recorder),
            Ok(())
        );
        assert_eq!(*seen.borrow(), ["Local", "Olá", "fim", "VENDEDOR", "CPF"]);
    }

    #[test]
    fn an_uncovered_character_in_a_label_or_signature_is_refused() {
        let missing = |value: &str| value.chars().position(|character| character == '😀');
        let mut definition = DocumentDefinition::empty();
        definition.free_fields = vec![short("f_localent", "Lo😀")];
        definition.signatures = Some(vec![SignatureLine {
            label: vec![PlainInline::Text("A".to_string())],
            caption: vec![PlainInline::Text("x😀".to_string())],
        }]);
        assert_eq!(
            check_level_one(&definition, CompanyKind::Farm, None, &LIMITS, &missing),
            Err(LevelOneRefusal::Invalid(vec![
                PathMessage::new("free_fields.f_localent.label", UNPRINTABLE_TEXT),
                PathMessage::new("signatures.lines.0.caption.0", UNPRINTABLE_TEXT).at_offset(1),
            ]))
        );
    }

    #[test]
    fn the_partner_role_matrix_of_each_source() {
        let roles = [
            None,
            Some(PartnerRole::Seller),
            Some(PartnerRole::Buyer),
            Some(PartnerRole::Producer),
            Some(PartnerRole::Partner),
        ];
        let accepted: [(DataSource, Vec<Option<PartnerRole>>); 4] = [
            (DataSource::None, vec![None]),
            (
                DataSource::Partner,
                vec![
                    Some(PartnerRole::Seller),
                    Some(PartnerRole::Buyer),
                    Some(PartnerRole::Producer),
                    Some(PartnerRole::Partner),
                ],
            ),
            (
                DataSource::PurchaseContract,
                vec![Some(PartnerRole::Seller)],
            ),
            (DataSource::SaleContract, vec![Some(PartnerRole::Buyer)]),
        ];
        for (source, allowed) in accepted {
            for role in roles {
                let definition = DocumentDefinition {
                    data_source: source,
                    partner_role: role,
                    ..DocumentDefinition::empty()
                };
                let details = level_one(&definition);
                if allowed.contains(&role) {
                    assert!(details.is_empty(), "{source:?} {role:?}");
                } else {
                    assert_eq!(
                        messages(&details),
                        [("partner_role", INVALID_VALUE)],
                        "{source:?} {role:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn not_found_wins_over_every_other_level_one_problem_on_a_farm() {
        let mut definition = document(vec![paragraph(vec![text("a\tb")])]);
        definition.data_source = DataSource::PurchaseContract;
        definition.partner_role = Some(PartnerRole::Buyer);
        assert_eq!(
            check_level_one(&definition, CompanyKind::Farm, None, &LIMITS, &all_covered),
            Err(LevelOneRefusal::NotFound)
        );
        definition.partner_role = Some(PartnerRole::Seller);
        assert_eq!(
            check_level_one(&definition, CompanyKind::Farm, None, &LIMITS, &all_covered),
            Err(LevelOneRefusal::NotFound)
        );
        assert!(matches!(
            check_level_one(
                &definition,
                CompanyKind::GrainMerchant,
                None,
                &LIMITS,
                &all_covered
            ),
            Err(LevelOneRefusal::Invalid(_))
        ));
    }

    #[test]
    fn a_farm_may_use_none_partner_and_sale_contract_sources() {
        for (source, role) in [
            (DataSource::None, None),
            (DataSource::Partner, Some(PartnerRole::Producer)),
            (DataSource::SaleContract, Some(PartnerRole::Buyer)),
        ] {
            let definition = DocumentDefinition {
                data_source: source,
                partner_role: role,
                ..DocumentDefinition::empty()
            };
            assert_eq!(
                check_level_one(&definition, CompanyKind::Farm, None, &LIMITS, &all_covered),
                Ok(()),
                "{source:?}"
            );
        }
    }

    #[test]
    fn the_removal_guard_names_every_dropped_field_in_id_order_and_sees_every_chip_place() {
        let mut stored = DocumentDefinition::empty();
        stored.free_fields = vec![
            short("f_bbbbbbbb", "B"),
            short("f_aaaaaaaa", "A"),
            short("f_cccccccc", "C"),
        ];
        let saved = document(vec![
            BodyBlock::Heading {
                level: HeadingLevel::Title,
                align: Align::Left,
                content: vec![chip("f_bbbbbbbb")],
            },
            BodyBlock::List {
                style: ListStyle::Bulleted,
                align: Align::Left,
                items: vec![vec![chip("f_aaaaaaaa")]],
            },
        ]);
        assert_eq!(
            check_level_one(
                &saved,
                CompanyKind::Farm,
                Some(&stored),
                &LIMITS,
                &all_covered
            ),
            Err(LevelOneRefusal::Invalid(vec![
                PathMessage::new("free_fields.f_aaaaaaaa", FREE_FIELD_IN_TEXT),
                PathMessage::new("free_fields.f_bbbbbbbb", FREE_FIELD_IN_TEXT),
            ]))
        );
    }

    #[test]
    fn dropping_a_field_together_with_its_chip_or_keeping_it_passes_the_removal_guard() {
        let mut stored = document(vec![paragraph(vec![chip("f_localent")])]);
        stored.free_fields = vec![short("f_localent", "Local")];
        let without_both = document(vec![paragraph(vec![text("x")])]);
        let kept = stored.clone();
        let retyped = {
            let mut definition = stored.clone();
            definition.free_fields = vec![field(
                "f_localent",
                "Local",
                FreeFieldType::LongText { max_chars: 500 },
            )];
            definition
        };
        for saved in [without_both, kept, retyped] {
            assert_eq!(
                check_level_one(
                    &saved,
                    CompanyKind::Farm,
                    Some(&stored),
                    &LIMITS,
                    &all_covered
                ),
                Ok(())
            );
        }
    }

    #[test]
    fn a_body_with_only_a_chip_is_not_empty_and_only_blanks_or_breaks_is() {
        let only_chip = document(vec![paragraph(vec![variable(VariableKey::CompanyName)])]);
        assert!(incomplete_items(&only_chip).is_empty());
        let only_free_chip = {
            let mut definition = document(vec![paragraph(vec![chip("f_localent")])]);
            definition.free_fields = vec![short("f_localent", "Local")];
            definition
        };
        assert!(incomplete_items(&only_free_chip).is_empty());
        for blank in ["", " ", "\u{A0}", "\u{2003} \u{A0}"] {
            let content = if blank.is_empty() {
                vec![Inline::LineBreak]
            } else {
                vec![text(blank), Inline::LineBreak]
            };
            assert_eq!(
                messages(&incomplete_items(&document(vec![paragraph(content)]))),
                [("body", EMPTY_BODY)],
                "{blank:?}"
            );
        }
        assert!(incomplete_items(&document(vec![paragraph(vec![text(" x ")])])).is_empty());
    }

    #[test]
    fn a_chip_of_an_unknown_free_field_is_incomplete_in_a_list_item_and_a_signature() {
        let mut definition = document(vec![BodyBlock::List {
            style: ListStyle::Numbered,
            align: Align::Left,
            items: vec![vec![text("x")], vec![text("y"), chip("f_localent")]],
        }]);
        definition.signatures = Some(vec![line(
            "A",
            vec![PlainInline::FreeField(id("f_otherfld"))],
        )]);
        assert_eq!(
            messages(&incomplete_items(&definition)),
            [
                ("body.0.items.1.content.1", FREE_FIELD_REMOVED),
                ("signatures.lines.0.caption.0", FREE_FIELD_REMOVED),
            ]
        );
    }

    #[test]
    fn every_later_repeat_of_a_label_is_incomplete_and_empty_labels_are_not_repeats() {
        let mut definition = document(vec![paragraph(vec![text("x")])]);
        definition.free_fields = vec![
            short("f_aaaaaaaa", "Ação"),
            short("f_bbbbbbbb", "ACAO"),
            short("f_cccccccc", " ação "),
            short("f_dddddddd", ""),
            short("f_eeeeeeee", "   "),
            short("f_ffffffff", "Outra"),
        ];
        assert_eq!(
            messages(&incomplete_items(&definition)),
            [
                ("free_fields.f_bbbbbbbb.label", FREE_FIELD_LABEL_REPEATED),
                ("free_fields.f_cccccccc.label", FREE_FIELD_LABEL_REPEATED),
                ("free_fields.f_dddddddd.label", FREE_FIELD_LABEL_EMPTY),
                ("free_fields.f_eeeeeeee.label", FREE_FIELD_LABEL_EMPTY),
            ]
        );
        assert!(level_one(&definition).is_empty());
    }

    #[test]
    fn a_repeated_label_is_not_a_level_one_refusal_and_a_draft_may_hold_it() {
        let mut definition = document(vec![paragraph(vec![text("x")])]);
        definition.free_fields = vec![short("f_aaaaaaaa", "Local"), short("f_bbbbbbbb", "local")];
        assert!(level_one(&definition).is_empty());
    }

    #[test]
    fn an_id_is_checked_against_every_published_version_not_only_the_last() {
        let mut first = DocumentDefinition::empty();
        first.free_fields = vec![field("f_aaaaaaaa", "Valor", FreeFieldType::Money)];
        let second = DocumentDefinition::empty();
        let mut definition = document(vec![paragraph(vec![text("x")])]);
        definition.free_fields = vec![
            field("f_aaaaaaaa", "Valor", FreeFieldType::Date),
            field("f_bbbbbbbb", "Novo", FreeFieldType::Date),
        ];
        assert_eq!(
            messages(&ids_stable(&definition, &[first.clone(), second.clone()])),
            [("free_fields.f_aaaaaaaa", FREE_FIELD_TYPE_CHANGED)]
        );
        assert_eq!(
            messages(&ids_stable(&definition, &[first.clone(), first, second])),
            [("free_fields.f_aaaaaaaa", FREE_FIELD_TYPE_CHANGED)]
        );
        assert!(ids_stable(&definition, &[]).is_empty());
    }

    #[test]
    fn changing_only_the_settings_of_a_published_type_keeps_the_id_stable() {
        let mut earlier = DocumentDefinition::empty();
        earlier.free_fields = vec![
            field("f_aaaaaaaa", "A", FreeFieldType::Number { decimals: 0 }),
            field("f_bbbbbbbb", "B", FreeFieldType::LongText { max_chars: 10 }),
        ];
        let mut definition = DocumentDefinition::empty();
        definition.free_fields = vec![
            field("f_aaaaaaaa", "A", FreeFieldType::Number { decimals: 3 }),
            field(
                "f_bbbbbbbb",
                "B",
                FreeFieldType::LongText { max_chars: 1_000 },
            ),
        ];
        assert!(ids_stable(&definition, &[earlier]).is_empty());
    }

    #[test]
    fn short_text_to_long_text_is_a_type_change() {
        let mut earlier = DocumentDefinition::empty();
        earlier.free_fields = vec![short("f_aaaaaaaa", "A")];
        let mut definition = DocumentDefinition::empty();
        definition.free_fields = vec![field(
            "f_aaaaaaaa",
            "A",
            FreeFieldType::LongText { max_chars: 60 },
        )];
        assert_eq!(ids_stable(&definition, &[earlier]).len(), 1);
    }

    fn images(count: usize, width_mm: u32) -> Vec<BodyBlock> {
        let image = ImageBlock {
            image_id: Uuid::from_u128(11),
            width_mm,
            align: Align::Center,
        };
        vec![BodyBlock::Image(image); count]
    }

    fn table(rows: usize, columns: usize) -> BodyBlock {
        BodyBlock::Table(fixtures::table(vec![vec![Vec::new(); columns]; rows]))
    }

    fn designed(body: Vec<BodyBlock>) -> DocumentDefinition {
        document(body).into_designed()
    }

    #[test]
    fn a_designed_definition_within_the_limits_has_nothing_to_refuse() {
        assert!(level_one(&fixtures::designed()).is_empty());
        assert!(incomplete_items(&fixtures::designed()).is_empty());
        assert!(level_one(&designed(images(10, 160))).is_empty());
        assert!(level_one(&designed(images(1, 10))).is_empty());
        assert!(level_one(&designed(vec![table(60, 3), table(33, 6)])).is_empty());
    }

    #[test]
    fn refuses_an_accent_too_light_for_the_paper() {
        let mut definition = fixtures::designed();
        definition.design.as_mut().unwrap().style.accent = AccentColor::parse("#777777").unwrap();
        assert_eq!(
            messages(&level_one(&definition)),
            [("style.accent", ACCENT_TOO_LIGHT)]
        );
    }

    #[test]
    fn refuses_header_and_footer_texts_over_their_lengths() {
        let mut definition = fixtures::designed();
        let design = definition.design.as_mut().unwrap();
        let header = design.header.as_mut().unwrap();
        header.title = "ç".repeat(61);
        header.subtitle = Some("ç".repeat(121));
        design.footer.as_mut().unwrap().text = Some("ç".repeat(121));
        assert_eq!(
            messages(&level_one(&definition)),
            [
                ("header.title", "O título pode ter no máximo 60 caracteres."),
                (
                    "header.subtitle",
                    "O subtítulo pode ter no máximo 120 caracteres."
                ),
                (
                    "footer.text",
                    "O texto do rodapé pode ter no máximo 120 caracteres."
                ),
            ]
        );
    }

    #[test]
    fn refuses_unprintable_characters_in_the_header_the_footer_and_a_cell() {
        let mut definition = fixtures::designed();
        let design = definition.design.as_mut().unwrap();
        design.header.as_mut().unwrap().title = "a\u{200b}".to_string();
        design.footer.as_mut().unwrap().text = Some("b\tc".to_string());
        definition.body = vec![BodyBlock::Table(fixtures::table(vec![vec![vec![text(
            "ab\u{202e}",
        )]]]))];
        let details = level_one(&definition);
        assert_eq!(
            messages(&details),
            [
                ("body.0.rows.0.0.content.0", UNPRINTABLE_TEXT),
                ("header.title", UNPRINTABLE_TEXT),
                ("footer.text", UNPRINTABLE_TEXT),
            ]
        );
    }

    #[test]
    fn refuses_images_past_their_number_or_width() {
        assert_eq!(
            messages(&level_one(&designed(images(11, 60)))),
            [("body", "O documento pode ter no máximo 10 imagens.")]
        );
        for width_mm in [9, 161] {
            assert_eq!(
                messages(&level_one(&designed(images(1, width_mm)))),
                [(
                    "body.0.width_mm",
                    "A largura da imagem deve ficar entre 10 e 160 mm."
                )]
            );
        }
    }

    #[test]
    fn refuses_tables_past_their_columns_rows_or_cells() {
        for (body, path, message) in [
            (
                vec![table(1, 7)],
                "body.0",
                "A tabela pode ter no máximo 6 colunas.",
            ),
            (
                vec![table(61, 1)],
                "body.0",
                "A tabela pode ter no máximo 60 linhas.",
            ),
            (
                vec![table(41, 5)],
                "body.0",
                "A tabela pode ter no máximo 200 células.",
            ),
            (
                vec![table(50, 4), table(50, 4), table(1, 1)],
                "body",
                "O documento pode ter no máximo 400 células de tabela.",
            ),
        ] {
            assert_eq!(messages(&level_one(&designed(body))), [(path, message)]);
        }
    }

    #[test]
    fn cells_header_and_footer_count_in_the_characters_and_the_chips() {
        let cell = |content| vec![vec![content]];
        let mut definition = designed(vec![BodyBlock::Table(fixtures::table(cell(vec![text(
            &"a".repeat(49_959),
        )])))]);
        definition.design = fixtures::designed().design;
        assert_eq!(definition.body_chars(), 49_959 + 18 + 23);
        assert!(level_one(&definition).is_empty());
        definition.body.push(paragraph(vec![text("a")]));
        assert_eq!(
            messages(&level_one(&definition)),
            [("body", "O texto pode ter no máximo 50.000 caracteres.")]
        );

        let chips = vec![variable(VariableKey::CompanyName); 301];
        assert_eq!(
            messages(&level_one(&designed(vec![BodyBlock::Table(
                fixtures::table(cell(chips))
            )]))),
            [("body", "O texto pode ter no máximo 300 variáveis.")]
        );
    }

    #[test]
    fn the_removal_guard_sees_a_free_field_used_only_in_a_cell() {
        let mut stored = DocumentDefinition::empty();
        stored.free_fields = vec![fixtures::free_field(
            "f_localent",
            "Local",
            FreeFieldType::Date,
            false,
        )];
        let definition = designed(vec![BodyBlock::Table(fixtures::table(vec![vec![vec![
            fixtures::f("f_localent"),
        ]]]))]);
        assert_eq!(
            messages(&removal_guard(&definition, &stored)),
            [("free_fields.f_localent", FREE_FIELD_IN_TEXT)]
        );
    }

    #[test]
    fn a_header_without_title_or_chosen_logo_is_incomplete() {
        let mut definition = fixtures::designed();
        let header = definition.design.as_mut().unwrap().header.as_mut().unwrap();
        header.title = " ".to_string();
        header.logo = HeaderLogo::Template(None);
        assert!(level_one(&definition).is_empty());
        assert_eq!(
            messages(&incomplete_items(&definition)),
            [
                ("header.logo.logo_id", HEADER_LOGO_EMPTY),
                ("header.title", HEADER_TITLE_EMPTY),
            ]
        );
    }

    fn library(images: &[(u128, ImagePurpose, usize)]) -> HashMap<Uuid, LibraryImage> {
        images
            .iter()
            .map(|(id, purpose, size_bytes)| {
                let image = LibraryImage {
                    purpose: *purpose,
                    size_bytes: *size_bytes,
                };
                (Uuid::from_u128(*id), image)
            })
            .collect()
    }

    #[test]
    fn the_images_and_the_logo_weigh_6_mb_together_and_a_repeated_one_counts_once() {
        let mut definition = fixtures::designed();
        definition.body.push(definition.body[0].clone());
        let weighing = |bytes: usize| {
            library(&[
                (11, ImagePurpose::Image, bytes),
                (12, ImagePurpose::Logo, 1_000),
            ])
        };
        let room = MAX_FILE_BYTES - 1_000;
        assert!(refused_images(&definition, &weighing(room)).is_empty());
        assert_eq!(
            messages(&refused_images(&definition, &weighing(room + 1))),
            [("body", IMAGES_TOO_HEAVY)]
        );

        let header = definition.design.as_mut().unwrap().header.as_mut().unwrap();
        header.logo = HeaderLogo::Company;
        let room = MAX_FILE_BYTES - PRINT_BYTES;
        assert!(refused_images(&definition, &weighing(room)).is_empty());
        assert_eq!(
            messages(&refused_images(&definition, &weighing(room + 1))),
            [("body", IMAGES_TOO_HEAVY)]
        );
    }

    #[test]
    fn an_image_or_logo_outside_the_company_is_not_found() {
        let definition = fixtures::designed();
        let owned = library(&[(11, ImagePurpose::Image, 1)]);
        assert_eq!(
            messages(&refused_images(&definition, &owned)),
            [("header.logo.logo_id", IMAGE_NOT_FOUND)]
        );
        assert_eq!(
            messages(&refused_images(&definition, &HashMap::new())),
            [
                ("header.logo.logo_id", IMAGE_NOT_FOUND),
                ("body.0.image_id", IMAGE_NOT_FOUND),
            ]
        );
    }

    #[test]
    fn a_logo_in_the_text_or_an_image_in_the_header_is_not_found() {
        let swapped = library(&[(11, ImagePurpose::Logo, 1), (12, ImagePurpose::Image, 1)]);
        assert_eq!(
            messages(&refused_images(&fixtures::designed(), &swapped)),
            [
                ("header.logo.logo_id", IMAGE_NOT_FOUND),
                ("body.0.image_id", IMAGE_NOT_FOUND),
            ]
        );
    }
}
