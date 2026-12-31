use sqlx::PgPool;

use super::testing::migrate;
use crate::enterprise::value_objects::kinds::{
    AllocationOrigin, AllocationScope, CostCenterKind, CostCenterSystemKey, DocumentPurpose,
    EmployerType, FgtsRounding, GuideComponent, GuideKind, GuidePeriod, ImportFormat, ImportStatus,
    InssSubstitution, ManagementCategory, OpeningKind, RubricNature, RunSource, RunType, TaxRegime,
    ThirdPartyEntity, TitleRole, VersionKind,
};

include!("../../../../shared_kernel/testing/stored_values.rs");

#[sqlx::test(migrations = false)]
async fn every_value_the_code_writes_passes_its_check(pool: PgPool) {
    migrate(&pool).await;
    let mut stored = StoredValues::new(pool);
    stored
        .column("payroll.allocations.origin", all!(AllocationOrigin))
        .await;
    stored
        .column("payroll.allocations.scope", all!(AllocationScope))
        .await;
    stored
        .column(
            "payroll.charge_profile_third_parties.entity",
            all!(ThirdPartyEntity),
        )
        .await;
    stored
        .column("payroll.charge_profiles.employer_type", all!(EmployerType))
        .await;
    stored
        .column("payroll.charge_profiles.fgts_rounding", all!(FgtsRounding))
        .await;
    stored
        .column(
            "payroll.charge_profiles.inss_substitution",
            all!(InssSubstitution),
        )
        .await;
    stored
        .column("payroll.charge_profiles.tax_regime", all!(TaxRegime))
        .await;
    stored
        .column("payroll.cost_centers.kind", all!(CostCenterKind))
        .await;
    stored
        .column("payroll.cost_centers.system_key", all!(CostCenterSystemKey))
        .await;
    stored
        .column("payroll.documents.purpose", all!(DocumentPurpose))
        .await;
    stored
        .column("payroll.guide_titles.role", all!(TitleRole))
        .await;
    stored
        .column("payroll.guides.guide_kind", all!(GuideKind))
        .await;
    stored
        .column("payroll.guides.period", all!(GuidePeriod))
        .await;
    stored
        .column("payroll.imports.format", all!(ImportFormat))
        .await;
    stored
        .column("payroll.imports.run_type", all!(RunType))
        .await;
    stored
        .column("payroll.imports.status", all!(ImportStatus))
        .await;
    stored
        .column("payroll.provision_openings.kind", all!(OpeningKind))
        .await;
    stored
        .column("payroll.revenue_codes.component", all!(GuideComponent))
        .await;
    stored
        .column(
            "payroll.rubrics.management_category",
            all!(ManagementCategory),
        )
        .await;
    stored
        .column("payroll.rubrics.nature", all!(RubricNature))
        .await;
    stored
        .column("payroll.run_rubric_lines.nature", all!(RubricNature))
        .await;
    stored
        .column("payroll.run_versions.kind", all!(VersionKind))
        .await;
    stored
        .column("payroll.run_versions.source", all!(RunSource))
        .await;
    stored.column("payroll.runs.run_type", all!(RunType)).await;
    stored.assert();
}
