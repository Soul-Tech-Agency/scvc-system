mod application;
mod enterprise;
mod infra;

#[cfg(test)]
#[path = "../tests/fixtures/farm_2026_10.rs"]
mod farm_2026_10;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

use application::repositories::traits::cost_center_repository::CostCenterRepository;
use application::usecases::charges::ChargeSources;
use enterprise::value_objects::competence::Competence;
use infra::database::open_month::ReadsOnly;

pub use application::ports::closed_months::ClosedMonths;
pub use application::ports::company_directory::CompanyDirectory;
pub use application::ports::employee_directory::{DirectoryEmployee, EmployeeDirectory};
pub use application::ports::farming_directory::{DirectoryField, FarmingDirectory};
pub use application::ports::finance_directory::{
    FinanceDirectory, FinancePayment, FinanceTitle, PaymentKind,
};
pub use application::ports::partner_directory::{DirectoryPartner, PartnerDirectory};
pub use application::usecases::charge_profile::confirm::{
    ConfirmChargeProfileRequest, ConfirmChargeProfileUseCase,
};
pub use application::usecases::charge_profile::create::{
    CreateChargeProfileRequest, CreateChargeProfileUseCase,
};
pub use application::usecases::charge_profile::list::{
    ListChargeProfilesRequest, ListChargeProfilesUseCase,
};
pub use application::usecases::charge_profile::supersede::{
    SupersedeChargeProfileRequest, SupersedeChargeProfileUseCase,
};
pub use application::usecases::charge_profile::{ChargeRatesInput, profile_json};
pub use application::usecases::company::purge::{
    PurgeCompanyPayrollRequest, PurgeCompanyPayrollResponse, PurgeCompanyPayrollUseCase,
};
pub use application::usecases::cost_center::cost_center_json;
pub use application::usecases::cost_center::list::{
    ListCostCentersRequest, ListCostCentersUseCase,
};
pub use application::usecases::cost_center::register::{
    RegisterCostCenterRequest, RegisterCostCenterUseCase,
};
pub use application::usecases::cost_center::update::{
    UpdateCostCenterRequest, UpdateCostCenterUseCase,
};
pub use application::usecases::costs::{
    CenterCost, CostRow, CostSources, EmployerCostsUseCase, FieldAmount, FieldCost,
    GetEmployerCostsRequest, MonthCosts, SectorCost, SectorCosts,
};
pub use application::usecases::defaults::ensure::{
    EnsurePayrollDefaultsRequest, EnsurePayrollDefaultsUseCase,
};
pub use application::usecases::document::precheck::RunDocumentPrecheck;
pub use application::usecases::net_pay::{NetPay, NetPayPurpose, NetPayQuery};
pub use application::usecases::provision_opening::list::{
    ListProvisionOpeningsRequest, ListProvisionOpeningsUseCase,
};
pub use application::usecases::provision_opening::opening_json;
pub use application::usecases::provision_opening::set::{
    SetProvisionOpeningRequest, SetProvisionOpeningUseCase,
};
pub use application::usecases::rubric::list::{ListRubricsRequest, ListRubricsUseCase};
pub use application::usecases::rubric::register::{RegisterRubricRequest, RegisterRubricUseCase};
pub use application::usecases::rubric::set_active::{
    SetRubricActiveRequest, SetRubricActiveUseCase,
};
pub use application::usecases::rubric::update::{UpdateRubricRequest, UpdateRubricUseCase};
pub use application::usecases::rubric::{RubricTermsInput, rubric_json};
pub use application::usecases::run::correct::{CorrectRunRequest, CorrectRunUseCase};
pub use application::usecases::run::get::{GetRunRequest, GetRunUseCase};
pub use application::usecases::run::record::{RecordRunRequest, RecordRunUseCase};
pub use application::usecases::run::reverse::{ReverseRunRequest, ReverseRunUseCase};
pub use application::usecases::run::{
    ReportedTotalsInput, RubricLineInput, RunEmployeeInput, version_json,
};
pub use enterprise::services::charges::{ChargeBase, EstimatedCharges, diverges, estimate};
pub use enterprise::value_objects::adjustment_key::{
    PAYROLL_ADJUSTMENT_NAMESPACE, thirteenth_first_key,
};
pub use infra::database::allocation_repository::PgAllocationRepository;
pub use infra::database::charge_profile_repository::PgChargeProfileRepository;
pub use infra::database::cost_center_repository::PgCostCenterRepository;
pub use infra::database::defaults_repository::PgDefaultsRepository;
pub use infra::database::export::export_company;
pub use infra::database::guide_repository::PgGuideRepository;
pub use infra::database::provision_opening_repository::PgProvisionOpeningRepository;
pub use infra::database::purge_repository::PgPurgeRepository;
pub use infra::database::revenue_code_repository::PgRevenueCodeRepository;
pub use infra::database::rubric_repository::PgRubricRepository;
pub use infra::database::run_repository::PgRunRepository;
pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, Ports, router, router_with_uploads, run_document_precheck};
pub use shared_kernel::value_objects::PAYROLL_READ;

pub const PERMISSIONS: &[&str] = &[
    "payroll:create",
    PAYROLL_READ,
    "payroll:update",
    "payroll_guide:manage",
    "payroll_summary:read",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub async fn net_pay(
    pool: &sqlx::PgPool,
    actor: &shared_kernel::Actor,
    partner_id: uuid::Uuid,
    run_employee_id: uuid::Uuid,
    purpose: NetPayPurpose,
) -> Result<NetPay, shared_kernel::UseCaseError> {
    NetPayQuery::new(
        std::sync::Arc::new(PgRunRepository::read_only(pool.clone())),
        std::sync::Arc::new(PgRubricRepository::new(pool.clone())),
    )
    .net_pay(actor, partner_id, run_employee_id, purpose)
    .await
}

/// Whether the company has this cost center, not removed: the sector of an employee, for `staff`
/// through `app`.
pub async fn cost_center_exists(
    pool: &sqlx::PgPool,
    company_id: uuid::Uuid,
    cost_center_id: uuid::Uuid,
) -> Result<bool, shared_kernel::RepositoryError> {
    Ok(PgCostCenterRepository::new(pool.clone())
        .find(company_id, cost_center_id)
        .await?
        .is_some())
}

/// The employer cost of each talhão with one, month by month, from `from` to `to`, both the first
/// day of a month. Read-only, for another module through `app`: it checks no permission, so who
/// shows the figures does (see `FieldAmount`), and it refuses over 24 months. It reads one month at a time.
pub async fn find_field_costs(
    pool: &sqlx::PgPool,
    employees: std::sync::Arc<dyn EmployeeDirectory>,
    finance: std::sync::Arc<dyn FinanceDirectory>,
    company_id: uuid::Uuid,
    from: chrono::NaiveDate,
    to: chrono::NaiveDate,
) -> Result<Vec<FieldCost>, shared_kernel::UseCaseError> {
    use std::sync::Arc;

    let from = Competence::new("from", from)?;
    let to = Competence::new("to", to)?;
    let closed_months = Arc::new(ReadsOnly);
    EmployerCostsUseCase::new(CostSources {
        charges: ChargeSources {
            runs: Arc::new(PgRunRepository::read_only(pool.clone())),
            rubrics: Arc::new(PgRubricRepository::new(pool.clone())),
            profiles: Arc::new(PgChargeProfileRepository::new(pool.clone())),
            guides: Arc::new(PgGuideRepository::new(pool.clone(), closed_months.clone())),
            codes: Arc::new(PgRevenueCodeRepository::new(pool.clone())),
            finance,
        },
        allocations: Arc::new(PgAllocationRepository::new(pool.clone(), closed_months)),
        cost_centers: Arc::new(PgCostCenterRepository::new(pool.clone())),
        employees,
    })
    .by_field(company_id, from, to)
    .await
}

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Permission;
    use sqlx::PgPool;

    use super::*;

    #[test]
    fn exports_the_folha_and_summary_permissions() {
        assert_eq!(
            PERMISSIONS,
            [
                "payroll:create",
                "payroll:read",
                "payroll:update",
                "payroll_guide:manage",
                "payroll_summary:read"
            ]
        );
        for permission in PERMISSIONS {
            assert!(
                Permission::new(permission, PERMISSIONS).is_ok(),
                "{permission}"
            );
        }
    }

    #[test]
    fn only_an_owner_lets_a_member_manage_the_guides() {
        assert!(
            shared_kernel::value_objects::OWNER_GRANTED_PERMISSIONS
                .contains(&application::usecases::PAYROLL_GUIDE_MANAGE)
        );
    }

    #[test]
    fn serves_farms_and_grain_merchants() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn migrate_keeps_its_history_in_the_payroll_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('payroll._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(table.as_deref(), Some("payroll._sqlx_migrations"));
    }
}
