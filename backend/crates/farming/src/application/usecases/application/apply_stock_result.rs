use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::stock_state;
use crate::application::repositories::traits::application_repository::ApplicationRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::application::PostedItem;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StockResult {
    Posted(Vec<PostedItem>),
    Rejected {
        code: String,
        product_id: Option<Uuid>,
    },
    Reversed,
    ReversalRejected {
        code: String,
    },
}

pub struct ApplyApplicationStockResultRequest {
    pub application_id: Uuid,
    pub result: StockResult,
    pub inbox: InboxEntry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    Changed,
    Ignored,
    Duplicate,
}

pub struct ApplyApplicationStockResultResponse {
    pub data: Applied,
}

pub struct ApplyApplicationStockResultUseCase {
    applications: Arc<dyn ApplicationRepository>,
}

impl ApplyApplicationStockResultUseCase {
    pub fn new(applications: Arc<dyn ApplicationRepository>) -> Self {
        Self { applications }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ApplyApplicationStockResultRequest,
    ) -> Result<ApplyApplicationStockResultResponse, UseCaseError> {
        require_system(actor)?;

        let found = self
            .applications
            .find(actor.company_id(), request.application_id)
            .await?;
        let changed = found.and_then(|before| {
            let mut application = before.clone();
            let changed = match &request.result {
                StockResult::Posted(items) => application.posted(items),
                StockResult::Rejected { code, product_id } => {
                    application.rejected(code, *product_id)
                }
                StockResult::Reversed => application.reversed(),
                StockResult::ReversalRejected { code } => application.reversal_rejected(code),
            };
            changed.then_some((before, application))
        });

        let data = match changed {
            Some((before, application)) => {
                let action = ActionPerformed::new(
                    actor,
                    "farming.application.apply_stock_result",
                    "application",
                    application.id(),
                )
                .before(stock_state(&before))
                .after(stock_state(&application));
                if self
                    .applications
                    .apply(&application, &action, &request.inbox)
                    .await?
                {
                    Applied::Changed
                } else {
                    Applied::Duplicate
                }
            }
            None => {
                if self.applications.record_inbox(&request.inbox).await? {
                    Applied::Ignored
                } else {
                    Applied::Duplicate
                }
            }
        };
        Ok(ApplyApplicationStockResultResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::FieldApplicationReversalRequested;

    use super::*;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::fakes::stock_directory::FakeStockDirectory;
    use crate::application::usecases::application::cancel::{
        CancelApplicationRequest, CancelApplicationUseCase,
    };
    use crate::application::usecases::application::{ApplicationDeps, application_action};
    use crate::application::usecases::fixtures::{World, inbox, system};
    use crate::enterprise::entities::application::{Application, NewApplication, NewItem};
    use crate::enterprise::value_objects::area_unit::AreaUnit;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    async fn requested(world: &World) -> Application {
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let application = Application::new(NewApplication {
            planting: &planting,
            field: &field,
            today: "2025-11-20".parse().unwrap(),
            started_on: "2025-11-10".parse().unwrap(),
            ended_on: None,
            applied_area_m2: None,
            area_per_pump_m2: None,
            operation: None,
            machine: None,
            notes: None,
            items: &[NewItem {
                product_id: Uuid::now_v7(),
                dose_per_area: 1,
                dose_area_unit: AreaUnit::Hectare,
                quantity: 1,
            }],
        })
        .unwrap();
        let action = application_action(&world.owner(), "register", None, &application);
        world
            .store
            .register(&application, &action, &[], None)
            .await
            .unwrap();
        application
    }

    fn usecase(world: &World) -> ApplyApplicationStockResultUseCase {
        ApplyApplicationStockResultUseCase::new(world.store.clone())
    }

    fn request(
        application: &Application,
        result: StockResult,
    ) -> ApplyApplicationStockResultRequest {
        ApplyApplicationStockResultRequest {
            application_id: application.id(),
            result,
            inbox: inbox("farming.FieldApplicationStockRejected"),
        }
    }

    #[tokio::test]
    async fn an_answer_the_application_isnt_waiting_for_only_records_the_inbox() {
        let world = World::new();
        let application = requested(&world).await;
        let usecase = usecase(&world);

        let ignored = usecase
            .handle(
                &system(world.company_id),
                request(&application, StockResult::Reversed),
            )
            .await
            .unwrap();
        let rejected = request(
            &application,
            StockResult::Rejected {
                code: "invalid".to_string(),
                product_id: None,
            },
        );
        let entry = rejected.inbox;
        let changed = usecase
            .handle(&system(world.company_id), rejected)
            .await
            .unwrap();
        let again = usecase
            .handle(
                &system(world.company_id),
                ApplyApplicationStockResultRequest {
                    inbox: entry,
                    ..request(
                        &application,
                        StockResult::Rejected {
                            code: "invalid".to_string(),
                            product_id: None,
                        },
                    )
                },
            )
            .await
            .unwrap();

        assert_eq!(ignored.data, Applied::Ignored);
        assert_eq!(changed.data, Applied::Changed);
        assert_eq!(again.data, Applied::Duplicate);
        let stored = world.store.application(application.id()).unwrap();
        assert_eq!(stored.stock_status(), StockStatus::Rejected);
        let actions = world.store.actions();
        let last = actions.last().unwrap();
        assert_eq!(last.action, "farming.application.apply_stock_result");
        assert!(last.personal_fields.is_empty());
        assert!(last.after.as_ref().unwrap().get("notes").is_none());
    }

    #[tokio::test]
    async fn only_the_system_applies_and_another_companys_application_is_ignored() {
        let world = World::new();
        let application = requested(&world).await;

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), request(&application, StockResult::Reversed))
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        let other = usecase(&world)
            .handle(
                &system(Uuid::now_v7()),
                request(
                    &application,
                    StockResult::Rejected {
                        code: "invalid".to_string(),
                        product_id: None,
                    },
                ),
            )
            .await
            .unwrap();
        assert_eq!(other.data, Applied::Ignored);
        assert_eq!(
            world
                .store
                .application(application.id())
                .unwrap()
                .stock_status(),
            StockStatus::Requested
        );
    }

    #[tokio::test]
    async fn a_posting_that_does_not_match_the_items_is_ignored_and_recorded() {
        let world = World::new();
        let application = requested(&world).await;
        let usecase = usecase(&world);
        let mismatched = request(
            &application,
            StockResult::Posted(vec![PostedItem {
                product_id: Uuid::now_v7(),
                movement_id: Uuid::now_v7(),
                cost: 50_000,
            }]),
        );
        let entry = mismatched.inbox;

        let ignored = usecase
            .handle(&system(world.company_id), mismatched)
            .await
            .unwrap();
        let again = usecase
            .handle(
                &system(world.company_id),
                ApplyApplicationStockResultRequest {
                    inbox: entry,
                    ..request(&application, StockResult::Posted(Vec::new()))
                },
            )
            .await
            .unwrap();

        assert_eq!(ignored.data, Applied::Ignored);
        assert_eq!(again.data, Applied::Duplicate);
        let stored = world.store.application(application.id()).unwrap();
        assert_eq!(stored.stock_status(), StockStatus::Requested);
        assert_eq!(stored.items()[0].movement_id(), None);
    }

    #[tokio::test]
    async fn canceling_a_posted_application_asks_the_stock_to_reverse_it() {
        let world = World::new();
        let application = requested(&world).await;
        let posted = application
            .items()
            .iter()
            .map(|item| PostedItem {
                product_id: item.product_id(),
                movement_id: Uuid::now_v7(),
                cost: 50_000,
            })
            .collect();
        usecase(&world)
            .handle(
                &system(world.company_id),
                request(&application, StockResult::Posted(posted)),
            )
            .await
            .unwrap();
        let deps = ApplicationDeps {
            properties: world.store.clone(),
            fields: world.store.clone(),
            plantings: world.store.clone(),
            machines: world.store.clone(),
            applications: world.store.clone(),
            harvests: world.harvests.clone(),
            products: std::sync::Arc::new(FakeProductCatalog::default()),
            stock: std::sync::Arc::new(FakeStockDirectory::default()),
        };

        let canceled = CancelApplicationUseCase::new(deps)
            .handle(
                &world.member(&["field_application:delete"]),
                CancelApplicationRequest {
                    id: application.id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(
            canceled.data.application.stock_status(),
            StockStatus::ReversalRequested
        );
        let events = world.store.events();
        let asked: FieldApplicationReversalRequested = events.last().unwrap().decode().unwrap();
        assert_eq!(asked.application_id, application.id());
        assert_eq!(asked.company_id, world.company_id);
    }
}
