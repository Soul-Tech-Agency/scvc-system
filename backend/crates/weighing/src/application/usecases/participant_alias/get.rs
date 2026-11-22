use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::AliasRepository;
use crate::enterprise::entities::ParticipantAlias;

pub(crate) struct GetParticipantAliasRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetParticipantAliasResponse {
    pub(crate) data: ParticipantAlias,
}

pub(crate) struct GetParticipantAliasUseCase {
    alias_repository: Arc<dyn AliasRepository>,
}

impl GetParticipantAliasUseCase {
    pub(crate) fn new(alias_repository: Arc<dyn AliasRepository>) -> Self {
        Self { alias_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetParticipantAliasRequest,
    ) -> Result<GetParticipantAliasResponse, UseCaseError> {
        actor.require("participant_alias:read")?;

        let alias = self
            .alias_repository
            .find_participant(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("participant_alias"))?;

        Ok(GetParticipantAliasResponse { data: alias })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, not_found, owner, restricted};
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::application::usecases::ticket::register::tests::request;
    use crate::enterprise::entities::scale::tests::scale;

    #[tokio::test]
    async fn gets_an_alias_of_the_company() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), request(scale.id(), "1"))
            .await
            .unwrap();
        let alias = fake.participant_aliases()[0].clone();
        let usecase = GetParticipantAliasUseCase::new(fake);

        let found = usecase
            .handle(
                &restricted(company, &["participant_alias:read"]),
                GetParticipantAliasRequest { id: alias.id() },
            )
            .await
            .unwrap();
        let other = usecase
            .handle(
                &owner(Uuid::now_v7()),
                GetParticipantAliasRequest { id: alias.id() },
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &["product_alias:read"]),
                GetParticipantAliasRequest { id: alias.id() },
            )
            .await;

        assert_eq!(found.data, alias);
        assert_eq!(not_found(&other), Some("participant_alias"));
        assert!(is_forbidden(&forbidden));
    }
}
