use chrono::{NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change_action;
use crate::application::usecases::{
    Labels, Ports, Repositories, find_for_change, labels, quote_known,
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

        let mut purchase_request =
            find_for_change(&self.repositories, actor, request.id, request.version).await?;
        let settings = self.repositories.settings.get(actor.company_id()).await?;
        purchase_request.check_buy(settings.approval_required())?;
        if !purchase_request.buys_approved_choice() {
            quote_known(&purchase_request, request.quote_id)?;
        }
        let before = purchase_request.clone();
        let now = Utc::now();
        purchase_request.buy(
            &Purchase {
                selection: Selection {
                    quote_id: request.quote_id,
                    store_name: request.store_name,
                    amount: request.amount,
                    reason: request.reason,
                },
                bought_on: request.bought_on,
                bought_by: request.bought_by,
            },
            settings.approval_required(),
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
            bought_by: Some("Marquinho".to_string()),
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
}
