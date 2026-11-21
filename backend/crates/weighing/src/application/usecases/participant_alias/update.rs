use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::snapshot;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::AliasRepository;
use crate::enterprise::entities::ParticipantAlias;

pub(crate) struct UpdateParticipantAliasRequest {
    pub(crate) id: Uuid,
    pub(crate) partner_id: Option<Option<Uuid>>,
    pub(crate) own_stock: Option<bool>,
}

pub(crate) struct UpdateParticipantAliasResponse {
    pub(crate) data: ParticipantAlias,
}

pub(crate) struct UpdateParticipantAliasUseCase {
    alias_repository: Arc<dyn AliasRepository>,
    partners: Arc<dyn PartnerDirectory>,
}

impl UpdateParticipantAliasUseCase {
    pub(crate) fn new(
        alias_repository: Arc<dyn AliasRepository>,
        partners: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            alias_repository,
            partners,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateParticipantAliasRequest,
    ) -> Result<UpdateParticipantAliasResponse, UseCaseError> {
        actor.require("participant_alias:update")?;

        let mut alias = self
            .alias_repository
            .find_participant(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("participant_alias"))?;
        let before = snapshot(&alias);
        let previous = alias.partner_id();
        let (partner_id, own_stock) = match (request.partner_id, request.own_stock) {
            (Some(Some(partner_id)), None) => (Some(partner_id), false),
            (None, Some(true)) => (None, true),
            (partner_id, own_stock) => (
                partner_id.unwrap_or(previous),
                own_stock.unwrap_or(alias.own_stock()),
            ),
        };
        alias.link(partner_id, own_stock)?;
        if let Some(Some(partner_id)) = request.partner_id
            && !self.partners.exists(actor.company_id(), partner_id).await?
        {
            return Err(UseCaseError::NotFound("partner"));
        }

        let action = ActionPerformed::new(
            actor,
            "weighing.participant_alias.update",
            "participant_alias",
            alias.id(),
        )
        .before(before)
        .after(snapshot(&alias))
        .personal_fields(["/name"])
        .subject_ids(previous.into_iter().chain(alias.partner_id()));
        if !self
            .alias_repository
            .update_participant(&alias, &action)
            .await?
        {
            return Err(UseCaseError::NotFound("participant_alias"));
        }

        Ok(UpdateParticipantAliasResponse { data: alias })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{
        invalid_field, is_forbidden, not_found, owner, restricted,
    };
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::application::usecases::ticket::register::tests::request;
    use crate::enterprise::entities::scale::tests::scale;

    async fn alias(fake: &Arc<FakeWeighing>, company: Uuid) -> ParticipantAlias {
        let scale = fake.add_scale(scale(company));
        RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), request(scale.id(), "1"))
            .await
            .unwrap();
        fake.participant_aliases()[0].clone()
    }

    #[tokio::test]
    async fn links_to_a_partner_then_to_the_own_stock() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let alias = alias(&fake, company).await;
        let partner = Uuid::now_v7();
        ports.add_partner(company, partner);
        let usecase = UpdateParticipantAliasUseCase::new(fake.clone(), ports);
        let actor = restricted(company, &["participant_alias:update"]);

        let linked = usecase
            .handle(
                &actor,
                UpdateParticipantAliasRequest {
                    id: alias.id(),
                    partner_id: Some(Some(partner)),
                    own_stock: None,
                },
            )
            .await
            .unwrap()
            .data;
        let own = usecase
            .handle(
                &actor,
                UpdateParticipantAliasRequest {
                    id: alias.id(),
                    partner_id: Some(None),
                    own_stock: Some(true),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(linked.partner_id(), Some(partner));
        assert_eq!((own.partner_id(), own.own_stock()), (None, true));
        assert_eq!(fake.participant_aliases()[0], own);
        let actions = fake.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "weighing.participant_alias.update");
        assert_eq!(action.subject_ids, vec![partner]);
        assert_eq!(action.personal_fields, ["/name"]);
    }

    #[tokio::test]
    async fn rejects_an_unknown_partner_both_links_and_a_missing_permission() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let alias = alias(&fake, company).await;
        let usecase = UpdateParticipantAliasUseCase::new(fake.clone(), ports);
        let request = |partner_id, own_stock| UpdateParticipantAliasRequest {
            id: alias.id(),
            partner_id,
            own_stock,
        };

        let unknown = usecase
            .handle(&owner(company), request(Some(Some(Uuid::now_v7())), None))
            .await;
        let both = usecase
            .handle(
                &owner(company),
                request(Some(Some(Uuid::now_v7())), Some(true)),
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &["participant_alias:read"]),
                request(None, None),
            )
            .await;

        assert_eq!(not_found(&unknown), Some("partner"));
        assert_eq!(invalid_field(&both), Some("own_stock"));
        assert!(is_forbidden(&forbidden));
        assert_eq!(fake.actions().len(), 1);
    }
}

#[cfg(test)]
mod absent_fields {
    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::owner;
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::application::usecases::ticket::register::tests::request;
    use crate::enterprise::entities::scale::tests::scale;

    #[tokio::test]
    async fn an_absent_field_keeps_its_value() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), request(scale.id(), "1"))
            .await
            .unwrap();
        let alias = fake.participant_aliases()[0].clone();
        let partner = Uuid::now_v7();
        ports.add_partner(company, partner);
        let usecase = UpdateParticipantAliasUseCase::new(fake.clone(), ports);
        let update = |partner_id, own_stock| UpdateParticipantAliasRequest {
            id: alias.id(),
            partner_id,
            own_stock,
        };
        usecase
            .handle(&owner(company), update(Some(Some(partner)), None))
            .await
            .unwrap();

        let unchanged = usecase
            .handle(&owner(company), update(None, None))
            .await
            .unwrap()
            .data;
        let unlinked = usecase
            .handle(&owner(company), update(Some(None), None))
            .await
            .unwrap()
            .data;
        let own = usecase
            .handle(&owner(company), update(None, Some(true)))
            .await
            .unwrap()
            .data;
        let kept_own = usecase
            .handle(&owner(company), update(None, None))
            .await
            .unwrap()
            .data;
        let relinked = usecase
            .handle(&owner(company), update(Some(Some(partner)), None))
            .await
            .unwrap()
            .data;
        let own_again = usecase
            .handle(&owner(company), update(None, Some(true)))
            .await
            .unwrap()
            .data;
        let both = usecase
            .handle(&owner(company), update(Some(Some(partner)), Some(true)))
            .await;

        assert_eq!(unchanged.partner_id(), Some(partner));
        assert_eq!(unlinked.partner_id(), None);
        assert!(own.own_stock());
        assert!(kept_own.own_stock());
        assert_eq!(
            (relinked.partner_id(), relinked.own_stock()),
            (Some(partner), false)
        );
        assert_eq!(
            (own_again.partner_id(), own_again.own_stock()),
            (None, true)
        );
        assert!(matches!(
            both,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "own_stock",
                ..
            }))
        ));
    }
}
