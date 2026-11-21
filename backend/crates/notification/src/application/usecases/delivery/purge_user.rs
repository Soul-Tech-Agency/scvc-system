use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::DeliveryRepository;
use crate::application::usecases::require_system;

pub(crate) struct PurgeUserDeliveriesRequest {
    pub(crate) inbox: InboxEntry,
    pub(crate) user_id: Uuid,
}

pub(crate) struct PurgeUserDeliveriesResponse {
    pub(crate) data: Option<u64>,
}

pub(crate) struct PurgeUserDeliveriesUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
}

impl PurgeUserDeliveriesUseCase {
    pub(crate) fn new(delivery_repository: Arc<dyn DeliveryRepository>) -> Self {
        Self {
            delivery_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: PurgeUserDeliveriesRequest,
    ) -> Result<PurgeUserDeliveriesResponse, UseCaseError> {
        require_system(caller.kind())?;

        let user_id = request.user_id;
        let action = move |deleted: u64| {
            ActionPerformed::new(caller, "notification.user_purged", "user", user_id)
                .after(json!({ "deliveries": deleted }))
                .subject_ids([user_id])
        };
        let data = self
            .delivery_repository
            .purge_user(user_id, &request.inbox, &action)
            .await?;

        Ok(PurgeUserDeliveriesResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::application::repositories::fakes::FakeDeliveries;
    use crate::enterprise::entities::Delivery;
    use crate::enterprise::entities::delivery::tests::fields;

    fn request(user_id: Uuid) -> PurgeUserDeliveriesRequest {
        PurgeUserDeliveriesRequest {
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "notification.UserPurged",
            },
            user_id,
        }
    }

    #[tokio::test]
    async fn deletes_only_the_users_deliveries_and_records_the_count() {
        let repository = FakeDeliveries::new();
        let user_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        let event_id = Uuid::now_v7();
        repository.add(Delivery::new(fields(event_id, user_id, Channel::Email)).unwrap());
        repository.add(Delivery::new(fields(event_id, user_id, Channel::WhatsApp)).unwrap());
        repository.add(Delivery::new(fields(event_id, other, Channel::Email)).unwrap());
        let request = request(user_id);
        let inbox = request.inbox.clone();

        let response = PurgeUserDeliveriesUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert_eq!(response.data, Some(2));
        let state = repository.state();
        assert_eq!(state.deliveries.len(), 1);
        assert_eq!(state.deliveries[0].user_id(), other);
        assert_eq!(state.inbox, vec![inbox]);
        assert_eq!(state.actions.len(), 1);
        let action = &state.actions[0];
        assert_eq!(action.action, "notification.user_purged");
        assert_eq!(action.entity, "user");
        assert_eq!(action.entity_id, user_id);
        assert_eq!(action.after, Some(json!({ "deliveries": 2 })));
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, vec![user_id]);
    }

    #[tokio::test]
    async fn the_same_event_twice_deletes_once() {
        let repository = FakeDeliveries::new();
        let user_id = Uuid::now_v7();
        repository.add(Delivery::new(fields(Uuid::now_v7(), user_id, Channel::Email)).unwrap());
        let request = request(user_id);
        let again = PurgeUserDeliveriesRequest {
            inbox: request.inbox.clone(),
            user_id,
        };
        let usecase = PurgeUserDeliveriesUseCase::new(repository.clone());
        usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        let response = usecase.handle(&Caller::system(None), again).await.unwrap();

        assert_eq!(response.data, None);
        assert_eq!(repository.state().actions.len(), 1);
    }

    #[tokio::test]
    async fn a_user_without_deliveries_still_records_the_event() {
        let repository = FakeDeliveries::new();

        let response = PurgeUserDeliveriesUseCase::new(repository.clone())
            .handle(&Caller::system(None), request(Uuid::now_v7()))
            .await
            .unwrap();

        assert_eq!(response.data, Some(0));
        assert_eq!(repository.state().inbox.len(), 1);
        assert_eq!(
            repository.state().actions[0].after,
            Some(json!({ "deliveries": 0 }))
        );
    }

    #[tokio::test]
    async fn only_the_system_can_purge() {
        let repository = FakeDeliveries::new();

        let result = PurgeUserDeliveriesUseCase::new(repository.clone())
            .handle(
                &Caller::new(None, CallerKind::User(Uuid::now_v7())),
                request(Uuid::now_v7()),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        assert!(repository.state().inbox.is_empty());
    }
}
