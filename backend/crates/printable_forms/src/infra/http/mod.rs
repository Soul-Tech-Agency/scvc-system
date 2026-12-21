mod dto;
mod templates;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use shared_kernel::typeset::Typesetter;
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::document_pages::DocumentPages;
use crate::application::ports::font_coverage::FontCoverage;
use crate::application::repositories::template_repository::TemplateRepository;
use crate::application::usecases::template::archive::ArchiveTemplateUseCase;
use crate::application::usecases::template::catalog::GetDocumentCatalogUseCase;
use crate::application::usecases::template::copy::CopyTemplateUseCase;
use crate::application::usecases::template::create::CreateTemplateUseCase;
use crate::application::usecases::template::delete::DeleteTemplateUseCase;
use crate::application::usecases::template::discard_draft::DiscardTemplateDraftUseCase;
use crate::application::usecases::template::get::GetTemplateUseCase;
use crate::application::usecases::template::limits::GetLimitsUseCase;
use crate::application::usecases::template::list::ListTemplatesUseCase;
use crate::application::usecases::template::preview::PreviewDocumentUseCase;
use crate::application::usecases::template::publish::PublishTemplateUseCase;
use crate::application::usecases::template::reactivate::ReactivateTemplateUseCase;
use crate::application::usecases::template::rename::RenameTemplateUseCase;
use crate::application::usecases::template::save_draft::SaveTemplateDraftUseCase;
use crate::application::usecases::template::start_draft::StartTemplateDraftUseCase;
use crate::application::usecases::template::version::GetTemplateVersionUseCase;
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
    discard_draft: DiscardTemplateDraftUseCase,
    publish: PublishTemplateUseCase,
    archive: ArchiveTemplateUseCase,
    reactivate: ReactivateTemplateUseCase,
    copy: CopyTemplateUseCase,
    version: GetTemplateVersionUseCase,
    preview: PreviewDocumentUseCase,
}

type PrintableFormsState = axum::extract::State<Arc<UseCases>>;

pub fn router(
    pool: PgPool,
    company_directory: Arc<dyn CompanyDirectory>,
    typesetter: Typesetter,
) -> Router {
    let templates: Arc<dyn TemplateRepository> = Arc::new(PgTemplateRepository::new(pool));
    let fonts: Arc<dyn FontCoverage> = Arc::new(TypesetFontCoverage);
    let pages: Arc<dyn DocumentPages> = Arc::new(DocumentRenderer::new(typesetter));
    let usecases = UseCases {
        limits: GetLimitsUseCase::new(),
        catalog: GetDocumentCatalogUseCase::new(),
        list: ListTemplatesUseCase::new(templates.clone()),
        create: CreateTemplateUseCase::new(templates.clone()),
        get: GetTemplateUseCase::new(templates.clone()),
        rename: RenameTemplateUseCase::new(templates.clone()),
        delete: DeleteTemplateUseCase::new(templates.clone()),
        save_draft: SaveTemplateDraftUseCase::new(
            templates.clone(),
            company_directory.clone(),
            fonts.clone(),
        ),
        start_draft: StartTemplateDraftUseCase::new(templates.clone()),
        discard_draft: DiscardTemplateDraftUseCase::new(templates.clone()),
        publish: PublishTemplateUseCase::new(
            templates.clone(),
            company_directory.clone(),
            fonts.clone(),
            pages.clone(),
        ),
        archive: ArchiveTemplateUseCase::new(templates.clone()),
        reactivate: ReactivateTemplateUseCase::new(templates.clone()),
        copy: CopyTemplateUseCase::new(templates.clone()),
        version: GetTemplateVersionUseCase::new(templates),
        preview: PreviewDocumentUseCase::new(company_directory, fonts, pages),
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
            "/printable-forms/templates/{id}",
            get(templates::get)
                .patch(templates::rename)
                .delete(templates::delete),
        )
        .route(
            "/printable-forms/templates/{id}/draft",
            post(templates::start_draft)
                .put(templates::save_draft)
                .delete(templates::discard_draft),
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
        .with_state(Arc::new(usecases))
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
        templates::discard_draft,
        templates::publish,
        templates::archive,
        templates::reactivate,
        templates::copy,
        templates::version,
        templates::document_preview,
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
        dto::VersionData,
        dto::DraftData,
        dto::TemplateSummaryData,
        dto::TemplateData,
        dto::TemplateBody,
        dto::TemplateListBody,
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
