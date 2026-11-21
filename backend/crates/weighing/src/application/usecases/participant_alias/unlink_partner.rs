use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::AliasRepository;
use crate::application::usecases::require_system;

pub(crate) struct UnlinkPartnerRequest {
    pub(crate) partner_id: Uuid,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct UnlinkPartnerResponse {
    pub(crate) unlinked: Option<u64>,
}

pub(crate) struct UnlinkPartnerUseCase {
    alias_repository: Arc<dyn AliasRepository>,
}

impl UnlinkPartnerUseCase {
    pub(crate) fn new(alias_repository: Arc<dyn AliasRepository>) -> Self {
        Self { alias_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UnlinkPartnerRequest,
    ) -> Result<UnlinkPartnerResponse, UseCaseError> {
        require_system(actor.caller())?;

        let action_actor = actor.clone();
        let partner_id = request.partner_id;
        let unlinked = self
            .alias_repository
            .unlink_partner(
                actor.company_id(),
                partner_id,
                Box::new(move |count| {
                    ActionPerformed::new(
                        &action_actor,
                        "weighing.partner_purged",
                        "partner",
                        partner_id,
                    )
                    .after(json!({ "participant_aliases": count }))
                    .subject_ids([partner_id])
                }),
                &request.inbox,
            )
            .await?;

        Ok(UnlinkPartnerResponse { unlinked })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::PartnerType;

    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, owner};
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::application::usecases::ticket::register::tests::request;
    use crate::enterprise::entities::scale::tests::scale;

    #[tokio::test]
    async fn unlinks_the_partner_aliases_once_per_event() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), request(scale.id(), "1"))
            .await
            .unwrap();
        let partner = Uuid::now_v7();
        fake.link_participant(PartnerType::Producer, Some(partner), false);
        let usecase = UnlinkPartnerUseCase::new(fake.clone());
        let inbox = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "weighing.PartnerPurged",
        };
        let actor = Actor::system(None, company);

        let first = usecase
            .handle(
                &actor,
                UnlinkPartnerRequest {
                    partner_id: partner,
                    inbox: inbox.clone(),
                },
            )
            .await
            .unwrap();
        let replay = usecase
            .handle(
                &actor,
                UnlinkPartnerRequest {
                    partner_id: partner,
                    inbox,
                },
            )
            .await
            .unwrap();
        let user = usecase
            .handle(
                &owner(company),
                UnlinkPartnerRequest {
                    partner_id: partner,
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "weighing.PartnerPurged",
                    },
                },
            )
            .await;

        assert_eq!((first.unlinked, replay.unlinked), (Some(1), None));
        assert_eq!(fake.participant_aliases()[0].partner_id(), None);
        let actions = fake.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "weighing.partner_purged");
        assert_eq!(action.entity_id, partner);
        assert_eq!(action.after, Some(json!({ "participant_aliases": 1 })));
        assert_eq!(action.subject_ids, vec![partner]);
        assert!(is_forbidden(&user));
    }
}

#[cfg(test)]
mod qa_tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;

    #[tokio::test]
    async fn the_purge_action_names_the_purged_partner_in_subject_ids() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let partner = Uuid::now_v7();

        UnlinkPartnerUseCase::new(fake.clone())
            .handle(
                &Actor::system(None, company),
                UnlinkPartnerRequest {
                    partner_id: partner,
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "weighing.PartnerPurged",
                    },
                },
            )
            .await
            .unwrap();

        let actions = fake.actions();
        assert_eq!(actions.last().unwrap().subject_ids, vec![partner]);
    }
}
