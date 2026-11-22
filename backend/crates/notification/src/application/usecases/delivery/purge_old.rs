use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::DeliveryRepository;
use crate::application::usecases::require_system;

const RETENTION_DAYS: i64 = 90;
const BATCH_SIZE: i64 = 1000;

pub struct PurgeOldDeliveriesRequest {
    pub now: DateTime<Utc>,
}

#[derive(Debug)]
pub struct PurgeOldDeliveriesResponse {
    pub deliveries: u64,
}

pub struct PurgeOldDeliveriesUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
}

impl PurgeOldDeliveriesUseCase {
    pub(crate) fn new(delivery_repository: Arc<dyn DeliveryRepository>) -> Self {
        Self {
            delivery_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: PurgeOldDeliveriesRequest,
    ) -> Result<PurgeOldDeliveriesResponse, UseCaseError> {
        require_system(caller.kind())?;

        let before = request.now - Duration::days(RETENTION_DAYS);
        let mut deliveries = 0;
        loop {
            let deleted = self
                .delivery_repository
                .purge_sent_before(before, BATCH_SIZE)
                .await?;
            if deleted == 0 {
                break;
            }
            deliveries += deleted;
        }
        let action = ActionPerformed::new(
            caller,
            "notification.delivery.purge_old",
            "delivery",
            Uuid::now_v7(),
        )
        .after(json!({ "deliveries": deliveries }));
        self.delivery_repository.record_action(&action).await?;

        Ok(PurgeOldDeliveriesResponse { deliveries })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::application::repositories::fakes::FakeDeliveries;
    use crate::enterprise::entities::delivery::tests::fields;
    use crate::enterprise::entities::{Delivery, DeliveryFields};

    fn sent_days_ago(days: i64, now: DateTime<Utc>) -> Delivery {
        Delivery::new(DeliveryFields {
            sent_at: now - Duration::days(days),
            ..fields(Uuid::now_v7(), Uuid::now_v7(), Channel::Email)
        })
        .unwrap()
    }

    #[tokio::test]
    async fn deletes_the_deliveries_sent_more_than_ninety_days_ago_in_batches() {
        let repository = FakeDeliveries::new();
        let now = Utc::now();
        for _ in 0..1001 {
            repository.add(sent_days_ago(91, now));
        }
        let recent = sent_days_ago(89, now);
        repository.add(recent.clone());

        let response = PurgeOldDeliveriesUseCase::new(repository.clone())
            .handle(&Caller::system(None), PurgeOldDeliveriesRequest { now })
            .await
            .unwrap();

        assert_eq!(response.deliveries, 1001);
        let state = repository.state();
        assert_eq!(state.deliveries.len(), 1);
        assert_eq!(state.deliveries[0].id(), recent.id());
    }

    #[tokio::test]
    async fn records_one_action_per_run_with_only_the_count() {
        let repository = FakeDeliveries::new();
        let now = Utc::now();
        let old = sent_days_ago(120, now);
        repository.add(old.clone());
        let usecase = PurgeOldDeliveriesUseCase::new(repository.clone());

        usecase
            .handle(&Caller::system(None), PurgeOldDeliveriesRequest { now })
            .await
            .unwrap();
        let again = usecase
            .handle(&Caller::system(None), PurgeOldDeliveriesRequest { now })
            .await
            .unwrap();

        assert_eq!(again.deliveries, 0);
        let state = repository.state();
        assert_eq!(state.actions.len(), 2);
        let action = &state.actions[0];
        assert_eq!(action.action, "notification.delivery.purge_old");
        assert_eq!(action.entity, "delivery");
        assert_eq!(action.actor, CallerKind::System);
        assert_eq!(action.company_id, None);
        assert_eq!(action.after, Some(json!({ "deliveries": 1 })));
        assert!(action.personal_fields.is_empty());
        assert!(action.subject_ids.is_empty());
        assert!(
            !action
                .after
                .as_ref()
                .unwrap()
                .to_string()
                .contains("ana@example.com")
        );
        assert_eq!(state.actions[1].after, Some(json!({ "deliveries": 0 })));
    }

    #[tokio::test]
    async fn only_the_system_can_purge() {
        let repository = FakeDeliveries::new();
        repository.add(sent_days_ago(91, Utc::now()));

        let result = PurgeOldDeliveriesUseCase::new(repository.clone())
            .handle(
                &Caller::new(None, CallerKind::User(Uuid::now_v7())),
                PurgeOldDeliveriesRequest { now: Utc::now() },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        assert_eq!(repository.state().deliveries.len(), 1);
    }
}
