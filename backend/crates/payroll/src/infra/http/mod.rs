mod charge_profile;
mod common;
mod cost_center;
mod document;
mod import;
mod provision_opening;
mod rubric;
mod run;

#[cfg(test)]
mod qa_http_tests;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use shared_kernel::Actor;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;
use utoipa::OpenApi;

use crate::application::ports::clock::{Clock, SystemClock};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::ports::farming_directory::FarmingDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::charge_profile_repository::ChargeProfileRepository;
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::import_repository::ImportRepository;
use crate::application::repositories::traits::provision_opening_repository::ProvisionOpeningRepository;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::charge_profile::confirm::ConfirmChargeProfileUseCase;
use crate::application::usecases::charge_profile::create::CreateChargeProfileUseCase;
use crate::application::usecases::charge_profile::list::ListChargeProfilesUseCase;
use crate::application::usecases::charge_profile::supersede::SupersedeChargeProfileUseCase;
use crate::application::usecases::cost_center::list::ListCostCentersUseCase;
use crate::application::usecases::cost_center::register::RegisterCostCenterUseCase;
use crate::application::usecases::cost_center::remove::RemoveCostCenterUseCase;
use crate::application::usecases::cost_center::update::UpdateCostCenterUseCase;
use crate::application::usecases::defaults::ensure::{
    EnsurePayrollDefaultsRequest, EnsurePayrollDefaultsUseCase,
};
use crate::application::usecases::document::attach::AttachRunDocumentUseCase;
use crate::application::usecases::document::detach::DetachRunDocumentUseCase;
use crate::application::usecases::document::get_file::GetDocumentFileUseCase;
use crate::application::usecases::import::commit::{CommitImportDependencies, CommitImportUseCase};
use crate::application::usecases::import::problems::GetImportProblemsUseCase;
use crate::application::usecases::import::validate::ValidateImportUseCase;
use crate::application::usecases::provision_opening::list::ListProvisionOpeningsUseCase;
use crate::application::usecases::provision_opening::set::SetProvisionOpeningUseCase;
use crate::application::usecases::provision_opening::update::UpdateProvisionOpeningUseCase;
use crate::application::usecases::rubric::list::ListRubricsUseCase;
use crate::application::usecases::rubric::register::RegisterRubricUseCase;
use crate::application::usecases::rubric::set_active::SetRubricActiveUseCase;
use crate::application::usecases::rubric::update::UpdateRubricUseCase;
use crate::application::usecases::run::correct::CorrectRunUseCase;
use crate::application::usecases::run::diff::DiffRunVersionsUseCase;
use crate::application::usecases::run::draft_defaults::GetDraftDefaultsUseCase;
use crate::application::usecases::run::get::GetRunUseCase;
use crate::application::usecases::run::list::ListRunsUseCase;
use crate::application::usecases::run::record::RecordRunUseCase;
use crate::application::usecases::run::reverse::ReverseRunUseCase;
use crate::infra::database::charge_profile_repository::PgChargeProfileRepository;
use crate::infra::database::cost_center_repository::PgCostCenterRepository;
use crate::infra::database::defaults_repository::PgDefaultsRepository;
use crate::infra::database::document_repository::PgDocumentRepository;
use crate::infra::database::import_repository::PgImportRepository;
use crate::infra::database::provision_opening_repository::PgProvisionOpeningRepository;
use crate::infra::database::rubric_repository::PgRubricRepository;
use crate::infra::database::run_repository::PgRunRepository;

pub const DOCUMENT_BODY_LIMIT: usize = 21 * 1024 * 1024;
pub const IMPORT_BODY_LIMIT: usize = 6 * 1024 * 1024;

pub struct Ports {
    pub companies: Arc<dyn CompanyDirectory>,
    pub employees: Arc<dyn EmployeeDirectory>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub fields: Arc<dyn FarmingDirectory>,
    pub storage: Arc<dyn FileStorage>,
}

pub(crate) struct UseCases {
    pub ensure_defaults: EnsurePayrollDefaultsUseCase,
    pub list_charge_profiles: ListChargeProfilesUseCase,
    pub create_charge_profile: CreateChargeProfileUseCase,
    pub supersede_charge_profile: SupersedeChargeProfileUseCase,
    pub confirm_charge_profile: ConfirmChargeProfileUseCase,
    pub list_rubrics: ListRubricsUseCase,
    pub register_rubric: RegisterRubricUseCase,
    pub update_rubric: UpdateRubricUseCase,
    pub set_rubric_active: SetRubricActiveUseCase,
    pub list_cost_centers: ListCostCentersUseCase,
    pub register_cost_center: RegisterCostCenterUseCase,
    pub update_cost_center: UpdateCostCenterUseCase,
    pub remove_cost_center: RemoveCostCenterUseCase,
    pub list_runs: ListRunsUseCase,
    pub draft_defaults: GetDraftDefaultsUseCase,
    pub record_run: RecordRunUseCase,
    pub get_run: GetRunUseCase,
    pub diff_run: DiffRunVersionsUseCase,
    pub correct_run: CorrectRunUseCase,
    pub reverse_run: ReverseRunUseCase,
    pub attach_document: AttachRunDocumentUseCase,
    pub detach_document: DetachRunDocumentUseCase,
    pub get_document_file: GetDocumentFileUseCase,
    pub validate_import: ValidateImportUseCase,
    pub commit_import: CommitImportUseCase,
    pub import_problems: GetImportProblemsUseCase,
    pub list_openings: ListProvisionOpeningsUseCase,
    pub set_opening: SetProvisionOpeningUseCase,
    pub update_opening: UpdateProvisionOpeningUseCase,
}

pub(crate) type PayrollState = State<Arc<UseCases>>;

async fn ensure_defaults(State(usecases): PayrollState, request: Request, next: Next) -> Response {
    let actor = request.extensions().get::<Actor>().cloned();
    if let Some(actor) = actor
        && let Err(error) = usecases
            .ensure_defaults
            .handle(&actor, EnsurePayrollDefaultsRequest)
            .await
    {
        return error.into_response();
    }
    next.run(request).await
}

pub(crate) fn usecases(pool: PgPool, ports: Ports, clock: Arc<dyn Clock>) -> UseCases {
    let profiles: Arc<dyn ChargeProfileRepository> =
        Arc::new(PgChargeProfileRepository::new(pool.clone()));
    let rubrics: Arc<dyn RubricRepository> = Arc::new(PgRubricRepository::new(pool.clone()));
    let centers: Arc<dyn CostCenterRepository> =
        Arc::new(PgCostCenterRepository::new(pool.clone()));
    let runs: Arc<dyn RunRepository> = Arc::new(PgRunRepository::new(pool.clone()));
    let documents: Arc<dyn DocumentRepository> = Arc::new(PgDocumentRepository::new(pool.clone()));
    let imports: Arc<dyn ImportRepository> = Arc::new(PgImportRepository::new(pool.clone()));
    let openings: Arc<dyn ProvisionOpeningRepository> =
        Arc::new(PgProvisionOpeningRepository::new(pool.clone()));
    UseCases {
        ensure_defaults: EnsurePayrollDefaultsUseCase::new(
            Arc::new(PgDefaultsRepository::new(pool)),
            ports.companies.clone(),
        ),
        list_charge_profiles: ListChargeProfilesUseCase::new(profiles.clone()),
        create_charge_profile: CreateChargeProfileUseCase::new(profiles.clone()),
        supersede_charge_profile: SupersedeChargeProfileUseCase::new(profiles.clone()),
        confirm_charge_profile: ConfirmChargeProfileUseCase::new(profiles),
        list_rubrics: ListRubricsUseCase::new(rubrics.clone()),
        register_rubric: RegisterRubricUseCase::new(rubrics.clone()),
        update_rubric: UpdateRubricUseCase::new(rubrics.clone()),
        set_rubric_active: SetRubricActiveUseCase::new(rubrics.clone()),
        list_cost_centers: ListCostCentersUseCase::new(centers.clone()),
        register_cost_center: RegisterCostCenterUseCase::new(centers.clone(), ports.fields.clone()),
        update_cost_center: UpdateCostCenterUseCase::new(centers.clone()),
        remove_cost_center: RemoveCostCenterUseCase::new(centers, ports.employees.clone()),
        list_runs: ListRunsUseCase::new(runs.clone(), ports.employees.clone(), clock.clone()),
        draft_defaults: GetDraftDefaultsUseCase::new(runs.clone(), ports.employees.clone()),
        record_run: RecordRunUseCase::new(runs.clone(), rubrics.clone(), ports.employees.clone()),
        get_run: GetRunUseCase::new(runs.clone(), documents.clone()),
        diff_run: DiffRunVersionsUseCase::new(runs.clone()),
        correct_run: CorrectRunUseCase::new(runs.clone(), rubrics.clone(), ports.employees.clone()),
        reverse_run: ReverseRunUseCase::new(runs.clone()),
        attach_document: AttachRunDocumentUseCase::new(
            runs.clone(),
            documents.clone(),
            ports.storage.clone(),
        ),
        detach_document: DetachRunDocumentUseCase::new(documents.clone()),
        get_document_file: GetDocumentFileUseCase::new(documents.clone(), ports.storage.clone()),
        validate_import: ValidateImportUseCase::new(
            imports.clone(),
            rubrics.clone(),
            ports.partners.clone(),
            ports.employees.clone(),
            ports.storage.clone(),
            clock.clone(),
        ),
        commit_import: CommitImportUseCase::new(CommitImportDependencies {
            import_repository: imports.clone(),
            document_repository: documents,
            run_repository: runs,
            rubric_repository: rubrics,
            partner_directory: ports.partners,
            employee_directory: ports.employees.clone(),
            storage: ports.storage,
            clock,
        }),
        import_problems: GetImportProblemsUseCase::new(imports),
        list_openings: ListProvisionOpeningsUseCase::new(openings.clone()),
        set_opening: SetProvisionOpeningUseCase::new(openings.clone(), ports.employees.clone()),
        update_opening: UpdateProvisionOpeningUseCase::new(openings, ports.employees),
    }
}

pub fn router(pool: PgPool, ports: Ports) -> Router {
    routes(Arc::new(usecases(pool, ports, Arc::new(SystemClock))))
}

pub(crate) fn routes(state: Arc<UseCases>) -> Router {
    let uploads = Router::new()
        .route("/payroll/runs/{id}/documents", post(document::attach))
        .layer(DefaultBodyLimit::max(DOCUMENT_BODY_LIMIT))
        .merge(
            Router::new()
                .route("/payroll/imports", post(import::validate))
                .layer(DefaultBodyLimit::max(IMPORT_BODY_LIMIT)),
        );
    Router::new()
        .route(
            "/payroll/charge-profiles",
            get(charge_profile::list).post(charge_profile::create),
        )
        .route(
            "/payroll/charge-profiles/{id}",
            patch(charge_profile::supersede),
        )
        .route(
            "/payroll/charge-profiles/{id}/confirm",
            post(charge_profile::confirm),
        )
        .route("/payroll/rubrics", get(rubric::list).post(rubric::register))
        .route("/payroll/rubrics/{id}", patch(rubric::update))
        .route("/payroll/rubrics/{id}/deactivate", post(rubric::deactivate))
        .route("/payroll/rubrics/{id}/reactivate", post(rubric::reactivate))
        .route(
            "/payroll/cost-centers",
            get(cost_center::list).post(cost_center::register),
        )
        .route(
            "/payroll/cost-centers/{id}",
            patch(cost_center::update).delete(cost_center::remove),
        )
        .route("/payroll/runs", get(run::list).post(run::record))
        .route("/payroll/runs/draft-defaults", get(run::draft_defaults))
        .route("/payroll/runs/{id}", get(run::get))
        .route(
            "/payroll/runs/{id}/versions",
            get(run::versions).post(run::correct),
        )
        .route("/payroll/runs/{id}/versions/{number}/diff", get(run::diff))
        .route("/payroll/runs/{id}/reverse", post(run::reverse))
        .route(
            "/payroll/runs/{id}/documents/{document_id}",
            delete(document::detach),
        )
        .route("/payroll/documents/{id}/file", get(document::file))
        .route("/payroll/import-template", get(import::template))
        .route("/payroll/imports/{id}/commit", post(import::commit))
        .route("/payroll/imports/{id}/problems", get(import::problems))
        .route(
            "/payroll/provision-openings",
            get(provision_opening::list).post(provision_opening::set),
        )
        .route(
            "/payroll/provision-openings/{id}",
            patch(provision_opening::update),
        )
        .merge(uploads)
        .route_layer(from_fn_with_state(state.clone(), ensure_defaults))
        .with_state(state)
}

#[derive(OpenApi)]
#[openapi(
    paths(
        charge_profile::list,
        charge_profile::create,
        charge_profile::supersede,
        charge_profile::confirm,
        rubric::list,
        rubric::register,
        rubric::update,
        rubric::deactivate,
        rubric::reactivate,
        cost_center::list,
        cost_center::register,
        cost_center::update,
        cost_center::remove,
        run::list,
        run::draft_defaults,
        run::record,
        run::get,
        run::versions,
        run::diff,
        run::correct,
        run::reverse,
        document::attach,
        document::detach,
        document::file,
        import::template,
        import::validate,
        import::commit,
        import::problems,
        provision_opening::list,
        provision_opening::set,
        provision_opening::update,
    ),
    components(schemas(
        charge_profile::ThirdPartyData,
        charge_profile::ChargeRatesBody,
        charge_profile::CreateChargeProfileBody,
        charge_profile::ChargeProfileData,
        charge_profile::ChargeProfileBody,
        charge_profile::ChargeProfileListBody,
        rubric::RubricTermsBody,
        rubric::RegisterRubricBody,
        rubric::UpdateRubricBody,
        rubric::VersionBody,
        rubric::RubricData,
        rubric::RubricBody,
        rubric::RubricListBody,
        cost_center::RegisterCostCenterBody,
        cost_center::UpdateCostCenterBody,
        cost_center::CostCenterData,
        cost_center::CostCenterBody,
        cost_center::CostCenterListBody,
        run::TotalsData,
        run::RubricLineBody,
        run::RunEmployeeBody,
        run::RecordRunBody,
        run::CorrectRunBody,
        run::ReverseRunBody,
        run::WarningData,
        run::RubricLineData,
        run::RunEmployeeData,
        run::RunData,
        run::RunBody,
        run::VersionSummaryData,
        run::RunDocumentData,
        run::RunDetailBody,
        run::RunSummaryData,
        run::RunCountsData,
        run::RunListMeta,
        run::RunListBody,
        run::VersionListBody,
        run::DraftEmployeeData,
        run::DraftDefaultsBody,
        run::EmployeeDiffData,
        run::DiffBody,
        run::RunExistsDetail,
        run::RunExistsBody,
        document::AttachDocumentForm,
        document::RunDocumentBody,
        import::ValidateImportForm,
        import::ProblemData,
        import::DetectedData,
        import::ImportData,
        import::ImportBody,
        import::ValidatedImportBody,
        import::CommitImportBody,
        import::ImportProblemsBody,
        provision_opening::SetOpeningBody,
        provision_opening::UpdateOpeningBody,
        provision_opening::OpeningData,
        provision_opening::OpeningBody,
        provision_opening::OpeningListBody,
    ))
)]
pub struct ApiDoc;
