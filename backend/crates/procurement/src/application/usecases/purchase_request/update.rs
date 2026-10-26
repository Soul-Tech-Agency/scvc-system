use chrono::NaiveDate;
use rust_decimal::Decimal;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change_action;
use crate::application::usecases::{
    Labels, Ports, Repositories, check_product, find_for_change, labels, today,
};
use crate::enterprise::entities::purchase_request::{PurchaseRequest, RequestChanges};

pub struct UpdatePurchaseRequestRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub requested_on: Option<NaiveDate>,
    pub item: Option<String>,
    pub product_id: Option<Option<Uuid>>,
    pub quantity: Option<Decimal>,
    pub unit: Option<String>,
    pub requested_by: Option<String>,
    pub notes: Option<Option<String>>,
    pub bought_on: Option<NaiveDate>,
    pub bought_by: Option<String>,
}

pub struct UpdatePurchaseRequestResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct UpdatePurchaseRequestUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdatePurchaseRequestUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePurchaseRequestRequest,
    ) -> Result<UpdatePurchaseRequestResponse, UseCaseError> {
        actor.require("purchase_request:update")?;

        let mut purchase_request =
            find_for_change(&self.repositories, actor, request.id, request.version).await?;
        let before = purchase_request.clone();
        let changed = purchase_request.update(
            RequestChanges {
                requested_on: request.requested_on,
                item: request.item,
                product_id: request.product_id,
                quantity: request.quantity,
                unit: request.unit,
                requested_by: request.requested_by,
                notes: request.notes,
                bought_on: request.bought_on,
                bought_by: request.bought_by,
            },
            today(),
        )?;
        if changed {
            if let Some(product_id) = purchase_request
                .product_id()
                .filter(|product_id| before.product_id() != Some(*product_id))
            {
                check_product(&self.ports, actor.company_id(), product_id).await?;
            }
            let action = change_action(actor, "update", &before, &purchase_request);
            self.repositories
                .requests
                .save(&purchase_request, &action, &[])
                .await?;
            purchase_request.saved();
        }

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(UpdatePurchaseRequestResponse {
            data: purchase_request,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{DomainError, RepositoryError};

    use super::*;
    use crate::application::usecases::fixtures::Kit;

    fn request(id: Uuid) -> UpdatePurchaseRequestRequest {
        UpdatePurchaseRequestRequest {
            id,
            version: None,
            requested_on: None,
            item: None,
            product_id: None,
            quantity: None,
            unit: None,
            requested_by: None,
            notes: None,
            bought_on: None,
            bought_by: None,
        }
    }

    fn usecase(kit: &Kit) -> UpdatePurchaseRequestUseCase {
        UpdatePurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn rule_code(result: Result<UpdatePurchaseRequestResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Err(other) => panic!("unexpected {other:?}"),
            Ok(_) => panic!("unexpected success"),
        }
    }

    #[tokio::test]
    async fn changes_the_quantity_while_no_store_is_chosen() {
        let kit = Kit::new();
        let (stored, _) = kit.quoted();

        let updated = usecase(&kit)
            .handle(
                &kit.member(&["purchase_request:update"]),
                UpdatePurchaseRequestRequest {
                    quantity: Some(Decimal::from(12)),
                    version: Some(stored.version()),
                    ..request(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.quantity().value(), Decimal::from(12));
        assert_eq!(updated.version(), stored.version() + 1);
        assert_eq!(kit.stored(stored.id()), updated);
        assert_eq!(
            kit.store.action_names(),
            ["procurement.purchase_request.update"]
        );
    }

    #[tokio::test]
    async fn a_chosen_request_refuses_a_quantity_change() {
        let kit = Kit::new();
        let (stored, _) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    quantity: Some(Decimal::from(12)),
                    ..request(stored.id())
                },
            )
            .await;

        assert_eq!(rule_code(result), "purchase_request_choice_made");
    }

    #[tokio::test]
    async fn a_bought_request_still_takes_who_asked_notes_and_the_purchase() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();

        let updated = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    requested_by: Some("Zé".to_string()),
                    notes: Some(Some("Urgente".to_string())),
                    bought_by: Some("Marco".to_string()),
                    ..request(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.requested_by(), "Zé");
        assert_eq!(updated.notes(), Some("Urgente"));
        assert_eq!(updated.bought().unwrap().bought_by(), "Marco");
        let action = &kit.store.actions()[0];
        assert!(
            action
                .personal_fields
                .contains(&"/bought/bought_by".to_string())
        );
        assert!(action.personal_fields.contains(&"/notes".to_string()));
    }

    #[tokio::test]
    async fn a_bought_request_refuses_an_item_change() {
        let kit = Kit::new();
        let (stored, _) = kit.bought();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    item: Some("Areia".to_string()),
                    ..request(stored.id())
                },
            )
            .await;

        assert_eq!(rule_code(result), "purchase_request_bought");
    }

    #[tokio::test]
    async fn the_purchase_fields_need_a_bought_request() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    bought_on: Some(today()),
                    ..request(stored.id())
                },
            )
            .await;

        assert_eq!(rule_code(result), "purchase_request_not_bought");
    }

    #[tokio::test]
    async fn a_canceled_request_refuses_changes() {
        let kit = Kit::new();
        let mut stored = kit.new_request(1, "Prego");
        stored
            .cancel(Some("Não precisa"), chrono::Utc::now())
            .unwrap();
        kit.seed(&stored);

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    notes: Some(Some("x".to_string())),
                    ..request(stored.id())
                },
            )
            .await;

        assert_eq!(rule_code(result), "purchase_request_canceled");
    }

    #[tokio::test]
    async fn an_update_that_changes_nothing_writes_nothing() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let response = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    item: Some(stored.item().to_string()),
                    ..request(stored.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, stored);
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn naming_a_grain_product_is_refused() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    product_id: Some(Some(kit.soybean)),
                    ..request(stored.id())
                },
            )
            .await;

        assert_eq!(rule_code(result), "product_is_grain");
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn null_clears_the_product() {
        let kit = Kit::new();
        let mut stored = kit.new_request(1, "Óleo");
        stored
            .update(
                RequestChanges {
                    product_id: Some(Some(kit.oil)),
                    ..RequestChanges::default()
                },
                today(),
            )
            .unwrap();
        kit.seed(&stored);

        let updated = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    product_id: Some(None),
                    ..request(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.product_id(), None);
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    notes: Some(Some("x".to_string())),
                    version: Some(stored.version() + 1),
                    ..request(stored.id())
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
    }

    #[tokio::test]
    async fn a_request_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let stored = other.waiting();
        kit.adopt(&other);

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    notes: Some(Some("x".to_string())),
                    ..request(stored.id())
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
        assert_eq!(kit.stored(stored.id()).notes(), None);
    }

    #[tokio::test]
    async fn needs_purchase_request_update() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let result = usecase(&kit)
            .handle(
                &kit.member(&["purchase_request:create"]),
                request(stored.id()),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("purchase_request:update"))
        ));
    }

    #[tokio::test]
    async fn a_quantity_that_takes_a_quote_total_out_of_cents_is_refused() {
        let kit = Kit::new();
        let mut stored = kit.new_request(1, "Trator");
        stored
            .add_quote(
                crate::enterprise::entities::quote::Quote::new(
                    Some("Loja A"),
                    9_999_999_999,
                    0,
                    chrono::Utc::now(),
                )
                .unwrap(),
            )
            .unwrap();
        kit.seed(&stored);

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    quantity: Some(Decimal::from(1_000_000_000)),
                    ..request(stored.id())
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "quantity",
                ..
            }))
        ));
        assert!(kit.store.actions().is_empty());
        assert_eq!(kit.stored(stored.id()).quantity(), stored.quantity());
    }

    #[tokio::test]
    async fn a_canceled_request_refuses_an_update_with_the_same_values() {
        let kit = Kit::new();
        let mut stored = kit.new_request(1, "Prego");
        stored
            .cancel(Some("Não precisa"), chrono::Utc::now())
            .unwrap();
        kit.seed(&stored);

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdatePurchaseRequestRequest {
                    item: Some("Prego".to_string()),
                    ..request(stored.id())
                },
            )
            .await;

        assert_eq!(rule_code(result), "purchase_request_canceled");
    }
}
