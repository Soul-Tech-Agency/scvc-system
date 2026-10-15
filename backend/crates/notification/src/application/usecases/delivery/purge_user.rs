use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::require_system;
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;

pub struct PurgeUserDeliveriesRequest {
    pub user_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct PurgeUserDeliveriesResponse {
    pub data: i64,
}

pub struct PurgeUserDeliveriesUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
}

impl PurgeUserDeliveriesUseCase {
    pub fn new(delivery_repository: Arc<dyn DeliveryRepository>) -> Self {
        Self {
            delivery_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: PurgeUserDeliveriesRequest,
    ) -> Result<PurgeUserDeliveriesResponse, UseCaseError> {
        require_system(caller)?;

        let deliveries = self
            .delivery_repository
            .count_of_user(request.user_id)
            .await?;
        if deliveries == 0 {
            self.delivery_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeUserDeliveriesResponse { data: 0 });
        }

        let action =
            ActionPerformed::new(caller, "notification.user_purged", "user", request.user_id)
                .after(json!({ "deliveries": deliveries }))
                .subject_ids([request.user_id]);
        let purged = self
            .delivery_repository
            .purge_user(request.user_id, &action, &request.inbox)
            .await?;

        Ok(PurgeUserDeliveriesResponse {
            data: if purged { deliveries } else { 0 },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::inbox;
    use crate::enterprise::entities::delivery::Delivery;
    use crate::enterprise::value_objects::delivery::destination::Destination;
    use crate::enterprise::value_objects::delivery::template::Template;

    fn delivery_to(user_id: Uuid) -> Delivery {
        Delivery::new(
            Uuid::now_v7(),
            user_id,
            Destination::new(Channel::Email, "ana@example.com").unwrap(),
            Template::LoginCode,
            None,
        )
        .unwrap()
    }

    fn request(user_id: Uuid) -> PurgeUserDeliveriesRequest {
        PurgeUserDeliveriesRequest {
            user_id,
            inbox: inbox("notification.UserPurged"),
        }
    }

    #[tokio::test]
    async fn deletes_only_the_deliveries_of_the_purged_user() {
        let (user_id, stranger) = (Uuid::now_v7(), Uuid::now_v7());
        let repository = Arc::new(FakeDeliveryRepository::with(vec![
            delivery_to(user_id),
            delivery_to(stranger),
            delivery_to(user_id),
        ]));
        let request = request(user_id);
        let entry = request.inbox;

        let purged = PurgeUserDeliveriesUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data;

        assert_eq!(purged, 2);
        assert!(
            repository
                .all()
                .iter()
                .all(|delivery| delivery.user_id() == stranger)
        );
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn records_one_action_with_only_the_count() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeDeliveryRepository::with(vec![
            delivery_to(user_id),
            delivery_to(user_id),
        ]));

        PurgeUserDeliveriesUseCase::new(repository.clone())
            .handle(&Caller::system(None), request(user_id))
            .await
            .unwrap();

        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "notification.user_purged");
        assert_eq!(actions[0].entity, "user");
        assert_eq!(actions[0].entity_id, user_id);
        assert_eq!(actions[0].before, None);
        assert_eq!(actions[0].after, Some(json!({ "deliveries": 2 })));
        assert_eq!(actions[0].subject_ids, [user_id]);
    }

    #[tokio::test]
    async fn an_event_delivered_twice_records_one_action() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeDeliveryRepository::with(vec![delivery_to(user_id)]));
        let usecase = PurgeUserDeliveriesUseCase::new(repository.clone());
        let first = request(user_id);
        let again = PurgeUserDeliveriesRequest {
            user_id,
            inbox: first.inbox,
        };
        usecase.handle(&Caller::system(None), first).await.unwrap();

        let response = usecase.handle(&Caller::system(None), again).await.unwrap();

        assert_eq!(response.data, 0);
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn without_deliveries_records_only_the_inbox_entry() {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let request = request(Uuid::now_v7());
        let entry = request.inbox;

        PurgeUserDeliveriesUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(repository.inbox_has(&entry));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_purges_deliveries() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeDeliveryRepository::with(vec![delivery_to(user_id)]));

        assert!(matches!(
            PurgeUserDeliveriesUseCase::new(repository.clone())
                .handle(
                    &Caller::new(None, CallerKind::User(user_id)),
                    request(user_id)
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert_eq!(repository.all().len(), 1);
    }
}
