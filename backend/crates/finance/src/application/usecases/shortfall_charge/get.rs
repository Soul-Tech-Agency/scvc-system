use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{READ, ShortfallChargeView, view_one};
use crate::application::usecases::{Labels, Ports, Repositories};

pub struct GetShortfallChargeRequest {
    pub id: Uuid,
}

pub struct GetShortfallChargeResponse {
    pub data: ShortfallChargeView,
    pub labels: Labels,
}

pub struct GetShortfallChargeUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetShortfallChargeUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetShortfallChargeRequest,
    ) -> Result<GetShortfallChargeResponse, UseCaseError> {
        actor.require(READ)?;
        let charge = self
            .repositories
            .service_contracts
            .shortfall_charge(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("waiver_shortfall_charge"))?;
        let (data, labels) =
            view_one(&self.repositories, &self.ports, actor.company_id(), charge).await?;
        Ok(GetShortfallChargeResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::application::usecases::shortfall_charge::approve::proposed_due_on;
    use crate::application::usecases::shortfall_charge::tests::pending;
    use crate::enterprise::entities::waiver_shortfall_charge::ShortfallReduction;
    use crate::enterprise::value_objects::calendar::today;
    use crate::enterprise::value_objects::waiver_shortfall::LevelingCause;

    fn usecase(kit: &Kit) -> GetShortfallChargeUseCase {
        GetShortfallChargeUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn answers_the_charge_with_its_reductions_and_the_proposed_due_date() {
        let kit = Kit::new();
        let charge = pending(&kit, sacks(10), Some(200));
        let reduction = ShortfallReduction {
            id: Uuid::now_v7(),
            company_id: kit.company_id,
            charge_id: charge.id(),
            quantity_before: sacks(12),
            quantity_after: sacks(10),
            cause: LevelingCause::TicketLinked,
            ticket_id: Some(Uuid::now_v7()),
            withdrawal_id: None,
            movement_id: None,
            created_at: Utc::now(),
            created_by: None,
        };
        kit.store
            .seed(|state| state.shortfall_reductions.push(reduction.clone()));

        let response = usecase(&kit)
            .handle(
                &kit.member(&[READ]),
                GetShortfallChargeRequest { id: charge.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data.charge, charge);
        assert_eq!(response.data.reductions, Some(vec![reduction]));
        assert_eq!(
            response.data.proposed_due_on,
            Some(proposed_due_on(today(), None))
        );
        assert_eq!(response.labels.partner(kit.producer), Some("João da Silva"));
    }

    #[tokio::test]
    async fn another_company_and_a_member_without_withdrawal_read_are_refused() {
        let kit = Kit::new();
        let charge = pending(&kit, sacks(10), None);
        let other = Kit::new();

        assert!(matches!(
            usecase(&other)
                .handle(
                    &other.owner(),
                    GetShortfallChargeRequest { id: charge.id() }
                )
                .await,
            Err(UseCaseError::NotFound("waiver_shortfall_charge"))
        ));
        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.member(&["service_contract:read"]),
                    GetShortfallChargeRequest { id: charge.id() }
                )
                .await,
            Err(UseCaseError::Forbidden(READ))
        ));
    }
}
