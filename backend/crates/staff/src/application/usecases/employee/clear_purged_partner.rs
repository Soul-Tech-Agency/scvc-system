use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::usecases::require_system;

pub struct ClearPurgedPartnerRequest {
    pub partner_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct ClearPurgedPartnerResponse {
    pub data: i64,
}

pub struct ClearPurgedPartnerUseCase {
    company_data_repository: Arc<dyn CompanyDataRepository>,
}

impl ClearPurgedPartnerUseCase {
    pub fn new(company_data_repository: Arc<dyn CompanyDataRepository>) -> Self {
        Self {
            company_data_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ClearPurgedPartnerRequest,
    ) -> Result<ClearPurgedPartnerResponse, UseCaseError> {
        require_system(actor)?;

        let employees = self
            .company_data_repository
            .count_partner_employees(actor.company_id(), request.partner_id)
            .await?;
        if employees == 0 {
            self.company_data_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(ClearPurgedPartnerResponse { data: 0 });
        }

        let action =
            ActionPerformed::new(actor, "staff.partner_purged", "partner", request.partner_id)
                .after(json!({ "employees": employees }));
        let cleared = self
            .company_data_repository
            .clear_partner(
                actor.company_id(),
                request.partner_id,
                &action,
                &request.inbox,
                actor,
                chrono::Utc::now(),
            )
            .await?;

        Ok(ClearPurgedPartnerResponse {
            data: if cleared { employees } else { 0 },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, at, days_ago, inbox, owner, system};

    #[tokio::test]
    async fn clears_the_job_title_and_notes_and_keeps_dates_and_punches_once() {
        let world = World::new();
        world.punch(&world.jose, at(days_ago(1), "07:58"));
        let usecase = ClearPurgedPartnerUseCase::new(world.store.clone());
        let entry = inbox("staff.PartnerPurged");
        let request = || ClearPurgedPartnerRequest {
            partner_id: world.jose.partner_id(),
            inbox: entry,
        };

        let first = usecase
            .handle(&system(world.company_id), request())
            .await
            .unwrap();
        let again = usecase
            .handle(&system(world.company_id), request())
            .await
            .unwrap();

        let jose = world.store.employee(world.jose.id()).unwrap();
        assert_eq!(first.data, 1);
        assert_eq!(again.data, 0);
        assert_eq!(jose.job_title(), "");
        assert_eq!(jose.notes(), None);
        assert_eq!(jose.admitted_on(), world.jose.admitted_on());
        assert_eq!(world.store.punches().len(), 1);
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "staff.partner_purged");
        assert_eq!(actions[0].after, Some(json!({ "employees": 1 })));
    }

    #[tokio::test]
    async fn a_partner_who_was_never_an_employee_records_nothing() {
        let world = World::new();

        let response = ClearPurgedPartnerUseCase::new(world.store.clone())
            .handle(
                &system(world.company_id),
                ClearPurgedPartnerRequest {
                    partner_id: world.pedro_partner,
                    inbox: inbox("staff.PartnerPurged"),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, 0);
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_clears() {
        let world = World::new();

        assert!(matches!(
            ClearPurgedPartnerUseCase::new(world.store.clone())
                .handle(
                    &owner(world.company_id),
                    ClearPurgedPartnerRequest {
                        partner_id: world.jose.partner_id(),
                        inbox: inbox("staff.PartnerPurged"),
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
