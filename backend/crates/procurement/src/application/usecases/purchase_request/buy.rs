use chrono::{NaiveDate, Utc};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change_action;
use crate::application::usecases::{
    Labels, Ports, Repositories, find_for_purchase, labels, quote_known,
};
use crate::enterprise::entities::purchase_request::{Purchase, PurchaseRequest, Selection};
use crate::enterprise::value_objects::calendar::date_of;

pub struct BuyPurchaseRequestRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub quote_id: Option<Uuid>,
    pub store_name: Option<String>,
    pub amount: Option<i64>,
    pub reason: Option<String>,
    pub bought_on: Option<NaiveDate>,
    pub bought_by: Option<String>,
}

pub struct BuyPurchaseRequestResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct BuyPurchaseRequestUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl BuyPurchaseRequestUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: BuyPurchaseRequestRequest,
    ) -> Result<BuyPurchaseRequestResponse, UseCaseError> {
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
        purchase_request.check_buy(approval_required)?;
        if !purchase_request.buys_approved_choice() {
            quote_known(&purchase_request, request.quote_id)?;
        }
        let before = purchase_request.clone();
        let now = Utc::now();
        purchase_request.buy(
            &Purchase {
                selection,
                bought_on: request.bought_on,
                bought_by: request.bought_by,
            },
            approval_required,
            actor.user_id(),
            date_of(now),
            now,
        )?;
        let action = change_action(actor, "buy", &before, &purchase_request);
        self.repositories
            .requests
            .save(&purchase_request, &action, &[])
            .await?;
        purchase_request.saved();

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(BuyPurchaseRequestResponse {
            data: purchase_request,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::today;
    use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

    fn usecase(kit: &Kit) -> BuyPurchaseRequestUseCase {
        BuyPurchaseRequestUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn buy(id: Uuid) -> BuyPurchaseRequestRequest {
        BuyPurchaseRequestRequest {
            id,
            version: None,
            quote_id: None,
            store_name: None,
            amount: None,
            reason: None,
            bought_on: None,
            bought_by: Some("Marcelino".to_string()),
        }
    }

    fn rule_code(result: Result<BuyPurchaseRequestResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Err(other) => panic!("unexpected {other:?}"),
            Ok(_) => panic!("unexpected success"),
        }
    }

    #[tokio::test]
    async fn buying_the_cheapest_quote_marks_the_request_bought() {
        let kit = Kit::new();
        let (stored, [_, b, _]) = kit.quoted();
        let buyer = Uuid::now_v7();

        let bought = usecase(&kit)
            .handle(
                &kit.user(buyer, &["quote:update"]),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    ..buy(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(bought.status(), PurchaseRequestStatus::Bought);
        assert_eq!(bought.choice().unwrap().store_name(), "Loja B");
        assert_eq!(bought.choice().unwrap().amount(), 41_000);
        assert_eq!(bought.choice().unwrap().chosen_by(), Some(buyer));
        assert_eq!(bought.bought().unwrap().bought_on(), today());
        assert!(bought.pending_expense());
        assert_eq!(
            kit.store.action_names(),
            ["procurement.purchase_request.buy"]
        );
    }

    #[tokio::test]
    async fn buying_a_dearer_quote_needs_a_reason() {
        let kit = Kit::new();
        let (stored, [_, _, c]) = kit.quoted();

        let without = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(c),
                    ..buy(stored.id())
                },
            )
            .await;
        let with = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(c),
                    reason: Some("Entrega no mesmo dia".to_string()),
                    ..buy(stored.id())
                },
            )
            .await;

        assert!(matches!(
            without,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
        assert!(with.is_ok());
    }

    #[tokio::test]
    async fn buying_without_quotes_takes_the_store_and_value() {
        let kit = Kit::new();
        let stored = kit.waiting();

        let bought = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    store_name: Some("Agropecuária São José".to_string()),
                    amount: Some(38_000),
                    ..buy(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(bought.choice().unwrap().quote_id(), None);
        assert_eq!(bought.choice_is_lowest(), None);
        let action = &kit.store.actions()[0];
        assert!(
            action
                .personal_fields
                .contains(&"/choice/store_name".to_string())
        );
    }

    #[tokio::test]
    async fn buying_while_approval_is_required_is_refused() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, [_, b, _]) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    ..buy(stored.id())
                },
            )
            .await;

        assert_eq!(rule_code(result), "approval_required");
    }

    #[tokio::test]
    async fn a_purchase_below_the_amount_is_bought_without_approval() {
        let kit = Kit::new();
        kit.require_approval_from(43_000);
        let (stored, [a, b, _]) = kit.quoted();
        let typed = kit.waiting();
        let of_quote = |quote_id| BuyPurchaseRequestRequest {
            quote_id: Some(quote_id),
            reason: Some("Entrega".to_string()),
            ..buy(stored.id())
        };
        let of_value = |amount| BuyPurchaseRequestRequest {
            store_name: Some("Agropecuária São José".to_string()),
            amount: Some(amount),
            ..buy(typed.id())
        };

        let at = usecase(&kit).handle(&kit.owner(), of_quote(a)).await;
        let typed_at = usecase(&kit).handle(&kit.owner(), of_value(43_000)).await;
        let below = usecase(&kit)
            .handle(&kit.owner(), of_quote(b))
            .await
            .unwrap()
            .data;
        let typed_below = usecase(&kit)
            .handle(&kit.owner(), of_value(42_999))
            .await
            .unwrap()
            .data;

        assert_eq!(rule_code(at), "approval_required");
        assert_eq!(rule_code(typed_at), "approval_required");
        assert_eq!(below.status(), PurchaseRequestStatus::Bought);
        assert_eq!(typed_below.status(), PurchaseRequestStatus::Bought);
    }

    #[tokio::test]
    async fn an_amount_typed_beside_the_quotes_does_not_avoid_the_approval() {
        let kit = Kit::new();
        kit.require_approval_from(43_000);
        let (stored, [a, _, _]) = kit.quoted();

        let beside_a_quote = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(a),
                    amount: Some(1),
                    reason: Some("Entrega".to_string()),
                    ..buy(stored.id())
                },
            )
            .await;
        let without_the_quote = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    store_name: Some("Loja Z".to_string()),
                    amount: Some(1),
                    ..buy(stored.id())
                },
            )
            .await;

        assert_eq!(rule_code(beside_a_quote), "approval_required");
        assert_eq!(rule_code(without_the_quote), "approval_required");
    }

    #[tokio::test]
    async fn a_request_awaiting_approval_is_not_bought() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, [_, _, c]) = kit.awaiting(None);

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(c),
                    ..buy(stored.id())
                },
            )
            .await;

        assert_eq!(rule_code(result), "purchase_request_awaiting_approval");
    }

    #[tokio::test]
    async fn an_approved_request_is_bought_only_from_the_approved_store() {
        let kit = Kit::new();
        kit.require_approval();
        let (mut stored, [_, b, c]) = kit.quoted_request();
        stored
            .choose(
                &crate::application::usecases::fixtures::pick(c, Some("Entrega no mesmo dia")),
                true,
                None,
                Utc::now(),
            )
            .unwrap();
        stored.approve(None, kit.owner_id, Utc::now()).unwrap();
        kit.seed(&stored);

        let other = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    ..buy(stored.id())
                },
            )
            .await;
        let approved = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(c),
                    ..buy(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(rule_code(other), "choice_not_approved");
        assert_eq!(approved.status(), PurchaseRequestStatus::Bought);
        assert_eq!(approved.choice().unwrap().store_name(), "Loja C");
    }

    #[tokio::test]
    async fn a_quote_not_of_the_request_is_not_found() {
        let kit = Kit::new();
        let (stored, _) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(Uuid::now_v7()),
                    ..buy(stored.id())
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("quote"))));
    }

    #[tokio::test]
    async fn needs_quote_update() {
        let kit = Kit::new();
        let (stored, [_, b, _]) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.member(&["purchase_request:create", "purchase_request:read"]),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    ..buy(stored.id())
                },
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
        let other = Kit::new();
        let (foreign, [_, b, _]) = other.quoted();
        kit.adopt(&other);

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    ..buy(foreign.id())
                },
            )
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
        let (stored, [_, b, _]) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    version: Some(stored.version() + 1),
                    quote_id: Some(b),
                    ..buy(stored.id())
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
    async fn a_bought_request_is_not_bought_again() {
        let kit = Kit::new();
        let (stored, [_, b, _]) = kit.bought();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    ..buy(stored.id())
                },
            )
            .await;

        assert_eq!(rule_code(result), "purchase_request_bought");
    }

    #[tokio::test]
    async fn a_canceled_request_is_not_bought() {
        let kit = Kit::new();
        let (mut stored, [_, b, _]) = kit.quoted_request();
        stored.cancel(Some("Não precisa mais"), Utc::now()).unwrap();
        kit.seed(&stored);

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    ..buy(stored.id())
                },
            )
            .await;

        assert_eq!(rule_code(result), "purchase_request_canceled");
    }

    #[tokio::test]
    async fn the_date_cannot_be_in_the_future_and_who_bought_is_required() {
        let kit = Kit::new();
        let (stored, [_, b, _]) = kit.quoted();

        let tomorrow = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    bought_on: Some(today() + chrono::Duration::days(1)),
                    ..buy(stored.id())
                },
            )
            .await;
        let nobody = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    bought_by: Some("  ".to_string()),
                    ..buy(stored.id())
                },
            )
            .await;

        assert!(matches!(
            tomorrow,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "bought_on",
                ..
            }))
        ));
        assert!(matches!(
            nobody,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "bought_by",
                ..
            }))
        ));
        assert_eq!(
            kit.stored(stored.id()).status(),
            PurchaseRequestStatus::Quoting
        );
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn the_purchase_is_audited_and_publishes_no_event() {
        let kit = Kit::new();
        let (stored, [_, b, _]) = kit.quoted();

        usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    ..buy(stored.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "procurement.purchase_request.buy");
        assert_eq!(action.entity_id, stored.id());
        let before = action.before.as_ref().unwrap();
        let after = action.after.as_ref().unwrap();
        assert_eq!(before["status"], "quoting");
        assert!(before["bought"].is_null());
        assert_eq!(after["status"], "bought");
        assert_eq!(after["bought"]["bought_by"], "Marcelino");
        assert_eq!(after["choice"]["amount"], 41_000);
        assert!(
            action
                .personal_fields
                .contains(&"/bought/bought_by".to_string())
        );
        assert!(action.subject_ids.is_empty());
        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn an_approved_purchase_without_quotes_is_bought_only_with_the_approved_store_and_value()
    {
        let kit = Kit::new();
        kit.require_approval();
        let mut stored = kit.new_request(13, "Areia");
        stored
            .choose(
                &crate::enterprise::entities::purchase_request::Selection {
                    store_name: Some("Agropecuária São José".to_string()),
                    amount: Some(38_000),
                    ..Default::default()
                },
                true,
                None,
                Utc::now(),
            )
            .unwrap();
        stored.approve(None, kit.owner_id, Utc::now()).unwrap();
        kit.seed(&stored);

        let other_store = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    store_name: Some("Casa do Construtor".to_string()),
                    amount: Some(38_000),
                    ..buy(stored.id())
                },
            )
            .await;
        let other_value = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    store_name: Some("Agropecuária São José".to_string()),
                    amount: Some(30_000),
                    ..buy(stored.id())
                },
            )
            .await;
        let approved = usecase(&kit)
            .handle(&kit.owner(), buy(stored.id()))
            .await
            .unwrap()
            .data;

        assert_eq!(rule_code(other_store), "choice_not_approved");
        assert_eq!(rule_code(other_value), "choice_not_approved");
        assert_eq!(approved.status(), PurchaseRequestStatus::Bought);
        assert_eq!(
            approved.choice().unwrap().store_name(),
            "Agropecuária São José"
        );
        assert_eq!(approved.choice().unwrap().amount(), 38_000);
        assert_eq!(approved.choice().unwrap().quote_id(), None);
    }

    #[tokio::test]
    async fn buying_a_rejected_request_after_approval_is_turned_off_clears_the_old_rejection() {
        let kit = Kit::new();
        let (mut stored, [_, b, c]) = kit.quoted_request();
        stored
            .choose(
                &crate::application::usecases::fixtures::pick(c, Some("Entrega no mesmo dia")),
                true,
                None,
                Utc::now(),
            )
            .unwrap();
        stored
            .reject(Some("Compre na Loja B"), kit.owner_id, Utc::now())
            .unwrap();
        kit.seed(&stored);

        let bought = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    ..buy(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(bought.status(), PurchaseRequestStatus::Bought);
        assert!(bought.approval().is_none());
        assert_eq!(bought.choice().unwrap().store_name(), "Loja B");
    }

    #[tokio::test]
    async fn a_store_typed_beside_a_quote_is_ignored_and_the_quote_is_copied() {
        let kit = Kit::new();
        let (stored, [_, b, _]) = kit.quoted();

        let bought = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(b),
                    store_name: Some("Loja Z".to_string()),
                    amount: Some(1),
                    ..buy(stored.id())
                },
            )
            .await
            .unwrap()
            .data;

        let choice = bought.choice().unwrap();
        assert_eq!(choice.store_name(), "Loja B");
        assert_eq!(choice.amount(), 41_000);
        assert_eq!(choice.quote_id(), Some(b));
    }

    #[tokio::test]
    async fn a_store_that_was_not_quoted_is_invalid_on_quote_id() {
        let kit = Kit::new();
        let (stored, _) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    store_name: Some("Loja Z".to_string()),
                    amount: Some(30_000),
                    ..buy(stored.id())
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "quote_id",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_only_quote_is_bought_without_a_reason_and_without_quotes_nothing_is_the_lowest() {
        let kit = Kit::new();
        let mut single = kit.new_request(20, "Areia");
        let only =
            crate::enterprise::entities::quote::Quote::new(Some("Loja A"), 500, 0, Utc::now())
                .unwrap();
        let only_id = only.id();
        single.add_quote(only).unwrap();
        kit.seed(&single);
        let typed = kit.waiting();

        let alone = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    quote_id: Some(only_id),
                    ..buy(single.id())
                },
            )
            .await
            .unwrap()
            .data;
        let without_quotes = usecase(&kit)
            .handle(
                &kit.owner(),
                BuyPurchaseRequestRequest {
                    store_name: Some("Agropecuária São José".to_string()),
                    amount: Some(38_000),
                    ..buy(typed.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(alone.status(), PurchaseRequestStatus::Bought);
        assert_eq!(alone.choice().unwrap().reason(), None);
        assert_eq!(without_quotes.status(), PurchaseRequestStatus::Bought);
        assert_eq!(without_quotes.choice().unwrap().reason(), None);
        assert_eq!(without_quotes.lowest_total(), None);
    }
}
