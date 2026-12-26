mod dto;
mod images;
mod issued;
mod templates;

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};
use shared_kernel::storage::FileStorage;
use shared_kernel::typeset::Typesetter;
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::clock::Clock;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::company_logo_source::CompanyLogoSource;
use crate::application::ports::document_issuer::DocumentIssuer;
use crate::application::ports::document_pages::DocumentPages;
use crate::application::ports::font_coverage::FontCoverage;
use crate::application::ports::member_names::MemberNames;
use crate::application::ports::pdf_store::PdfStore;
use crate::application::ports::print_sources::{
    CompanyPrintSource, ContractPicker, ContractPrintSource, PartnerPrintSource,
};
use crate::application::repositories::image_repository::ImageRepository;
use crate::application::repositories::issued_form_repository::IssuedFormRepository;
use crate::application::repositories::template_repository::TemplateRepository;
use crate::application::usecases::image::delete::DeleteImageUseCase;
use crate::application::usecases::image::draw::DocumentImages;
use crate::application::usecases::image::list::ListImagesUseCase;
use crate::application::usecases::image::thumbnail::GetImageThumbnailUseCase;
use crate::application::usecases::image::upload::UploadImageUseCase;
use crate::application::usecases::issue::IssueSources;
use crate::application::usecases::issue::contracts::PickContractUseCase;
use crate::application::usecases::issue::create::IssueDocumentUseCase;
use crate::application::usecases::issue::get::GetIssuedFormUseCase;
use crate::application::usecases::issue::list::ListIssuedFormsUseCase;
use crate::application::usecases::issue::pdf::GetIssuedPdfUseCase;
use crate::application::usecases::issue::preview::PreviewIssueUseCase;
use crate::application::usecases::template::archive::ArchiveTemplateUseCase;
use crate::application::usecases::template::catalog::GetDocumentCatalogUseCase;
use crate::application::usecases::template::convert_definition::ConvertDefinitionUseCase;
use crate::application::usecases::template::copy::CopyTemplateUseCase;
use crate::application::usecases::template::create::CreateTemplateUseCase;
use crate::application::usecases::template::delete::DeleteTemplateUseCase;
use crate::application::usecases::template::discard_draft::DiscardTemplateDraftUseCase;
use crate::application::usecases::template::edit_draft::{
    DraftEditor, EditTemplateDraftUseCase, PreviewDraftEditUseCase,
};
use crate::application::usecases::template::get::GetTemplateUseCase;
use crate::application::usecases::template::image_link::GetImageLinkUseCase;
use crate::application::usecases::template::limits::GetLimitsUseCase;
use crate::application::usecases::template::list::ListTemplatesUseCase;
use crate::application::usecases::template::preview::PreviewDocumentUseCase;
use crate::application::usecases::template::publish::PublishTemplateUseCase;
use crate::application::usecases::template::reactivate::ReactivateTemplateUseCase;
use crate::application::usecases::template::rename::RenameTemplateUseCase;
use crate::application::usecases::template::save_draft::SaveTemplateDraftUseCase;
use crate::application::usecases::template::start_draft::StartTemplateDraftUseCase;
use crate::application::usecases::template::texts::GetTemplateTextsUseCase;
use crate::application::usecases::template::version::GetTemplateVersionUseCase;
use crate::infra::clock::SystemClock;
use crate::infra::database::image_repository::PgImageRepository;
use crate::infra::database::issued_form_repository::PgIssuedFormRepository;
use crate::infra::database::template_repository::PgTemplateRepository;
use crate::infra::fonts::TypesetFontCoverage;
use crate::infra::render::document::DocumentRenderer;

struct UseCases {
    limits: GetLimitsUseCase,
    catalog: GetDocumentCatalogUseCase,
    list: ListTemplatesUseCase,
    create: CreateTemplateUseCase,
    get: GetTemplateUseCase,
    rename: RenameTemplateUseCase,
    delete: DeleteTemplateUseCase,
    save_draft: SaveTemplateDraftUseCase,
    start_draft: StartTemplateDraftUseCase,
    edit_draft: EditTemplateDraftUseCase,
    preview_draft_edit: PreviewDraftEditUseCase,
    image_link: GetImageLinkUseCase,
    discard_draft: DiscardTemplateDraftUseCase,
    publish: PublishTemplateUseCase,
    archive: ArchiveTemplateUseCase,
    reactivate: ReactivateTemplateUseCase,
    copy: CopyTemplateUseCase,
    version: GetTemplateVersionUseCase,
    preview: PreviewDocumentUseCase,
    convert_definition: ConvertDefinitionUseCase,
    issue_preview: PreviewIssueUseCase,
    contracts: PickContractUseCase,
    issue: IssueDocumentUseCase,
    issued_list: ListIssuedFormsUseCase,
    issued_get: GetIssuedFormUseCase,
    issued_pdf: GetIssuedPdfUseCase,
    upload_image: UploadImageUseCase,
    list_images: ListImagesUseCase,
    image_thumbnail: GetImageThumbnailUseCase,
    delete_image: DeleteImageUseCase,
}

pub struct PrintableFormsPorts {
    pub company_directory: Arc<dyn CompanyDirectory>,
    pub company_logos: Arc<dyn CompanyLogoSource>,
    pub companies: Arc<dyn CompanyPrintSource>,
    pub partners: Arc<dyn PartnerPrintSource>,
    pub contracts: Arc<dyn ContractPrintSource>,
    pub contract_picker: Arc<dyn ContractPicker>,
    pub pdfs: Arc<dyn PdfStore>,
    pub members: Arc<dyn MemberNames>,
    pub file_storage: Arc<dyn FileStorage>,
}

type PrintableFormsState = axum::extract::State<Arc<UseCases>>;

pub fn router(
    pool: PgPool,
    ports: PrintableFormsPorts,
    typesetter: Typesetter,
    designed_format: bool,
    app_url: Option<String>,
) -> Router {
    let company_directory = ports.company_directory;
    let templates: Arc<dyn TemplateRepository> =
        Arc::new(PgTemplateRepository::new(pool.clone(), designed_format));
    let images: Arc<dyn ImageRepository> = Arc::new(PgImageRepository::new(pool.clone()));
    let issued: Arc<dyn IssuedFormRepository> = Arc::new(PgIssuedFormRepository::new(pool));
    let renderer = Arc::new(DocumentRenderer::new(typesetter));
    let issuer: Arc<dyn DocumentIssuer> = renderer.clone();
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let fonts: Arc<dyn FontCoverage> = Arc::new(TypesetFontCoverage);
    let pages: Arc<dyn DocumentPages> = renderer;
    let document_images = DocumentImages::new(
        images.clone(),
        ports.company_logos,
        ports.file_storage.clone(),
    );
    let sources = IssueSources {
        templates: templates.clone(),
        companies: ports.companies,
        partners: ports.partners,
        contracts: ports.contracts,
        fonts: fonts.clone(),
        images: document_images.clone(),
    };
    let editor = DraftEditor::new(
        templates.clone(),
        company_directory.clone(),
        fonts.clone(),
        designed_format,
    );
    let usecases = UseCases {
        edit_draft: EditTemplateDraftUseCase::new(editor.clone()),
        preview_draft_edit: PreviewDraftEditUseCase::new(
            editor,
            document_images.clone(),
            ports.members.clone(),
        ),
        image_link: GetImageLinkUseCase::new(templates.clone(), app_url),
        upload_image: UploadImageUseCase::new(
            images.clone(),
            ports.file_storage.clone(),
            company_directory.clone(),
            clock.clone(),
        ),
        list_images: ListImagesUseCase::new(images.clone()),
        image_thumbnail: GetImageThumbnailUseCase::new(images.clone(), ports.file_storage),
        delete_image: DeleteImageUseCase::new(images),
        limits: GetLimitsUseCase::new(designed_format),
        catalog: GetDocumentCatalogUseCase::new(),
        list: ListTemplatesUseCase::new(templates.clone()),
        create: CreateTemplateUseCase::new(templates.clone(), designed_format),
        get: GetTemplateUseCase::new(templates.clone()),
        rename: RenameTemplateUseCase::new(templates.clone()),
        delete: DeleteTemplateUseCase::new(templates.clone()),
        save_draft: SaveTemplateDraftUseCase::new(
            templates.clone(),
            company_directory.clone(),
            fonts.clone(),
            designed_format,
        ),
        start_draft: StartTemplateDraftUseCase::new(templates.clone()),
        discard_draft: DiscardTemplateDraftUseCase::new(templates.clone()),
        publish: PublishTemplateUseCase::new(
            templates.clone(),
            company_directory.clone(),
            fonts.clone(),
            pages.clone(),
            document_images.clone(),
        ),
        archive: ArchiveTemplateUseCase::new(templates.clone()),
        reactivate: ReactivateTemplateUseCase::new(templates.clone()),
        copy: CopyTemplateUseCase::new(templates.clone()),
        version: GetTemplateVersionUseCase::new(templates.clone()),
        preview: PreviewDocumentUseCase::new(
            company_directory.clone(),
            fonts.clone(),
            pages.clone(),
            document_images.clone(),
        ),
        convert_definition: ConvertDefinitionUseCase::new(
            company_directory,
            fonts,
            document_images,
        ),
        issue_preview: PreviewIssueUseCase::new(sources.clone(), pages, clock.clone()),
        contracts: PickContractUseCase::new(templates, ports.contract_picker),
        issue: IssueDocumentUseCase::new(
            sources,
            issued.clone(),
            issuer,
            ports.pdfs.clone(),
            clock,
            ports.members.clone(),
        ),
        issued_list: ListIssuedFormsUseCase::new(issued.clone(), ports.members.clone()),
        issued_get: GetIssuedFormUseCase::new(issued.clone(), ports.members.clone()),
        issued_pdf: GetIssuedPdfUseCase::new(issued, ports.pdfs),
    };

    Router::new()
        .route("/printable-forms/limits", get(templates::limits))
        .route("/printable-forms/document-catalog", get(templates::catalog))
        .route(
            "/printable-forms/templates",
            get(templates::list).post(templates::create),
        )
        .route(
            "/printable-forms/templates/document-preview",
            post(templates::document_preview),
        )
        .route(
            "/printable-forms/templates/convert-definition",
            post(templates::convert_definition),
        )
        .route(
            "/printable-forms/templates/{id}",
            get(templates::get)
                .patch(templates::rename)
                .delete(templates::delete),
        )
        .route(
            "/printable-forms/templates/{id}/draft",
            post(templates::start_draft)
                .put(templates::save_draft)
                .patch(templates::edit_draft)
                .delete(templates::discard_draft),
        )
        .route(
            "/printable-forms/templates/{id}/draft/edit-preview",
            post(templates::preview_draft_edit),
        )
        .route(
            "/printable-forms/templates/{id}/image-link",
            get(templates::image_link),
        )
        .route(
            "/printable-forms/templates/{id}/publish",
            post(templates::publish),
        )
        .route(
            "/printable-forms/templates/{id}/archive",
            post(templates::archive),
        )
        .route(
            "/printable-forms/templates/{id}/reactivate",
            post(templates::reactivate),
        )
        .route(
            "/printable-forms/templates/{id}/copy",
            post(templates::copy),
        )
        .route(
            "/printable-forms/templates/{id}/versions/{number}",
            get(templates::version),
        )
        .route(
            "/printable-forms/templates/{id}/issue-preview",
            post(issued::issue_preview),
        )
        .route(
            "/printable-forms/templates/{id}/contracts",
            get(issued::contracts),
        )
        .route(
            "/printable-forms/images",
            post(images::upload)
                .layer(DefaultBodyLimit::max(images::BODY_LIMIT))
                .get(images::list),
        )
        .route(
            "/printable-forms/images/{id}",
            axum::routing::delete(images::delete),
        )
        .route(
            "/printable-forms/images/{id}/thumbnail",
            get(images::thumbnail),
        )
        .route(
            "/printable-forms/issued",
            post(issued::issue).get(issued::list),
        )
        .route("/printable-forms/issued/{id}", get(issued::get))
        .route("/printable-forms/issued/{id}/pdf", get(issued::pdf))
        .with_state(Arc::new(usecases))
}

/// What only the MCP server reads, mounted when the assistant is on.
pub fn assistant_router(pool: PgPool, designed_format: bool) -> Router {
    let templates = Arc::new(PgTemplateRepository::new(pool, designed_format));
    Router::new()
        .route(
            "/printable-forms/assistant/template-texts",
            get(templates::texts),
        )
        .with_state(Arc::new(GetTemplateTextsUseCase::new(templates)))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        templates::limits,
        templates::catalog,
        templates::list,
        templates::create,
        templates::get,
        templates::rename,
        templates::delete,
        templates::save_draft,
        templates::start_draft,
        templates::edit_draft,
        templates::preview_draft_edit,
        templates::image_link,
        templates::texts,
        templates::discard_draft,
        templates::publish,
        templates::archive,
        templates::reactivate,
        templates::copy,
        templates::version,
        templates::document_preview,
        templates::convert_definition,
        issued::issue_preview,
        issued::contracts,
        issued::issue,
        issued::list,
        issued::get,
        issued::pdf,
        images::upload,
        images::list,
        images::thumbnail,
        images::delete,
    ),
    components(schemas(
        dto::KindData,
        dto::DataSourceData,
        dto::StatusQuery,
        dto::StatusData,
        dto::CreateTemplateBody,
        dto::RenameTemplateBody,
        dto::CopyTemplateBody,
        dto::SaveDraftBody,
        dto::PublishBody,
        dto::DocumentPreviewBody,
        dto::ConvertDefinitionBody,
        dto::ConvertedDefinitionData,
        dto::ConvertedDefinitionBody,
        dto::VersionData,
        dto::DraftData,
        dto::TemplateSummaryData,
        dto::TemplateData,
        dto::TemplateBody,
        dto::TemplateListBody,
        dto::DraftIdentityData,
        dto::EditDraftBody,
        dto::DraftEditPreviewBody,
        dto::ShownChangeData,
        dto::DraftEditPreviewData,
        dto::DraftEditPreviewResponseBody,
        dto::DraftReceiptVersionData,
        dto::DraftReceiptData,
        dto::DraftReceiptBody,
        dto::ImageLinkData,
        dto::ImageLinkBody,
        dto::TemplateTextsData,
        dto::TemplateTextsBody,
        dto::VersionResponseBody,
        dto::DocumentBuilderPreviewData,
        dto::DocumentBuilderPreviewBody,
        dto::RangeData,
        dto::RangeWithDefaultData,
        dto::NumberLimitsData,
        dto::RenderWeightsData,
        dto::RenderBudgetData,
        dto::DocumentLimitsData,
        dto::LengthsData,
        dto::LimitsData,
        dto::LimitsBody,
        dto::CatalogVariableData,
        dto::CatalogGroupData,
        dto::KeyLabelData,
        dto::CatalogData,
        dto::CatalogBody,
        issued::IssuePreviewBody,
        issued::IssueBody,
        issued::IssuePreviewData,
        issued::IssuePreviewResponseBody,
        issued::ContractPickData,
        issued::ContractListBody,
        issued::IssuedFormRowData,
        issued::IssuedFormData,
        issued::IssuedFormBody,
        issued::IssuedFormListBody,
        images::UploadImageForm,
        images::ImagePurposeData,
        images::TemplateImageData,
        images::TemplateImageBody,
        images::TemplateImageListBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "printable_forms", description = "Printable documents: templates with variables, drafts, publishing and the builder preview"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation
                    .parameters
                    .get_or_insert_with(Vec::new)
                    .insert(0, RefOr::Ref(Ref::new(COMPANY_HEADER)));
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod issue_tests;
