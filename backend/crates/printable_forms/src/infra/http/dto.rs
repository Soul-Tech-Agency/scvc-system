use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::{Actor, PageMeta, PathMessage};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::definition::changes::{DraftChange, ShownChange};
use crate::application::definition::json::document_definition_json;
use crate::application::repositories::template_repository::StatusFilter;
use crate::application::usecases::template::edit_draft::PreviewDraftEditResponse;
use crate::application::usecases::template::list::ListedTemplate;
use crate::application::usecases::template::preview::DocumentBuilderPreview;
use crate::application::usecases::template::texts::GetTemplateTextsResponse;
use crate::application::usecases::template::{TemplateDetails, WrittenDraft, by_assistant};
use crate::enterprise::entities::template::{DraftIdentity, TemplateVersion};
use crate::enterprise::value_objects::document_catalog::DocumentCatalog;
use crate::enterprise::value_objects::document_definition::DataSource;
use crate::enterprise::value_objects::template_kind::TemplateKind;
use crate::enterprise::value_objects::template_limits::{
    CountRange, CountRangeWithDefault, TemplateLimits,
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KindData {
    Document,
    Form,
}

impl From<KindData> for TemplateKind {
    fn from(kind: KindData) -> Self {
        match kind {
            KindData::Document => TemplateKind::Document,
            KindData::Form => TemplateKind::Form,
        }
    }
}

impl From<TemplateKind> for KindData {
    fn from(kind: TemplateKind) -> Self {
        match kind {
            TemplateKind::Document => KindData::Document,
            TemplateKind::Form => KindData::Form,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DataSourceData {
    None,
    Partner,
    PurchaseContract,
    SaleContract,
}

impl From<DataSourceData> for DataSource {
    fn from(source: DataSourceData) -> Self {
        match source {
            DataSourceData::None => DataSource::None,
            DataSourceData::Partner => DataSource::Partner,
            DataSourceData::PurchaseContract => DataSource::PurchaseContract,
            DataSourceData::SaleContract => DataSource::SaleContract,
        }
    }
}

impl From<DataSource> for DataSourceData {
    fn from(source: DataSource) -> Self {
        match source {
            DataSource::None => DataSourceData::None,
            DataSource::Partner => DataSourceData::Partner,
            DataSource::PurchaseContract => DataSourceData::PurchaseContract,
            DataSource::SaleContract => DataSourceData::SaleContract,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StatusQuery {
    Draft,
    Published,
    Archived,
}

impl From<StatusQuery> for StatusFilter {
    fn from(status: StatusQuery) -> Self {
        match status {
            StatusQuery::Draft => StatusFilter::Draft,
            StatusQuery::Published => StatusFilter::Published,
            StatusQuery::Archived => StatusFilter::Archived,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StatusData {
    Draft,
    Published,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListTemplatesQuery {
    pub status: Option<StatusQuery>,
    pub kind: Option<KindData>,
    pub data_source: Option<DataSourceData>,
    pub usable: Option<bool>,
    #[param(max_length = 60)]
    pub search: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTemplateBody {
    #[schema(example = "Contrato de compra de grãos")]
    pub name: String,
    pub kind: KindData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RenameTemplateBody {
    pub name: String,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CopyTemplateBody {
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveDraftBody {
    #[schema(value_type = Object)]
    pub definition: Value,
    pub row_version: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PublishBody {
    pub row_version: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DocumentPreviewBody {
    #[schema(value_type = Object)]
    pub definition: Value,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConvertDefinitionBody {
    #[schema(value_type = Object)]
    pub definition: Value,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConvertedDefinitionData {
    #[schema(value_type = Object)]
    pub definition: Value,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConvertedDefinitionBody {
    pub data: ConvertedDefinitionData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct VersionData {
    number: i32,
    #[schema(value_type = Object)]
    definition: Value,
    layout_revision: i32,
}

impl VersionData {
    pub fn new(version: &TemplateVersion) -> Self {
        Self {
            number: version.number,
            definition: document_definition_json(&version.definition),
            layout_revision: version.layout_revision.unwrap_or_default(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftData {
    number: i32,
    #[schema(value_type = Object)]
    definition: Value,
    row_version: i64,
    updated_at: DateTime<Utc>,
    /// Whether the assistant changed this draft, whoever saved it afterwards
    edited_by_assistant: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TemplateSummaryData {
    id: Uuid,
    name: String,
    kind: KindData,
    #[schema(required = true)]
    data_source: Option<DataSourceData>,
    #[schema(example = json!(["contract:read", "partner:read"]))]
    required_permissions: Vec<&'static str>,
    status: StatusData,
    #[schema(required = true)]
    published_version: Option<i32>,
    has_draft: bool,
    archived: bool,
    #[schema(required = true)]
    issued_count: Option<i64>,
}

impl TemplateSummaryData {
    pub fn new(item: &ListedTemplate) -> Self {
        let summary = &item.summary;
        Self {
            id: summary.id,
            name: summary.name.clone(),
            kind: summary.kind.into(),
            data_source: summary.data_source.map(Into::into),
            required_permissions: item.required_permissions.clone(),
            status: if summary.published_version.is_some() {
                StatusData::Published
            } else {
                StatusData::Draft
            },
            published_version: summary.published_version,
            has_draft: summary.has_draft,
            archived: summary.archived,
            issued_count: item.issued_count,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TemplateData {
    id: Uuid,
    name: String,
    kind: KindData,
    #[schema(required = true)]
    data_source: Option<DataSourceData>,
    required_permissions: Vec<&'static str>,
    status: StatusData,
    #[schema(required = true)]
    published_version: Option<i32>,
    has_draft: bool,
    archived: bool,
    #[schema(required = true)]
    issued_count: Option<i64>,
    #[schema(required = true)]
    published: Option<VersionData>,
    #[schema(required = true)]
    draft: Option<DraftData>,
    #[schema(required = true)]
    copied_from_id: Option<Uuid>,
}

impl TemplateData {
    pub fn new(details: &TemplateDetails) -> Self {
        let state = &details.state;
        let template = &state.template;
        Self {
            id: template.id(),
            name: template.name().as_str().to_string(),
            kind: template.kind().into(),
            data_source: details.data_source().map(Into::into),
            required_permissions: details.required_permissions(),
            status: if state.published.is_some() {
                StatusData::Published
            } else {
                StatusData::Draft
            },
            published_version: state.published.as_ref().map(|version| version.number),
            has_draft: state.draft.is_some() || details.draft_unreadable,
            archived: template.is_archived(),
            issued_count: details.show_issued_count.then_some(state.issued_count),
            published: state.published.as_ref().map(VersionData::new),
            draft: state
                .draft
                .as_ref()
                .filter(|_| details.show_draft)
                .map(|draft| DraftData {
                    number: draft.number,
                    definition: document_definition_json(&draft.definition),
                    row_version: draft.row_version,
                    updated_at: draft.updated_at,
                    edited_by_assistant: draft.edited_by_assistant,
                }),
            copied_from_id: template.copied_from_id(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TemplateBody {
    pub data: TemplateData,
}

/// The content of a draft: a difference in any part answers 409 `conflict`
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DraftIdentityData {
    #[schema(example = 2)]
    number: i32,
    #[schema(example = 7)]
    row_version: i64,
    /// The SHA-256 of the stored definition, in lower-case hexadecimal, as the preview answers it
    definition_sha256: String,
}

impl From<DraftIdentityData> for DraftIdentity {
    fn from(draft: DraftIdentityData) -> Self {
        Self {
            number: draft.number,
            row_version: draft.row_version,
            definition_hash: draft.definition_sha256,
        }
    }
}

impl From<DraftIdentity> for DraftIdentityData {
    fn from(draft: DraftIdentity) -> Self {
        Self {
            number: draft.number,
            row_version: draft.row_version,
            definition_sha256: draft.definition_hash,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DraftEditPreviewBody {
    /// 1 to 30 changes, all or none, each with its `op`: `insert_block` (`position`, `block`; before the position, or at the end), `replace_block` (`position`, `block`), `remove_block` (`position`), `set_data_source` (`data_source`, `partner_role`), `set_style` (`style`), `set_header` (`header` or `null`), `set_footer` (`footer` or `null`), `set_signatures` (`signatures` or `null`), `set_free_field` (`field`; replaces the one with its `id` or adds it), `remove_free_field` (`id`) and `convert_to_designed` (alone or first). Each part has the shape it has in the definition. A position is always the one in the draft as it was read.
    #[schema(value_type = Vec<Object>, min_items = 1, max_items = 30, example = json!([{ "op": "remove_block", "position": 3 }]))]
    pub changes: Vec<DraftChange>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EditDraftBody {
    pub draft: DraftIdentityData,
    /// 1 to 30 changes, all or none, each with its `op`: `insert_block` (`position`, `block`; before the position, or at the end), `replace_block` (`position`, `block`), `remove_block` (`position`), `set_data_source` (`data_source`, `partner_role`), `set_style` (`style`), `set_header` (`header` or `null`), `set_footer` (`footer` or `null`), `set_signatures` (`signatures` or `null`), `set_free_field` (`field`; replaces the one with its `id` or adds it), `remove_free_field` (`id`) and `convert_to_designed` (alone or first). Each part has the shape it has in the definition. A position is always the one in the draft as it was read.
    #[schema(value_type = Vec<Object>, min_items = 1, max_items = 30, example = json!([{ "op": "remove_block", "position": 3 }]))]
    pub changes: Vec<DraftChange>,
}

/// What a change takes out and what it puts in, whole; `null` when there is nothing on that side
#[derive(Debug, Serialize, ToSchema)]
pub struct ShownChangeData {
    #[schema(value_type = Option<Object>, required = true)]
    before: Option<Value>,
    #[schema(value_type = Option<Object>, required = true)]
    after: Option<Value>,
}

impl From<ShownChange> for ShownChangeData {
    fn from(change: ShownChange) -> Self {
        Self {
            before: change.before,
            after: change.after,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftEditPreviewData {
    draft: DraftIdentityData,
    updated_at: DateTime<Utc>,
    /// Whether the last change of the draft was another person's
    updated_by_another: bool,
    /// `null` when who made it is no longer a member
    #[schema(required = true, example = "Ana Souza")]
    updated_by_name: Option<String>,
    /// One per change, in the order they were sent
    changes: Vec<ShownChangeData>,
}

impl From<PreviewDraftEditResponse> for DraftEditPreviewData {
    fn from(preview: PreviewDraftEditResponse) -> Self {
        Self {
            draft: preview.draft.into(),
            updated_at: preview.updated_at,
            updated_by_another: preview.updated_by_another,
            updated_by_name: preview.updated_by_name,
            changes: preview.changes.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftEditPreviewResponseBody {
    pub data: DraftEditPreviewData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftReceiptVersionData {
    number: i32,
    row_version: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftReceiptData {
    /// The template
    id: Uuid,
    draft: DraftReceiptVersionData,
}

impl From<WrittenDraft> for DraftReceiptData {
    fn from(saved: WrittenDraft) -> Self {
        Self {
            id: saved.id,
            draft: DraftReceiptVersionData {
                number: saved.number,
                row_version: saved.row_version,
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftReceiptBody {
    pub data: DraftReceiptData,
}

/// An assistant's write answers no text of the template (ADR 0035 A3.9).
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum WrittenTemplateBody {
    Template(Box<TemplateBody>),
    Receipt(DraftReceiptBody),
}

impl WrittenTemplateBody {
    pub fn new(actor: &Actor, details: &TemplateDetails, written: WrittenDraft) -> Self {
        if by_assistant(actor) {
            return Self::Receipt(DraftReceiptBody {
                data: written.into(),
            });
        }
        Self::Template(Box::new(TemplateBody {
            data: TemplateData::new(details),
        }))
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImageLinkData {
    /// The page that receives an image for this template; `null` when the server has no address of the screens
    #[schema(
        required = true,
        example = "https://app.example.com/formularios/modelos/01980000-0000-7000-8000-000000000001/imagens/enviar?empresa=01980000-0000-7000-8000-000000000002"
    )]
    url: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImageLinkBody {
    pub data: ImageLinkData,
}

impl ImageLinkBody {
    pub fn new(url: Option<String>) -> Self {
        Self {
            data: ImageLinkData { url },
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TemplateTextsQuery {
    /// From 1 to 100 templates, separated by commas
    pub ids: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TemplateTextsData {
    id: Uuid,
    /// `null` when they didn't fit in this answer
    #[schema(required = true)]
    texts: Option<Vec<String>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TemplateTextsBody {
    pub data: Vec<TemplateTextsData>,
}

impl From<GetTemplateTextsResponse> for TemplateTextsBody {
    fn from(response: GetTemplateTextsResponse) -> Self {
        Self {
            data: response
                .data
                .into_iter()
                .map(|template| TemplateTextsData {
                    id: template.id,
                    texts: template.texts,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TemplateListBody {
    pub data: Vec<TemplateSummaryData>,
    pub meta: PageMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct VersionResponseBody {
    pub data: VersionData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentBuilderPreviewData {
    pages: Vec<String>,
    #[schema(required = true)]
    page_count: Option<usize>,
    too_long: bool,
    details: Vec<PathMessage>,
    warnings: Vec<PathMessage>,
    page_starts: Vec<Option<String>>,
}

impl DocumentBuilderPreviewData {
    pub fn new(preview: DocumentBuilderPreview) -> Self {
        Self {
            pages: preview.pages,
            page_count: preview.page_count,
            too_long: preview.too_long,
            details: preview.details,
            warnings: preview.warnings,
            page_starts: preview.page_starts,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentBuilderPreviewBody {
    pub data: DocumentBuilderPreviewData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RangeData {
    min: u32,
    max: u32,
}

impl From<CountRange> for RangeData {
    fn from(range: CountRange) -> Self {
        Self {
            min: range.min,
            max: range.max,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RangeWithDefaultData {
    min: u32,
    max: u32,
    default: u32,
}

impl From<CountRangeWithDefault> for RangeWithDefaultData {
    fn from(range: CountRangeWithDefault) -> Self {
        Self {
            min: range.min,
            max: range.max,
            default: range.default,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NumberLimitsData {
    max_decimals: u32,
    default_decimals: u32,
    #[schema(example = "0")]
    min: String,
    #[schema(example = "100000000000")]
    max: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RenderWeightsData {
    char: u64,
    #[serde(rename = "break")]
    line_break: u64,
    block: u64,
    list_item: u64,
    signature_line: u64,
    blank: u64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RenderBudgetData {
    weighted_chars: u64,
    weights: RenderWeightsData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentLimitsData {
    chars: usize,
    chips: usize,
    body_blocks: usize,
    pages: u32,
    page_breaks: usize,
    free_fields: usize,
    free_field_label: usize,
    short_text_max_chars: RangeWithDefaultData,
    long_text_max_chars: RangeWithDefaultData,
    number: NumberLimitsData,
    money_max_cents: i64,
    signature_lines: RangeData,
    signature_label: usize,
    signature_caption: usize,
    long_text_line_feeds: usize,
    render_budget: RenderBudgetData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LengthsData {
    name: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DesignedLimitsData {
    images: usize,
    image_width_mm: RangeData,
    table_columns: usize,
    table_rows: usize,
    table_cells: usize,
    document_cells: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LimitsData {
    lengths: LengthsData,
    document: DocumentLimitsData,
    designed: DesignedLimitsData,
    designed_format: bool,
}

impl LimitsData {
    pub fn new(limits: &TemplateLimits, designed_format: bool) -> Self {
        let document = &limits.document;
        let designed = &limits.designed;
        let weights = document.render_budget.weights;
        Self {
            designed_format,
            designed: DesignedLimitsData {
                images: designed.images,
                image_width_mm: designed.image_width_mm.into(),
                table_columns: designed.table_columns,
                table_rows: designed.table_rows,
                table_cells: designed.table_cells,
                document_cells: designed.document_cells,
            },
            lengths: LengthsData {
                name: limits.lengths.name,
            },
            document: DocumentLimitsData {
                chars: document.chars,
                chips: document.chips,
                body_blocks: document.body_blocks,
                pages: document.pages,
                page_breaks: document.page_breaks,
                free_fields: document.free_fields,
                free_field_label: document.free_field_label,
                short_text_max_chars: document.short_text_max_chars.into(),
                long_text_max_chars: document.long_text_max_chars.into(),
                number: NumberLimitsData {
                    max_decimals: document.number.max_decimals,
                    default_decimals: document.number.default_decimals,
                    min: document.number.min.to_string(),
                    max: document.number.max.to_string(),
                },
                money_max_cents: document.money_max_cents,
                signature_lines: document.signature_lines.into(),
                signature_label: document.signature_label,
                signature_caption: document.signature_caption,
                long_text_line_feeds: document.long_text_line_feeds,
                render_budget: RenderBudgetData {
                    weighted_chars: document.render_budget.weighted_chars,
                    weights: RenderWeightsData {
                        char: weights.char,
                        line_break: weights.line_break,
                        block: weights.block,
                        list_item: weights.list_item,
                        signature_line: weights.signature_line,
                        blank: weights.blank,
                    },
                },
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LimitsBody {
    pub data: LimitsData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CatalogVariableData {
    key: &'static str,
    label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    sample: Option<&'static str>,
    sources: Vec<DataSourceData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CatalogGroupData {
    key: &'static str,
    #[schema(required = true)]
    label: Option<&'static str>,
    variables: Vec<CatalogVariableData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct KeyLabelData {
    key: &'static str,
    label: &'static str,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CatalogData {
    groups: Vec<CatalogGroupData>,
    partner_roles: Vec<KeyLabelData>,
    free_field_types: Vec<KeyLabelData>,
}

impl CatalogData {
    pub fn new(catalog: &DocumentCatalog) -> Self {
        Self {
            groups: catalog
                .groups
                .iter()
                .map(|group| CatalogGroupData {
                    key: group.group.as_str(),
                    label: group.label,
                    variables: group
                        .variables
                        .iter()
                        .map(|variable| CatalogVariableData {
                            key: variable.key.as_str(),
                            label: variable.label,
                            sample: variable.sample,
                            sources: variable.key.sources().into_iter().map(Into::into).collect(),
                        })
                        .collect(),
                })
                .collect(),
            partner_roles: catalog
                .partner_roles
                .iter()
                .map(|role| KeyLabelData {
                    key: role.as_str(),
                    label: role.label(),
                })
                .collect(),
            free_field_types: catalog
                .free_field_types
                .iter()
                .map(|kind| KeyLabelData {
                    key: kind.as_str(),
                    label: kind.label(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CatalogBody {
    pub data: CatalogData,
}
