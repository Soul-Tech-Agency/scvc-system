use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::AliasRepository;
use crate::application::usecases::require_system;

pub(crate) struct UnlinkProductRequest {
    pub(crate) product_id: Uuid,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct UnlinkProductResponse {
    pub(crate) unlinked: Option<u64>,
}

pub(crate) struct UnlinkProductUseCase {
    alias_repository: Arc<dyn AliasRepository>,
}

impl UnlinkProductUseCase {
    pub(crate) fn new(alias_repository: Arc<dyn AliasRepository>) -> Self {
        Self { alias_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UnlinkProductRequest,
    ) -> Result<UnlinkProductResponse, UseCaseError> {
        require_system(actor.caller())?;

        let action_actor = actor.clone();
        let product_id = request.product_id;
        let unlinked = self
            .alias_repository
            .unlink_product(
                actor.company_id(),
                product_id,
                Box::new(move |count| {
                    ActionPerformed::new(
                        &action_actor,
                        "weighing.product_purged",
                        "product",
                        product_id,
                    )
                    .after(json!({ "product_aliases": count }))
                }),
                &request.inbox,
            )
            .await?;

        Ok(UnlinkProductResponse { unlinked })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::owner;
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::application::usecases::ticket::register::tests::request;
    use crate::enterprise::entities::scale::tests::scale;

    #[tokio::test]
    async fn unlinks_the_product_aliases_once_per_event() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), request(scale.id(), "1"))
            .await
            .unwrap();
        let product = Uuid::now_v7();
        fake.link_product("12", Some(product));
        let usecase = UnlinkProductUseCase::new(fake.clone());
        let inbox = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "weighing.ProductPurged",
        };
        let actor = Actor::system(None, company);

        let first = usecase
            .handle(
                &actor,
                UnlinkProductRequest {
                    product_id: product,
                    inbox: inbox.clone(),
                },
            )
            .await
            .unwrap();
        let replay = usecase
            .handle(
                &actor,
                UnlinkProductRequest {
                    product_id: product,
                    inbox,
                },
            )
            .await
            .unwrap();

        assert_eq!((first.unlinked, replay.unlinked), (Some(1), None));
        assert_eq!(fake.product_aliases()[0].product_id(), None);
        assert_eq!(
            fake.actions().last().unwrap().action,
            "weighing.product_purged"
        );
    }
}
