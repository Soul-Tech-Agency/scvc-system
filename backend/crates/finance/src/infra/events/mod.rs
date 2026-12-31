mod company_purged;
mod fiscal_note_changed;
mod harvest_surplus_recorded;
mod harvest_surplus_rejected;
mod input_receipt_rejected;
mod movement_registered;
mod partner_purged;
mod purchase_rejected;
mod scheduled_salary_amount_changed;
mod scheduled_salary_launch_requested;
mod scheduled_salary_launch_withdrawn;
mod withholding_competence_stale;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::planting_directory::PlantingDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::purchase_request_directory::PurchaseRequestDirectory;
use crate::application::ports::stock_directory::StockDirectory;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::usecases::Ports;
use crate::application::usecases::company::purge::PurgeCompanyFinanceUseCase;
use crate::application::usecases::document::fiscal_note::ProjectFiscalNoteUseCase;
use crate::application::usecases::employee_payment::scheduled_salary::{
    CancelScheduledSalaryUseCase, ChangeScheduledSalaryAmountUseCase,
    RegisterScheduledSalaryUseCase,
};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::harvest_closing::apply_surplus_result::ApplyHarvestSurplusResultUseCase;
use crate::application::usecases::input_purchase::reject_receipt::RejectInputReceiptUseCase;
use crate::application::usecases::movement::apply::ApplyMovementUseCase;
use crate::application::usecases::purchase::reject::RejectPurchaseUseCase;
use crate::application::usecases::withholding_competence::refresh::RefreshCompetenceUseCase;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::repositories;
use company_purged::CompanyPurgedSubscriber;
use fiscal_note_changed::FiscalNoteChangedSubscriber;
use harvest_surplus_recorded::HarvestSurplusRecordedSubscriber;
use harvest_surplus_rejected::HarvestSurplusRejectedSubscriber;
use input_receipt_rejected::InputReceiptRejectedSubscriber;
use movement_registered::MovementRegisteredSubscriber;
use partner_purged::PartnerPurgedSubscriber;
use purchase_rejected::PurchaseRejectedSubscriber;
use scheduled_salary_amount_changed::EmployeeSalaryLaunchAmountChangedSubscriber;
use scheduled_salary_launch_requested::EmployeeSalaryLaunchRequestedSubscriber;
use scheduled_salary_launch_withdrawn::EmployeeSalaryLaunchWithdrawnSubscriber;
use withholding_competence_stale::WithholdingCompetenceStaleSubscriber;

#[allow(clippy::too_many_arguments)]
pub fn subscribers(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    products: Arc<dyn ProductCatalog>,
    harvests: Arc<dyn HarvestCatalog>,
    tickets: Arc<dyn TicketDirectory>,
    stock: Arc<dyn StockDirectory>,
    members: Arc<dyn MemberDirectory>,
    plantings: Arc<dyn PlantingDirectory>,
    purchase_requests: Arc<dyn PurchaseRequestDirectory>,
    file_storage: Arc<dyn FileStorage>,
) -> Vec<Arc<dyn EventSubscriber>> {
    let repositories = repositories(&pool);
    let ports = Ports {
        partners,
        products,
        harvests,
        tickets,
        stock,
        members,
        plantings,
        purchase_requests,
    };

    vec![
        Arc::new(MovementRegisteredSubscriber::new(
            ApplyMovementUseCase::new(repositories.clone(), ports.clone()),
        )),
        Arc::new(PurchaseRejectedSubscriber::new(RejectPurchaseUseCase::new(
            repositories.clone(),
        ))),
        Arc::new(InputReceiptRejectedSubscriber::new(
            RejectInputReceiptUseCase::new(repositories.clone()),
        )),
        Arc::new(HarvestSurplusRecordedSubscriber::new(
            ApplyHarvestSurplusResultUseCase::new(repositories.clone()),
        )),
        Arc::new(HarvestSurplusRejectedSubscriber::new(
            ApplyHarvestSurplusResultUseCase::new(repositories.clone()),
        )),
        Arc::new(EmployeeSalaryLaunchRequestedSubscriber::new(
            RegisterScheduledSalaryUseCase::new(repositories.clone(), ports),
        )),
        Arc::new(EmployeeSalaryLaunchWithdrawnSubscriber::new(
            CancelScheduledSalaryUseCase::new(repositories.clone()),
        )),
        Arc::new(EmployeeSalaryLaunchAmountChangedSubscriber::new(
            ChangeScheduledSalaryAmountUseCase::new(repositories.clone()),
        )),
        Arc::new(PartnerPurgedSubscriber::new(
            ForgetEncontroReasonsUseCase::new(repositories.clone()),
        )),
        Arc::new(CompanyPurgedSubscriber::new(
            PurgeCompanyFinanceUseCase::new(
                Arc::new(PgCompanyDataRepository::new(pool)),
                repositories.unit_of_work,
                file_storage,
            ),
        )),
    ]
}

/// The `FiscalNoteChanged` subscriber (ADR 0016 Decision 6). `app` registers it beside
/// `subscribers` in slice S3, with the event catalog row and the fiscal publisher.
pub fn fiscal_note_subscriber(pool: PgPool) -> Arc<dyn EventSubscriber> {
    Arc::new(FiscalNoteChangedSubscriber::new(
        ProjectFiscalNoteUseCase::new(repositories(&pool).documents),
    ))
}

/// The `WithholdingCompetenceStale` subscriber (ADR 0028 Delta 2 §2): finance publishes it and
/// consumes it. `app` registers it beside `fiscal_note_subscriber`.
pub fn withholding_competence_subscriber(pool: PgPool) -> Arc<dyn EventSubscriber> {
    Arc::new(WithholdingCompetenceStaleSubscriber::new(
        RefreshCompetenceUseCase::new(
            repositories(&pool),
            Arc::new(crate::infra::database::competence::PgCompetence::new(pool)),
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::harvest_catalog::FakeHarvestCatalog;
    use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::planting_directory::FakePlantingDirectory;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::fakes::purchase_request_directory::FakePurchaseRequestDirectory;
    use crate::application::ports::fakes::stock_directory::FakeStockDirectory;
    use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;

    fn registered() -> Vec<Arc<dyn EventSubscriber>> {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        subscribers(
            pool,
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeProductCatalog::default()),
            Arc::new(FakeHarvestCatalog::default()),
            Arc::new(FakeTicketDirectory::default()),
            Arc::new(FakeStockDirectory::default()),
            Arc::new(FakeMemberDirectory::default()),
            Arc::new(FakePlantingDirectory::default()),
            Arc::new(FakePurchaseRequestDirectory::default()),
            Arc::new(shared_kernel::storage::InMemoryFileStorage::default()),
        )
    }

    #[tokio::test]
    async fn registers_one_subscriber_per_event_finance_consumes() {
        let registered: Vec<(&str, &str)> = registered()
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(
            registered,
            [
                ("finance.MovementRegistered", "MovementRegistered"),
                ("finance.PurchaseRejected", "PurchaseRejected"),
                ("finance.InputReceiptRejected", "InputReceiptRejected"),
                ("finance.HarvestSurplusRecorded", "HarvestSurplusRecorded"),
                ("finance.HarvestSurplusRejected", "HarvestSurplusRejected"),
                (
                    "finance.EmployeeSalaryLaunchRequested",
                    "EmployeeSalaryLaunchRequested"
                ),
                (
                    "finance.EmployeeSalaryLaunchWithdrawn",
                    "EmployeeSalaryLaunchWithdrawn"
                ),
                (
                    "finance.EmployeeSalaryLaunchAmountChanged",
                    "EmployeeSalaryLaunchAmountChanged"
                ),
                ("finance.PartnerPurged", "PartnerPurged"),
                ("finance.CompanyPurged", "CompanyPurged"),
            ]
        );
    }

    #[tokio::test]
    async fn the_competence_subscriber_consumes_withholding_competence_stale() {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        let subscriber = withholding_competence_subscriber(pool);

        assert_eq!(
            (subscriber.name(), subscriber.event_type()),
            (
                "finance.WithholdingCompetenceStale",
                "WithholdingCompetenceStale"
            )
        );
    }

    #[tokio::test]
    async fn a_payload_that_does_not_decode_fails_with_a_fixed_text() {
        use shared_kernel::events::{EventEnvelope, UserPurged};

        for subscriber in registered() {
            let envelope = EventEnvelope {
                event_type: subscriber.event_type().to_string(),
                ..EventEnvelope::new(
                    &shared_kernel::Caller::system(None),
                    &UserPurged {
                        user_id: uuid::Uuid::now_v7(),
                    },
                )
            };

            let error = subscriber.handle(&envelope).await.unwrap_err().to_string();

            assert_eq!(
                error,
                format!("could not decode the {} payload", subscriber.event_type())
            );
        }
    }
}
