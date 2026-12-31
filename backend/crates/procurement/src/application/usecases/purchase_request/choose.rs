use chrono::Utc;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change_action;
use crate::application::usecases::{
    Labels, Ports, Repositories, find_for_purchase, labels, quote_known,
};
use crate::enterprise::entities::purchase_request::{PurchaseRequest, Selection};

pub struct ChoosePurchaseRequestRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub quote_id: Option<Uuid>,
    pub store_name: Option<String>,
    pub amount: Option<i64>,
    pub reason: Option<String>,
}

pub struct ChoosePurchaseRequestResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct ChoosePurchaseRequestUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ChoosePurchaseRequestUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChoosePurchaseRequestRequest,
    ) -> Result<ChoosePurchaseRequestResponse, UseCaseError> {
        actor.require("quote:update")?;
        request
            .amount
            .map(|amount| capped_money("amount", amount))
            .transpose()?;

        let mut purchase_request =
            find_for_purchase(&self.repositories, actor, request.id, request.version).await?;
        let settings = self.repositories.settings.get(actor.company_id()).await?;
        let selection = Selection {
            quote_id: request.quote_id,
            store_name: request.store_name,
            amount: request.amount,
            reason: request.reason,
        };
        let approval_required =
            settings.needs_approval(purchase_request.amount_to_approve(&selection));
        purchase_request.check_choose(approval_required)?;
        quote_known(&purchase_request, request.quote_id)?;
        let before = purchase_request.clone();
        purchase_request.choose(&selection, approval_required, actor.user_id(), Utc::now())?;
        let action = change_action(actor, "choose", &before, &purchase_request);
        self.repositories
            .requests
            .save(&purchase_request, &action)
            .await?;
        purchase_request.saved();

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(ChoosePurchaseRequestResponse {
            data: purchase_request,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

    fn usecase(kit: &Kit) -> ChoosePurchaseRequestUseCase {
        ChoosePurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn quote(id: Uuid, quote_id: Uuid, reason: Option<&str>) -> ChoosePurchaseRequestRequest {
        ChoosePurchaseRequestRequest {
            id,
            version: None,
            quote_id: Some(quote_id),
            store_name: None,
            amount: None,
            reason: reason.map(str::to_string),
        }
    }

    fn typed(id: Uuid) -> ChoosePurchaseRequestRequest {
        ChoosePurchaseRequestRequest {
            id,
            version: None,
            quote_id: None,
            store_name: Some("Agropecuária São José".to_string()),
            amount: Some(38_000),
            reason: None,
        }
    }

    fn rule_code(result: Result<ChoosePurchaseRequestResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Err(other) => panic!("unexpected {other:?}"),
            Ok(_) => panic!("unexpected success"),
        }
    }

    #[tokio::test]
    async fn choosing_sends_the_request_to_approval() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, [_, _, c]) = kit.quoted();
        let ana = Uuid::now_v7();

        let chosen = usecase(&kit)
            .handle(
                &kit.user(ana, &["quote:update"]),
                quote(stored.id(), c, Some("Entrega no mesmo dia")),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(chosen.status(), PurchaseRequestStatus::AwaitingApproval);
        assert_eq!(chosen.choice().unwrap().chosen_by(), Some(ana));
        assert_eq!(kit.stored(stored.id()).status(), chosen.status());
        assert_eq!(
            kit.store.action_names(),
            ["procurement.purchase_request.choose"]
        );
    }

    #[tokio::test]
    async fn without_quotes_the_store_and_the_value_typed_are_chosen() {
        let kit = Kit::new();
        kit.require_approval();
        let stored = kit.waiting();

        let chosen = usecase(&kit)
            .handle(&kit.member(&["quote:update"]), typed(stored.id()))
            .await
            .unwrap()
            .data;

        assert_eq!(chosen.choice().unwrap().quote_id(), None);
        assert_eq!(chosen.choice().unwrap().amount(), 38_000);
    }

    #[tokio::test]
    async fn needs_the_company_to_require_approval() {
        let kit = Kit::new();
        let (stored, [_, b, _]) = kit.quoted();

        let result = usecase(&kit)
            .handle(&kit.owner(), quote(stored.id(), b, None))
            .await;

        assert_eq!(rule_code(result), "approval_not_required");
    }

    #[tokio::test]
    async fn only_a_purchase_from_the_amount_on_goes_to_approval() {
        let kit = Kit::new();
        kit.require_approval_from(43_000);
        let (stored, [a, b, _]) = kit.quoted();
        let waiting = kit.new_request(30, "Areia");
        kit.seed(&waiting);

        let below = usecase(&kit)
            .handle(&kit.owner(), quote(stored.id(), b, None))
            .await;
        let typed_below = usecase(&kit)
            .handle(&kit.owner(), typed(waiting.id()))
            .await;
        let at = usecase(&kit)
            .handle(&kit.owner(), quote(stored.id(), a, Some("Entrega")))
            .await
            .unwrap()
            .data;
        let typed_at = usecase(&kit)
            .handle(
                &kit.owner(),
                ChoosePurchaseRequestRequest {
                    amount: Some(43_000),
                    ..typed(waiting.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(rule_code(below), "approval_not_required");
        assert_eq!(rule_code(typed_below), "approval_not_required");
        assert_eq!(at.choice().unwrap().amount(), 43_000);
        assert_eq!(at.status(), PurchaseRequestStatus::AwaitingApproval);
        assert_eq!(typed_at.status(), PurchaseRequestStatus::AwaitingApproval);
    }

    #[tokio::test]
    async fn a_quote_not_of_the_request_is_not_found() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, _) = kit.quoted();
        let waiting = kit.new_request(30, "Areia");
        kit.seed(&waiting);

        let other_quote = usecase(&kit)
            .handle(&kit.owner(), quote(stored.id(), Uuid::now_v7(), None))
            .await;
        let without_quotes = usecase(&kit)
            .handle(&kit.owner(), quote(waiting.id(), Uuid::now_v7(), None))
            .await;

        assert!(matches!(other_quote, Err(UseCaseError::NotFound("quote"))));
        assert!(matches!(
            without_quotes,
            Err(UseCaseError::NotFound("quote"))
        ));
    }

    #[tokio::test]
    async fn with_quotes_a_typed_store_is_invalid() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, _) = kit.quoted();

        let result = usecase(&kit).handle(&kit.owner(), typed(stored.id())).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "quote_id",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn needs_quote_update() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, [_, b, _]) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.member(&["purchase_request:update", "quote:create"]),
                quote(stored.id(), b, None),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("quote:update"))
        ));
    }

    #[tokio::test]
    async fn a_request_of_another_company_is_not_found() {
        let kit = Kit::new();
        kit.require_approval();
        let other = Kit::new();
        let (foreign, [_, b, _]) = other.quoted();
        kit.adopt(&other);

        let result = usecase(&kit)
            .handle(&kit.owner(), quote(foreign.id(), b, None))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
        assert_eq!(
            kit.stored(foreign.id()).status(),
            PurchaseRequestStatus::Quoting
        );
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, [_, b, _]) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                ChoosePurchaseRequestRequest {
                    version: Some(stored.version() + 1),
                    ..quote(stored.id(), b, None)
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert_eq!(
            kit.stored(stored.id()).status(),
            PurchaseRequestStatus::Quoting
        );
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_store_already_chosen_is_not_chosen_again() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, [_, b, _]) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(&kit.owner(), quote(stored.id(), b, None))
            .await;

        assert_eq!(rule_code(result), "purchase_request_choice_made");
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_dearer_quote_needs_a_reason_and_a_single_quote_does_not() {
        let kit = Kit::new();
        kit.require_approval();
        let (dearer, [_, _, c]) = kit.quoted();
        let mut single = kit.new_request(20, "Areia");
        let only =
            crate::enterprise::entities::quote::Quote::new(Some("Loja A"), 500, 0, Utc::now())
                .unwrap();
        let only_id = only.id();
        single.add_quote(only).unwrap();
        kit.seed(&single);

        let without = usecase(&kit)
            .handle(&kit.owner(), quote(dearer.id(), c, None))
            .await;
        let alone = usecase(&kit)
            .handle(&kit.owner(), quote(single.id(), only_id, None))
            .await
            .unwrap()
            .data;

        assert!(matches!(
            without,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
        assert_eq!(alone.status(), PurchaseRequestStatus::AwaitingApproval);
        assert_eq!(alone.choice().unwrap().reason(), None);
    }

    #[tokio::test]
    async fn a_typed_store_needs_its_name_and_a_value_above_zero() {
        let kit = Kit::new();
        kit.require_approval();
        let stored = kit.waiting();

        let no_store = usecase(&kit)
            .handle(
                &kit.owner(),
                ChoosePurchaseRequestRequest {
                    store_name: None,
                    ..typed(stored.id())
                },
            )
            .await;
        let no_amount = usecase(&kit)
            .handle(
                &kit.owner(),
                ChoosePurchaseRequestRequest {
                    amount: Some(0),
                    ..typed(stored.id())
                },
            )
            .await;

        assert!(matches!(
            no_store,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "store_name",
                ..
            }))
        ));
        assert!(matches!(
            no_amount,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "amount",
                ..
            }))
        ));
        assert_eq!(
            kit.stored(stored.id()).status(),
            PurchaseRequestStatus::Waiting
        );
    }

    #[tokio::test]
    async fn a_store_typed_beside_a_quote_is_ignored_and_the_quote_is_copied() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, [_, b, _]) = kit.quoted();

        let chosen = usecase(&kit)
            .handle(
                &kit.owner(),
                ChoosePurchaseRequestRequest {
                    store_name: Some("Loja Z".to_string()),
                    amount: Some(1),
                    ..quote(stored.id(), b, None)
                },
            )
            .await
            .unwrap()
            .data;

        let choice = chosen.choice().unwrap();
        assert_eq!(choice.store_name(), "Loja B");
        assert_eq!(choice.amount(), 41_000);
        assert_eq!(choice.quote_id(), Some(b));
    }

    #[tokio::test]
    async fn the_choice_is_audited_with_its_before_and_after() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, [_, _, c]) = kit.quoted();

        usecase(&kit)
            .handle(
                &kit.owner(),
                quote(stored.id(), c, Some("Entrega no mesmo dia")),
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "procurement.purchase_request.choose");
        assert_eq!(action.entity, "purchase_request");
        assert_eq!(action.entity_id, stored.id());
        assert_eq!(action.before.as_ref().unwrap()["status"], "quoting");
        assert_eq!(action.before.as_ref().unwrap()["choice"], Value::Null);
        assert_eq!(
            action.after.as_ref().unwrap()["status"],
            "awaiting_approval"
        );
        assert_eq!(
            action.after.as_ref().unwrap()["choice"]["store_name"],
            "Loja C"
        );
        assert_eq!(action.after.as_ref().unwrap()["choice"]["amount"], 44_500);
        assert!(
            action
                .personal_fields
                .contains(&"/choice/reason".to_string())
        );
        assert!(
            action
                .personal_fields
                .contains(&"/choice/store_name".to_string())
        );
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn a_caller_without_a_user_chooses() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, [_, b, _]) = kit.quoted();

        let chosen = usecase(&kit)
            .handle(
                &kit.integration(&["quote:update"]),
                quote(stored.id(), b, None),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(chosen.status(), PurchaseRequestStatus::AwaitingApproval);
        assert_eq!(chosen.choice().unwrap().chosen_by(), None);
    }
}
