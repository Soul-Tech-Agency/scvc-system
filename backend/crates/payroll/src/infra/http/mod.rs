mod allocation;
mod charge_profile;
mod common;
mod cost_center;
mod document;
mod figures;
mod guide;
mod import;
mod provision_opening;
mod report;
mod revenue_code;
mod rubric;
mod run;
mod staged;

#[cfg(test)]
mod names_tests;
#[cfg(test)]
mod qa_http_tests;
#[cfg(test)]
mod qa_p4_tests;
#[cfg(test)]
mod qa_p4d1_tests;
#[cfg(test)]
mod staged_tests;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use shared_kernel::Actor;
use shared_kernel::storage::{FileStorage, StagedUploads};
use sqlx::PgPool;
use utoipa::openapi::{Content, Ref, RefOr, ResponseBuilder};
use utoipa::{Modify, OpenApi};

use crate::application::ports::clock::{Clock, SystemClock};
use crate::application::ports::closed_months::ClosedMonths;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::ports::farming_directory::FarmingDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::allocation_repository::AllocationRepository;
use crate::application::repositories::traits::charge_profile_repository::ChargeProfileRepository;
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::guide_repository::GuideRepository;
use crate::application::repositories::traits::import_repository::ImportRepository;
use crate::application::repositories::traits::provision_opening_repository::ProvisionOpeningRepository;
use crate::application::repositories::traits::revenue_code_repository::RevenueCodeRepository;
use crate::application::repositories::traits::rubric_repository::RubricRepository;
use crate::application::repositories::traits::run_repository::RunRepository;
use crate::application::usecases::allocation::clear::ClearMonthAllocationUseCase;
use crate::application::usecases::allocation::list::ListAllocationsUseCase;
use crate::application::usecases::allocation::set::SetAllocationUseCase;
use crate::application::usecases::charge_profile::confirm::ConfirmChargeProfileUseCase;
use crate::application::usecases::charge_profile::create::CreateChargeProfileUseCase;
use crate::application::usecases::charge_profile::list::ListChargeProfilesUseCase;
use crate::application::usecases::charge_profile::supersede::SupersedeChargeProfileUseCase;
use crate::application::usecases::charges::{ChargeSources, GetChargesUseCase};
use crate::application::usecases::cost_center::list::ListCostCentersUseCase;
use crate::application::usecases::cost_center::register::RegisterCostCenterUseCase;
use crate::application::usecases::cost_center::remove::RemoveCostCenterUseCase;
use crate::application::usecases::cost_center::update::UpdateCostCenterUseCase;
use crate::application::usecases::costs::{CostSources, EmployerCostsUseCase};
use crate::application::usecases::defaults::ensure::{
    EnsurePayrollDefaultsRequest, EnsurePayrollDefaultsUseCase,
};
use crate::application::usecases::document::attach::AttachRunDocumentUseCase;
use crate::application::usecases::document::attach_staged::AttachStagedRunDocumentUseCase;
use crate::application::usecases::document::detach::DetachRunDocumentUseCase;
use crate::application::usecases::document::get_file::GetDocumentFileUseCase;
use crate::application::usecases::document::precheck::RunDocumentPrecheck;
use crate::application::usecases::employee_names::ResolveEmployeeNamesUseCase;
use crate::application::usecases::guide::payables::{GuidePayables, ListGuidePayablesUseCase};
use crate::application::usecases::guide::record::RecordGuideUseCase;
use crate::application::usecases::guide::remove::RemoveGuideUseCase;
use crate::application::usecases::guide::update::UpdateGuideUseCase;
use crate::application::usecases::import::commit::{CommitImportDependencies, CommitImportUseCase};
use crate::application::usecases::import::problems::GetImportProblemsUseCase;
use crate::application::usecases::import::validate::ValidateImportUseCase;
use crate::application::usecases::provision_opening::list::ListProvisionOpeningsUseCase;
use crate::application::usecases::provision_opening::set::SetProvisionOpeningUseCase;
use crate::application::usecases::provision_opening::update::UpdateProvisionOpeningUseCase;
use crate::application::usecases::provisions::{ProvisionSources, ProvisionsUseCase};
use crate::application::usecases::reconciliation::ReconciliationUseCase;
use crate::application::usecases::revenue_code::list::ListRevenueCodesUseCase;
use crate::application::usecases::revenue_code::register::RegisterRevenueCodeUseCase;
use crate::application::usecases::revenue_code::update::UpdateRevenueCodeUseCase;
use crate::application::usecases::rubric::list::ListRubricsUseCase;
use crate::application::usecases::rubric::register::RegisterRubricUseCase;
use crate::application::usecases::rubric::set_active::SetRubricActiveUseCase;
use crate::application::usecases::rubric::update::UpdateRubricUseCase;
use crate::application::usecases::run::SnapshotSources;
use crate::application::usecases::run::correct::CorrectRunUseCase;
use crate::application::usecases::run::diff::DiffRunVersionsUseCase;
use crate::application::usecases::run::draft_defaults::GetDraftDefaultsUseCase;
use crate::application::usecases::run::get::GetRunUseCase;
use crate::application::usecases::run::list::ListRunsUseCase;
use crate::application::usecases::run::record::RecordRunUseCase;
use crate::application::usecases::run::reverse::ReverseRunUseCase;
use crate::infra::database::allocation_repository::PgAllocationRepository;
use crate::infra::database::charge_profile_repository::PgChargeProfileRepository;
use crate::infra::database::cost_center_repository::PgCostCenterRepository;
use crate::infra::database::defaults_repository::PgDefaultsRepository;
use crate::infra::database::document_repository::PgDocumentRepository;
use crate::infra::database::guide_repository::PgGuideRepository;
use crate::infra::database::import_repository::PgImportRepository;
use crate::infra::database::provision_opening_repository::PgProvisionOpeningRepository;
use crate::infra::database::revenue_code_repository::PgRevenueCodeRepository;
use crate::infra::database::rubric_repository::PgRubricRepository;
use crate::infra::database::run_repository::PgRunRepository;
use staged::NoStagedUploads;

pub const DOCUMENT_BODY_LIMIT: usize = 21 * 1024 * 1024;
pub const IMPORT_BODY_LIMIT: usize = 6 * 1024 * 1024;

pub struct Ports {
    pub companies: Arc<dyn CompanyDirectory>,
    pub employees: Arc<dyn EmployeeDirectory>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub fields: Arc<dyn FarmingDirectory>,
    pub finance: Arc<dyn FinanceDirectory>,
    pub storage: Arc<dyn FileStorage>,
    /// Asked inside the write's transaction: give it connections of its own.
    pub closed_months: Arc<dyn ClosedMonths>,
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
    pub attach_staged_document: AttachStagedRunDocumentUseCase,
    pub detach_document: DetachRunDocumentUseCase,
    pub get_document_file: GetDocumentFileUseCase,
    pub validate_import: ValidateImportUseCase,
    pub commit_import: CommitImportUseCase,
    pub import_problems: GetImportProblemsUseCase,
    pub list_openings: ListProvisionOpeningsUseCase,
    pub set_opening: SetProvisionOpeningUseCase,
    pub update_opening: UpdateProvisionOpeningUseCase,
    pub list_revenue_codes: ListRevenueCodesUseCase,
    pub register_revenue_code: RegisterRevenueCodeUseCase,
    pub update_revenue_code: UpdateRevenueCodeUseCase,
    pub list_guide_payables: ListGuidePayablesUseCase,
    pub record_guide: RecordGuideUseCase,
    pub update_guide: UpdateGuideUseCase,
    pub remove_guide: RemoveGuideUseCase,
    pub list_allocations: ListAllocationsUseCase,
    pub set_allocation: SetAllocationUseCase,
    pub clear_allocation: ClearMonthAllocationUseCase,
    pub charges: GetChargesUseCase,
    pub costs: EmployerCostsUseCase,
    pub provisions: ProvisionsUseCase,
    pub reconciliation: ReconciliationUseCase,
    pub employee_names: ResolveEmployeeNamesUseCase,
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

pub(crate) fn usecases(
    pool: PgPool,
    ports: Ports,
    uploads: Arc<dyn StagedUploads>,
    clock: Arc<dyn Clock>,
) -> UseCases {
    let profiles: Arc<dyn ChargeProfileRepository> =
        Arc::new(PgChargeProfileRepository::new(pool.clone()));
    let rubrics: Arc<dyn RubricRepository> = Arc::new(PgRubricRepository::new(pool.clone()));
    let centers: Arc<dyn CostCenterRepository> =
        Arc::new(PgCostCenterRepository::new(pool.clone()));
    let closed_months = ports.closed_months.clone();
    let runs: Arc<dyn RunRepository> =
        Arc::new(PgRunRepository::new(pool.clone(), closed_months.clone()));
    let documents: Arc<dyn DocumentRepository> = Arc::new(PgDocumentRepository::new(pool.clone()));
    let imports: Arc<dyn ImportRepository> = Arc::new(PgImportRepository::new(pool.clone()));
    let openings: Arc<dyn ProvisionOpeningRepository> =
        Arc::new(PgProvisionOpeningRepository::new(pool.clone()));
    let allocations: Arc<dyn AllocationRepository> = Arc::new(PgAllocationRepository::new(
        pool.clone(),
        closed_months.clone(),
    ));
    let guides: Arc<dyn GuideRepository> =
        Arc::new(PgGuideRepository::new(pool.clone(), closed_months));
    let codes: Arc<dyn RevenueCodeRepository> =
        Arc::new(PgRevenueCodeRepository::new(pool.clone()));
    let snapshot_sources = SnapshotSources {
        allocations: allocations.clone(),
        cost_centers: centers.clone(),
    };
    let charge_sources = || ChargeSources {
        runs: runs.clone(),
        rubrics: rubrics.clone(),
        profiles: profiles.clone(),
        guides: guides.clone(),
        codes: codes.clone(),
        finance: ports.finance.clone(),
    };
    let payables = GuidePayables {
        guides: guides.clone(),
        finance: ports.finance.clone(),
        employees: ports.employees.clone(),
        partners: ports.partners.clone(),
    };
    UseCases {
        ensure_defaults: EnsurePayrollDefaultsUseCase::new(
            Arc::new(PgDefaultsRepository::new(pool)),
            ports.companies.clone(),
        ),
        list_charge_profiles: ListChargeProfilesUseCase::new(profiles.clone()),
        create_charge_profile: CreateChargeProfileUseCase::new(profiles.clone()),
        supersede_charge_profile: SupersedeChargeProfileUseCase::new(profiles.clone()),
        confirm_charge_profile: ConfirmChargeProfileUseCase::new(profiles.clone()),
        list_rubrics: ListRubricsUseCase::new(rubrics.clone()),
        register_rubric: RegisterRubricUseCase::new(rubrics.clone()),
        update_rubric: UpdateRubricUseCase::new(rubrics.clone()),
        set_rubric_active: SetRubricActiveUseCase::new(rubrics.clone()),
        list_cost_centers: ListCostCentersUseCase::new(centers.clone()),
        register_cost_center: RegisterCostCenterUseCase::new(centers.clone(), ports.fields.clone()),
        update_cost_center: UpdateCostCenterUseCase::new(centers.clone()),
        remove_cost_center: RemoveCostCenterUseCase::new(centers.clone(), ports.employees.clone()),
        list_runs: ListRunsUseCase::new(runs.clone(), ports.employees.clone(), clock.clone()),
        draft_defaults: GetDraftDefaultsUseCase::new(runs.clone(), ports.employees.clone()),
        record_run: RecordRunUseCase::new(runs.clone(), rubrics.clone(), ports.employees.clone())
            .with_allocations(snapshot_sources.clone()),
        get_run: GetRunUseCase::new(runs.clone(), documents.clone()),
        diff_run: DiffRunVersionsUseCase::new(runs.clone()),
        correct_run: CorrectRunUseCase::new(runs.clone(), rubrics.clone(), ports.employees.clone())
            .with_allocations(snapshot_sources.clone()),
        reverse_run: ReverseRunUseCase::new(runs.clone()),
        attach_document: AttachRunDocumentUseCase::new(
            runs.clone(),
            documents.clone(),
            ports.storage.clone(),
            clock.clone(),
        ),
        attach_staged_document: AttachStagedRunDocumentUseCase::new(
            runs.clone(),
            documents.clone(),
            ports.storage.clone(),
            uploads,
            clock.clone(),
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
            run_repository: runs.clone(),
            rubric_repository: rubrics.clone(),
            partner_directory: ports.partners.clone(),
            employee_directory: ports.employees.clone(),
            storage: ports.storage.clone(),
            clock: clock.clone(),
        })
        .with_allocations(snapshot_sources),
        import_problems: GetImportProblemsUseCase::new(imports),
        list_openings: ListProvisionOpeningsUseCase::new(openings.clone(), ports.employees.clone()),
        set_opening: SetProvisionOpeningUseCase::new(openings.clone(), ports.employees.clone()),
        update_opening: UpdateProvisionOpeningUseCase::new(
            openings.clone(),
            ports.employees.clone(),
        ),
        list_revenue_codes: ListRevenueCodesUseCase::new(codes.clone()),
        register_revenue_code: RegisterRevenueCodeUseCase::new(codes.clone()),
        update_revenue_code: UpdateRevenueCodeUseCase::new(codes.clone()),
        list_guide_payables: ListGuidePayablesUseCase::new(payables.clone()),
        record_guide: RecordGuideUseCase::new(codes.clone(), payables.clone()),
        update_guide: UpdateGuideUseCase::new(codes.clone(), payables),
        remove_guide: RemoveGuideUseCase::new(guides.clone()),
        list_allocations: ListAllocationsUseCase::new(
            allocations.clone(),
            centers.clone(),
            ports.employees.clone(),
        ),
        set_allocation: SetAllocationUseCase::new(
            allocations.clone(),
            centers.clone(),
            ports.employees.clone(),
            clock,
        ),
        clear_allocation: ClearMonthAllocationUseCase::new(allocations.clone()),
        charges: GetChargesUseCase::new(charge_sources()),
        costs: EmployerCostsUseCase::new(CostSources {
            charges: charge_sources(),
            allocations,
            cost_centers: centers,
            employees: ports.employees.clone(),
        }),
        provisions: ProvisionsUseCase::new(ProvisionSources {
            charges: charge_sources(),
            openings,
            employees: ports.employees.clone(),
        }),
        reconciliation: ReconciliationUseCase::new(
            runs.clone(),
            rubrics.clone(),
            ports.partners.clone(),
            ports.finance.clone(),
        ),
        employee_names: ResolveEmployeeNamesUseCase::new(ports.partners.clone()),
    }
}

/// The routes without a staging area: every `upload_id` answers 404.
pub fn router(pool: PgPool, ports: Ports) -> Router {
    router_with_uploads(pool, ports, Arc::new(NoStagedUploads))
}

/// The routes with the files sent in parts (ADR 0029).
pub fn router_with_uploads(pool: PgPool, ports: Ports, uploads: Arc<dyn StagedUploads>) -> Router {
    routes(Arc::new(usecases(
        pool,
        ports,
        uploads,
        Arc::new(SystemClock),
    )))
}

/// The precheck of `UploadPurpose::PayrollRunDocument`, for `POST /uploads`.
pub fn run_document_precheck(pool: PgPool) -> RunDocumentPrecheck {
    RunDocumentPrecheck::new(Arc::new(PgRunRepository::read_only(pool)))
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
        .route(
            "/payroll/revenue-codes",
            get(revenue_code::list).post(revenue_code::register),
        )
        .route("/payroll/revenue-codes/{id}", patch(revenue_code::update))
        .route("/payroll/guides", post(guide::record))
        .route("/payroll/guides/payables", get(guide::payables))
        .route(
            "/payroll/guides/{id}",
            patch(guide::update).delete(guide::remove),
        )
        .route("/payroll/charges", get(figures::charges))
        .route("/payroll/provisions", get(figures::provisions))
        .route("/payroll/provisions/{employee_id}", get(figures::statement))
        .route("/payroll/reconciliation", get(figures::reconciliation))
        .route("/payroll/reports/cost-centers", get(report::cost_centers))
        .route("/payroll/allocations", get(allocation::list))
        .route("/payroll/allocations/bulk", post(allocation::bulk))
        .route("/payroll/allocations/{employee_id}", put(allocation::put))
        .route(
            "/payroll/allocations/{employee_id}/months/{competence}",
            delete(allocation::clear_month),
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
        revenue_code::list,
        revenue_code::register,
        revenue_code::update,
        guide::payables,
        guide::record,
        guide::update,
        guide::remove,
        figures::charges,
        figures::provisions,
        figures::statement,
        figures::reconciliation,
        report::cost_centers,
        allocation::list,
        allocation::put,
        allocation::bulk,
        allocation::clear_month,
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
        rubric::RubricVersionBody,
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
        import::PayrollImportBody,
        import::ValidatedImportBody,
        import::CommitImportBody,
        import::ImportProblemsBody,
        provision_opening::SetOpeningBody,
        provision_opening::UpdateOpeningBody,
        provision_opening::OpeningData,
        provision_opening::OpeningBody,
        provision_opening::OpeningListBody,
        revenue_code::RegisterRevenueCodeBody,
        revenue_code::UpdateRevenueCodeBody,
        revenue_code::RevenueCodeData,
        revenue_code::RevenueCodeBody,
        revenue_code::RevenueCodeListBody,
        guide::GuideTitleBody,
        guide::GuideLineBody,
        guide::RecordGuideBody,
        guide::UpdateGuideBody,
        guide::GuideData,
        guide::GuideBody,
        guide::GuidePayableData,
        guide::GuidePayableListBody,
        figures::ChargeGroupData,
        figures::SocialSecurityData,
        figures::WithholdingData,
        figures::ConsistencyData,
        figures::GuideTitleTotalData,
        figures::ChargeGuideData,
        figures::EmployeeFgtsData,
        figures::ChargesData,
        figures::ChargesBody,
        figures::AmountsData,
        figures::ProvisionBalanceData,
        figures::ProvisionListBody,
        figures::StatementRowData,
        figures::ProvisionStatementBody,
        figures::PaymentData,
        figures::OriginData,
        figures::UnmatchedTitleData,
        figures::ReconciliationRowData,
        figures::ReconciliationBody,
        report::SectorCostData,
        report::SectorCostMeta,
        report::SectorCostBody,
        allocation::ShareData,
        allocation::SetAllocationBody,
        allocation::BulkAllocationBody,
        allocation::AllocationRowData,
        allocation::AllocationListBody,
        allocation::AllocationSetData,
        allocation::AllocationSetBody,
    )),
    modifiers(&ActiveCompanyHeader, &StandardResponses),
    tags((name = "payroll", description = "Folha de pagamento: charge profiles, rubrics, cost centers, runs and their versions, imports, guides, charges, provisions, allocations and the reconciliation with finance"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

const STANDARD_RESPONSES: [(&str, &str); 3] = [
    (
        "400",
        "Malformed request (`bad_request`) or no active company (`company_required`)",
    ),
    ("401", "Not logged in (`unauthenticated`)"),
    ("500", "Unexpected error (`internal`)"),
];

struct StandardResponses;

impl Modify for StandardResponses {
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
                let paged = operation
                    .parameters
                    .iter()
                    .flatten()
                    .any(|parameter| matches!(parameter, RefOr::T(parameter) if parameter.name == "per_page"));
                let page = paged.then_some(("422", "Invalid page or filter (`invalid`)"));
                for (status, description) in STANDARD_RESPONSES.into_iter().chain(page) {
                    operation
                        .responses
                        .responses
                        .entry(status.to_string())
                        .or_insert_with(|| {
                            RefOr::T(
                                ResponseBuilder::new()
                                    .description(description)
                                    .content(
                                        "application/json",
                                        Content::new(Some(Ref::from_schema_name("ErrorBody"))),
                                    )
                                    .build(),
                            )
                        });
                }
            }
        }
    }
}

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
