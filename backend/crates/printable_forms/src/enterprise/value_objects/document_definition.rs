use shared_kernel::print_image::ImagePurpose;
use uuid::Uuid;

use super::document_design::{DocumentDesign, HeaderLogo, ImageBlock, TableBlock};
use super::variable_key::VariableKey;

pub const DOCUMENT_FORMAT: u64 = 1;
pub const DESIGNED_FORMAT: u64 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataSource {
    None,
    Partner,
    PurchaseContract,
    SaleContract,
}

impl DataSource {
    pub const ALL: [DataSource; 4] = [
        DataSource::None,
        DataSource::Partner,
        DataSource::PurchaseContract,
        DataSource::SaleContract,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DataSource::None => "none",
            DataSource::Partner => "partner",
            DataSource::PurchaseContract => "purchase_contract",
            DataSource::SaleContract => "sale_contract",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|source| source.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PartnerRole {
    Seller,
    Buyer,
    Producer,
    Partner,
}

impl PartnerRole {
    pub const ALL: [PartnerRole; 4] = [
        PartnerRole::Seller,
        PartnerRole::Buyer,
        PartnerRole::Producer,
        PartnerRole::Partner,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PartnerRole::Seller => "seller",
            PartnerRole::Buyer => "buyer",
            PartnerRole::Producer => "producer",
            PartnerRole::Partner => "partner",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PartnerRole::Seller => "Vendedor",
            PartnerRole::Buyer => "Comprador",
            PartnerRole::Producer => "Produtor",
            PartnerRole::Partner => "Parceiro",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.as_str() == value)
    }

    pub fn fits(role: Option<PartnerRole>, source: DataSource) -> bool {
        matches!(
            (source, role),
            (DataSource::None, None)
                | (DataSource::Partner, Some(_))
                | (DataSource::PurchaseContract, Some(PartnerRole::Seller))
                | (DataSource::SaleContract, Some(PartnerRole::Buyer))
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
    Justify,
}

impl Align {
    pub const ALL: [Align; 4] = [Align::Left, Align::Center, Align::Right, Align::Justify];

    pub fn as_str(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Justify => "justify",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|align| align.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HeadingLevel {
    Title,
    Subtitle,
}

impl HeadingLevel {
    pub fn number(self) -> u64 {
        match self {
            HeadingLevel::Title => 1,
            HeadingLevel::Subtitle => 2,
        }
    }

    pub fn from_number(value: u64) -> Option<Self> {
        match value {
            1 => Some(HeadingLevel::Title),
            2 => Some(HeadingLevel::Subtitle),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListStyle {
    Numbered,
    Bulleted,
}

impl ListStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            ListStyle::Numbered => "numbered",
            ListStyle::Bulleted => "bulleted",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "numbered" => Some(ListStyle::Numbered),
            "bulleted" => Some(ListStyle::Bulleted),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

impl Marks {
    pub fn is_empty(self) -> bool {
        !(self.bold || self.italic || self.underline)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FreeFieldId(String);

impl FreeFieldId {
    pub fn parse(value: &str) -> Option<Self> {
        let suffix = value.strip_prefix("f_")?;
        let well_formed = suffix.chars().count() == 8
            && suffix
                .chars()
                .all(|character| matches!(character, 'a'..='z' | '2'..='7'));
        well_formed.then(|| FreeFieldId(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text { text: String, marks: Marks },
    Variable { key: VariableKey, marks: Marks },
    FreeField { id: FreeFieldId, marks: Marks },
    LineBreak,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlainInline {
    Text(String),
    Variable(VariableKey),
    FreeField(FreeFieldId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodyBlock {
    Heading {
        level: HeadingLevel,
        align: Align,
        content: Vec<Inline>,
    },
    Paragraph {
        align: Align,
        content: Vec<Inline>,
    },
    List {
        style: ListStyle,
        align: Align,
        items: Vec<Vec<Inline>>,
    },
    PageBreak,
    Image(ImageBlock),
    Table(TableBlock),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FreeFieldTypeKey {
    ShortText,
    LongText,
    Number,
    Money,
    Date,
}

impl FreeFieldTypeKey {
    pub const ALL: [FreeFieldTypeKey; 5] = [
        FreeFieldTypeKey::ShortText,
        FreeFieldTypeKey::LongText,
        FreeFieldTypeKey::Number,
        FreeFieldTypeKey::Money,
        FreeFieldTypeKey::Date,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            FreeFieldTypeKey::ShortText => "short_text",
            FreeFieldTypeKey::LongText => "long_text",
            FreeFieldTypeKey::Number => "number",
            FreeFieldTypeKey::Money => "money",
            FreeFieldTypeKey::Date => "date",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FreeFieldTypeKey::ShortText => "Texto curto",
            FreeFieldTypeKey::LongText => "Texto longo",
            FreeFieldTypeKey::Number => "Número",
            FreeFieldTypeKey::Money => "Valor em R$",
            FreeFieldTypeKey::Date => "Data",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreeFieldType {
    ShortText { max_chars: u32 },
    LongText { max_chars: u32 },
    Number { decimals: u32 },
    Money,
    Date,
}

impl FreeFieldType {
    pub fn key(self) -> FreeFieldTypeKey {
        match self {
            FreeFieldType::ShortText { .. } => FreeFieldTypeKey::ShortText,
            FreeFieldType::LongText { .. } => FreeFieldTypeKey::LongText,
            FreeFieldType::Number { .. } => FreeFieldTypeKey::Number,
            FreeFieldType::Money => FreeFieldTypeKey::Money,
            FreeFieldType::Date => FreeFieldTypeKey::Date,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeField {
    pub id: FreeFieldId,
    pub label: String,
    pub field_type: FreeFieldType,
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureLine {
    pub label: Vec<PlainInline>,
    pub caption: Vec<PlainInline>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentDefinition {
    pub data_source: DataSource,
    pub partner_role: Option<PartnerRole>,
    pub free_fields: Vec<FreeField>,
    pub body: Vec<BodyBlock>,
    pub signatures: Option<Vec<SignatureLine>>,
    pub design: Option<DocumentDesign>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chip<'a> {
    Variable(VariableKey),
    FreeField(&'a FreeFieldId),
}

impl DocumentDefinition {
    pub fn empty() -> Self {
        DocumentDefinition {
            data_source: DataSource::None,
            partner_role: None,
            free_fields: Vec::new(),
            body: Vec::new(),
            signatures: None,
            design: None,
        }
    }

    pub fn format(&self) -> u64 {
        match self.design {
            None => DOCUMENT_FORMAT,
            Some(_) => DESIGNED_FORMAT,
        }
    }

    pub fn into_designed(self) -> Self {
        DocumentDefinition {
            design: Some(self.design.unwrap_or(DocumentDesign::CLASSICO)),
            ..self
        }
    }

    pub fn body_nodes(&self) -> Vec<(String, &Inline)> {
        let mut nodes = Vec::new();
        for (i, block) in self.body.iter().enumerate() {
            match block {
                BodyBlock::Heading { content, .. } | BodyBlock::Paragraph { content, .. } => {
                    for (j, node) in content.iter().enumerate() {
                        nodes.push((format!("body.{i}.content.{j}"), node));
                    }
                }
                BodyBlock::List { items, .. } => {
                    for (k, item) in items.iter().enumerate() {
                        for (j, node) in item.iter().enumerate() {
                            nodes.push((format!("body.{i}.items.{k}.content.{j}"), node));
                        }
                    }
                }
                BodyBlock::Table(table) => {
                    for (r, row) in table.rows.iter().enumerate() {
                        for (c, cell) in row.iter().enumerate() {
                            for (j, node) in cell.iter().enumerate() {
                                nodes.push((format!("body.{i}.rows.{r}.{c}.content.{j}"), node));
                            }
                        }
                    }
                }
                BodyBlock::PageBreak | BodyBlock::Image(_) => {}
            }
        }
        nodes
    }

    pub fn signature_nodes(&self) -> Vec<(String, &PlainInline)> {
        let mut nodes = Vec::new();
        for (i, line) in self.signatures.iter().flatten().enumerate() {
            for (part, content) in [("label", &line.label), ("caption", &line.caption)] {
                for (j, node) in content.iter().enumerate() {
                    nodes.push((format!("signatures.lines.{i}.{part}.{j}"), node));
                }
            }
        }
        nodes
    }

    /// Every text of the document, each paragraph, item, cell and label joined across its runs.
    pub fn joined_texts(&self) -> Vec<String> {
        let mut texts = Vec::new();
        for block in &self.body {
            match block {
                BodyBlock::Heading { content, .. } | BodyBlock::Paragraph { content, .. } => {
                    texts.push(joined(content));
                }
                BodyBlock::List { items, .. } => {
                    texts.extend(items.iter().map(|item| joined(item)));
                }
                BodyBlock::Table(table) => {
                    texts.extend(table.rows.iter().flatten().map(|cell| joined(cell)));
                }
                BodyBlock::PageBreak | BodyBlock::Image(_) => {}
            }
        }
        for line in self.signatures.iter().flatten() {
            texts.extend([&line.label, &line.caption].map(|content| plain_joined(content)));
        }
        texts.extend(self.free_fields.iter().map(|field| field.label.clone()));
        if let Some(design) = &self.design {
            if let Some(header) = &design.header {
                texts.push(header.title.clone());
                texts.extend(header.subtitle.clone());
            }
            texts.extend(
                design
                    .footer
                    .iter()
                    .filter_map(|footer| footer.text.clone()),
            );
        }
        texts.retain(|text| !text.trim().is_empty());
        texts
    }

    pub fn chips(&self) -> Vec<(String, Chip<'_>)> {
        let body = self
            .body_nodes()
            .into_iter()
            .filter_map(|(path, node)| match node {
                Inline::Variable { key, .. } => Some((path, Chip::Variable(*key))),
                Inline::FreeField { id, .. } => Some((path, Chip::FreeField(id))),
                Inline::Text { .. } | Inline::LineBreak => None,
            });
        let signatures = self
            .signature_nodes()
            .into_iter()
            .filter_map(|(path, node)| match node {
                PlainInline::Variable(key) => Some((path, Chip::Variable(*key))),
                PlainInline::FreeField(id) => Some((path, Chip::FreeField(id))),
                PlainInline::Text(_) => None,
            });
        body.chain(signatures).collect()
    }

    pub fn printed_variables(&self) -> Vec<VariableKey> {
        let chips = self.chips().into_iter().filter_map(|(_, chip)| match chip {
            Chip::Variable(key) => Some(key),
            Chip::FreeField(_) => None,
        });
        let footer = self
            .design
            .iter()
            .filter_map(|design| design.footer.as_ref())
            .flat_map(|footer| footer.company.iter().map(|item| item.variable()));
        chips.chain(footer).collect()
    }

    pub fn body_chars(&self) -> usize {
        let design = self.design.as_ref().map_or(0, DocumentDesign::chars);
        let body: usize = self
            .body_nodes()
            .into_iter()
            .map(|(_, node)| match node {
                Inline::Text { text, .. } => text.chars().count(),
                Inline::Variable { .. } | Inline::FreeField { .. } | Inline::LineBreak => 1,
            })
            .sum();
        body + design
    }

    pub fn body_blocks(&self) -> usize {
        self.body
            .iter()
            .map(|block| match block {
                BodyBlock::List { items, .. } => items.len(),
                BodyBlock::Heading { .. }
                | BodyBlock::Paragraph { .. }
                | BodyBlock::PageBreak
                | BodyBlock::Image(_)
                | BodyBlock::Table(_) => 1,
            })
            .sum()
    }

    pub fn page_breaks(&self) -> usize {
        self.body
            .iter()
            .filter(|block| matches!(block, BodyBlock::PageBreak))
            .count()
    }

    pub fn images(&self) -> impl Iterator<Item = (usize, &ImageBlock)> {
        self.body
            .iter()
            .enumerate()
            .filter_map(|(i, block)| match block {
                BodyBlock::Image(image) => Some((i, image)),
                _ => None,
            })
    }

    pub fn tables(&self) -> impl Iterator<Item = (usize, &TableBlock)> {
        self.body
            .iter()
            .enumerate()
            .filter_map(|(i, block)| match block {
                BodyBlock::Table(table) => Some((i, table)),
                _ => None,
            })
    }

    pub fn header_logo(&self) -> Option<HeaderLogo> {
        let header = self.design.as_ref()?.header.as_ref()?;
        Some(header.logo)
    }

    /// Each image with the purpose it must have there.
    pub fn image_ids(&self) -> Vec<(String, Uuid, ImagePurpose)> {
        let logo = self
            .header_logo()
            .into_iter()
            .filter_map(|logo| match logo {
                HeaderLogo::Template(id) => {
                    id.map(|id| ("header.logo.logo_id".to_string(), id, ImagePurpose::Logo))
                }
                HeaderLogo::Company | HeaderLogo::None => None,
            });
        logo.chain(self.images().map(|(i, image)| {
            (
                format!("body.{i}.image_id"),
                image.image_id,
                ImagePurpose::Image,
            )
        }))
        .collect()
    }

    pub fn has_text(&self) -> bool {
        self.body_nodes().into_iter().any(|(_, node)| match node {
            Inline::Text { text, .. } => !text.trim().is_empty(),
            Inline::Variable { .. } | Inline::FreeField { .. } => true,
            Inline::LineBreak => false,
        })
    }

    pub fn free_field(&self, id: &FreeFieldId) -> Option<&FreeField> {
        self.free_fields.iter().find(|field| &field.id == id)
    }
}

fn joined(content: &[Inline]) -> String {
    content
        .iter()
        .map(|node| match node {
            Inline::Text { text, .. } => text.as_str(),
            Inline::Variable { .. } | Inline::FreeField { .. } | Inline::LineBreak => " ",
        })
        .collect()
}

fn plain_joined(content: &[PlainInline]) -> String {
    content
        .iter()
        .map(|node| match node {
            PlainInline::Text(text) => text.as_str(),
            PlainInline::Variable(_) | PlainInline::FreeField(_) => " ",
        })
        .collect()
}

pub fn plain_text_chars(content: &[PlainInline]) -> usize {
    content
        .iter()
        .map(|node| match node {
            PlainInline::Text(text) => text.chars().count(),
            PlainInline::Variable(_) | PlainInline::FreeField(_) => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn id(value: &str) -> FreeFieldId {
        FreeFieldId::parse(value).unwrap()
    }

    fn sample() -> DocumentDefinition {
        DocumentDefinition {
            body: vec![
                BodyBlock::Heading {
                    level: HeadingLevel::Title,
                    align: Align::Center,
                    content: vec![text("Nº "), variable(VariableKey::ContractNumber)],
                },
                BodyBlock::List {
                    style: ListStyle::Numbered,
                    align: Align::Justify,
                    items: vec![
                        vec![text("ação"), Inline::LineBreak],
                        vec![Inline::FreeField {
                            id: id("f_abcdefgh"),
                            marks: Marks::default(),
                        }],
                    ],
                },
                BodyBlock::PageBreak,
            ],
            signatures: Some(vec![SignatureLine {
                label: vec![PlainInline::Text("VENDEDOR".to_string())],
                caption: vec![PlainInline::Variable(VariableKey::PartnerName)],
            }]),
            ..DocumentDefinition::empty()
        }
    }

    #[test]
    fn a_free_field_id_is_f_and_eight_lowercase_base32_characters() {
        assert!(FreeFieldId::parse("f_abcdef27").is_some());
        for refused in [
            "f_abcdef28",
            "f_ABCDEFGH",
            "f_abcdefg",
            "f_abcdefghi",
            "b_abcdefgh",
        ] {
            assert!(FreeFieldId::parse(refused).is_none(), "{refused}");
        }
    }

    #[test]
    fn counts_body_characters_in_scalar_values_with_each_chip_and_break_as_one() {
        assert_eq!(sample().body_chars(), 3 + 1 + 4 + 1 + 1);
    }

    #[test]
    fn counts_each_heading_paragraph_list_item_and_page_break_as_a_block() {
        assert_eq!(sample().body_blocks(), 4);
    }

    #[test]
    fn lists_chips_of_body_and_signatures_with_their_positional_paths() {
        let definition = sample();
        let paths: Vec<String> = definition
            .chips()
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        assert_eq!(
            paths,
            [
                "body.0.content.1",
                "body.1.items.1.content.0",
                "signatures.lines.0.caption.0"
            ]
        );
    }

    #[test]
    fn a_body_of_empty_paragraphs_and_breaks_has_no_text() {
        let definition = DocumentDefinition {
            body: vec![
                BodyBlock::Paragraph {
                    align: Align::Justify,
                    content: vec![Inline::LineBreak, text("  ")],
                },
                BodyBlock::PageBreak,
            ],
            ..DocumentDefinition::empty()
        };
        assert!(!definition.has_text());
        assert!(sample().has_text());
    }

    #[test]
    fn the_partner_role_is_null_with_none_free_with_partner_and_fixed_with_contracts() {
        assert!(PartnerRole::fits(None, DataSource::None));
        assert!(!PartnerRole::fits(
            Some(PartnerRole::Partner),
            DataSource::None
        ));
        for role in PartnerRole::ALL {
            assert!(PartnerRole::fits(Some(role), DataSource::Partner));
        }
        assert!(!PartnerRole::fits(None, DataSource::Partner));
        assert!(PartnerRole::fits(
            Some(PartnerRole::Seller),
            DataSource::PurchaseContract
        ));
        assert!(!PartnerRole::fits(
            Some(PartnerRole::Buyer),
            DataSource::PurchaseContract
        ));
        assert!(PartnerRole::fits(
            Some(PartnerRole::Buyer),
            DataSource::SaleContract
        ));
        assert!(!PartnerRole::fits(
            Some(PartnerRole::Seller),
            DataSource::SaleContract
        ));
        assert!(!PartnerRole::fits(None, DataSource::SaleContract));
    }

    #[test]
    fn purchase_is_not_a_data_source_of_slice_one() {
        assert_eq!(DataSource::parse("purchase"), None);
        assert_eq!(
            DataSource::parse("sale_contract"),
            Some(DataSource::SaleContract)
        );
    }
}
