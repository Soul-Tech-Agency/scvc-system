use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{BROKER_DEBIT_ACTIVE, authorize, with_labels};
use crate::application::repositories::traits::commission_repository::{
    BrokerDebitFilter, BrokerDebitLine,
};
use crate::application::usecases::{Labels, Ports, Repositories, page};

pub struct GetBrokerDebitRequest {
    pub id: Uuid,
}

pub struct GetBrokerDebitResponse {
    pub data: BrokerDebitLine,
    pub labels: Labels,
}

pub struct GetBrokerDebitUseCase {
    repositories: Repositories,
    ports: Ports,
    active: bool,
}

impl GetBrokerDebitUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            active: BROKER_DEBIT_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetBrokerDebitRequest,
    ) -> Result<GetBrokerDebitResponse, UseCaseError> {
        authorize(actor)?;
        let mut lines = if self.active {
            let filter = BrokerDebitFilter {
                proposal_id: Some(request.id),
                ..BrokerDebitFilter::default()
            };
            self.repositories
                .commissions
                .list_broker_debits(actor.company_id(), &filter, &page(None, None)?)
                .await?
                .items
        } else {
            Vec::new()
        };
        let labels = with_labels(&self.repositories, &self.ports, actor, &mut lines).await?;
        let data = lines.pop().ok_or(UseCaseError::NotFound("broker_debit"))?;
        Ok(GetBrokerDebitResponse { data, labels })
    }
}

#[cfg(test)]
impl GetBrokerDebitUseCase {
    /// Lets the tests read a debit while a release has it off.
    pub fn showing_debits(mut self) -> Self {
        self.active = true;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::broker_debit_tests::{decided, overpaid};
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::value_objects::broker_debit::{BrokerDebitEventKind, BrokerDebitStatus};

    async fn get(
        kit: &Kit,
        actor: &Actor,
        id: Uuid,
    ) -> Result<GetBrokerDebitResponse, UseCaseError> {
        GetBrokerDebitUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .showing_debits()
            .handle(actor, GetBrokerDebitRequest { id })
            .await
    }

    #[tokio::test]
    async fn a_declined_debit_names_who_declined_and_the_reason_is_only_for_who_reads_reasons() {
        let (sold, _) = overpaid(&[10_000]).await;
        let kit = &sold.kit;
        decided(&sold, 0, BrokerDebitEventKind::Declined);
        let event = kit.store.state().broker_debit_events[0].clone();
        let author = event.created_by.unwrap();
        kit.members.set(kit.company_id, author, "Maria");

        let shown = get(kit, &kit.owner(), event.proposal_id).await.unwrap();

        assert_eq!(shown.data.status, BrokerDebitStatus::Declined);
        assert_eq!(
            shown.data.events[0].reason.as_deref(),
            Some("Acertado por fora")
        );
        assert_eq!(shown.labels.member(author), Some("Maria"));
        let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
        for actor in [kit.member(&["commission:read", "title:read"]), assistant] {
            let shown = get(kit, &actor, event.proposal_id).await.unwrap();
            assert_eq!(shown.data.events[0].reason, None);
            assert_eq!(shown.labels.member(author), Some("Maria"));
        }
    }

    #[tokio::test]
    async fn a_debit_of_another_company_an_unknown_one_and_any_while_off_are_not_found() {
        let (sold, _) = overpaid(&[10_000]).await;
        let kit = &sold.kit;
        let id = kit.store.state().broker_debit_proposals[0].id();

        let off = GetBrokerDebitUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), GetBrokerDebitRequest { id })
            .await;
        for result in [
            off,
            get(kit, &Kit::new().owner(), id).await,
            get(kit, &kit.owner(), Uuid::now_v7()).await,
        ] {
            assert!(matches!(
                result.err(),
                Some(UseCaseError::NotFound("broker_debit"))
            ));
        }
        assert!(get(kit, &kit.owner(), id).await.is_ok());
    }
}
