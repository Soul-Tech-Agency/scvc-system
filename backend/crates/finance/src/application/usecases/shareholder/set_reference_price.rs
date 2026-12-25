use serde_json::Value;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PRICE_PERSONAL_FIELDS, READ, is_current_shareholder, not_a_shareholder, price_json};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::{
    Ports, Repositories, attempt_of, find_product, record_removed, rule,
};
use crate::enterprise::entities::shareholder_reference_price::ShareholderReferencePrice;

pub const PRODUCT_NOT_GRAIN: &str = "O preço de referência é só para produtos da categoria Grão.";

pub struct SetShareholderReferencePriceRequest {
    pub partner_id: Uuid,
    pub product_id: Uuid,
    pub price_per_sack: i64,
    pub retry: Option<RequestKey>,
}

pub struct SetShareholderReferencePriceResponse {
    pub data: ShareholderReferencePrice,
    pub set_by_name: Option<String>,
    /// The price an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct SetShareholderReferencePriceUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl SetShareholderReferencePriceUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetShareholderReferencePriceRequest,
    ) -> Result<SetShareholderReferencePriceResponse, UseCaseError> {
        actor.require_owner()?;
        let user_id = actor.caller().require_user()?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        let (price, replayed) = match outcome {
            Outcome::Saved(price) => (price, false),
            Outcome::Replayed(id) => (
                self.repositories
                    .shareholders
                    .price(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?,
                true,
            ),
        };
        let set_by_name = self
            .ports
            .members
            .names(actor.company_id(), &[user_id])
            .await?
            .remove(&user_id);
        Ok(SetShareholderReferencePriceResponse {
            data: price,
            set_by_name,
            replayed,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &SetShareholderReferencePriceRequest,
        attempt: Option<&Attempt>,
    ) -> Result<ShareholderReferencePrice, UseCaseError> {
        let company_id = actor.company_id();
        let price = ShareholderReferencePrice::new(
            company_id,
            request.partner_id,
            request.product_id,
            request.price_per_sack,
            user_id,
        )?;
        if !is_current_shareholder(
            &self.repositories,
            &self.ports,
            company_id,
            request.partner_id,
        )
        .await?
        {
            return Err(not_a_shareholder());
        }
        let product = find_product(&self.ports, company_id, request.product_id).await?;
        if !product.is_grain() {
            return Err(rule("product_not_grain", PRODUCT_NOT_GRAIN));
        }
        let before = self
            .repositories
            .shareholders
            .current_price(company_id, request.partner_id, request.product_id)
            .await?;
        let action = ActionPerformed::new(
            actor,
            "finance.shareholder_reference_price.set",
            "shareholder_reference_price",
            price.id(),
        )
        .before(before.as_ref().map_or(Value::Null, price_json))
        .after(price_json(&price))
        .personal_fields(PRICE_PERSONAL_FIELDS)
        .subject_ids([request.partner_id])
        .read_permission(READ);
        let mut changes = Changes {
            actions: vec![action],
            idempotency: attempt.map(|attempt| (attempt.clone(), price.id())),
            ..Changes::default()
        };
        changes.shareholder.reference_prices.push(price.clone());
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(price)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::shareholder::fixtures::Shareholders;

    fn request(kit: &Shareholders, price_per_sack: i64) -> SetShareholderReferencePriceRequest {
        SetShareholderReferencePriceRequest {
            retry: None,
            partner_id: kit.marco,
            product_id: kit.kit.corn.id,
            price_per_sack,
        }
    }

    async fn set(
        kit: &Shareholders,
        actor: &Actor,
        request: SetShareholderReferencePriceRequest,
    ) -> Result<SetShareholderReferencePriceResponse, UseCaseError> {
        SetShareholderReferencePriceUseCase::new(
            kit.kit.repositories.clone(),
            kit.kit.ports.clone(),
        )
        .handle(actor, request)
        .await
    }

    fn code<T>(result: Result<T, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Err(UseCaseError::Domain(DomainError::Invalid { .. })) => "invalid",
            Err(UseCaseError::NotFound(_)) => "not_found",
            Err(UseCaseError::Forbidden(_)) => "forbidden",
            _ => "other",
        }
    }

    #[tokio::test]
    async fn the_owner_stores_a_price_with_who_and_when_audited() {
        let kit = Shareholders::new();

        let response = set(&kit, &kit.kit.owner(), request(&kit, 6_000))
            .await
            .unwrap();

        assert_eq!(response.data.price_per_sack(), 6_000);
        assert_eq!(
            kit.kit.store.state().shareholder_prices,
            std::slice::from_ref(&response.data)
        );
        let actions = kit.kit.store.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action.action, "finance.shareholder_reference_price.set");
        assert_eq!(action.before, Some(Value::Null));
        assert_eq!(
            action.after.as_ref().unwrap()["price_per_sack"],
            json!(6_000)
        );
        assert_eq!(action.subject_ids, [kit.marco]);
        assert_eq!(action.personal_fields, ["/price_per_sack", "/partner_id"]);
        assert_eq!(
            action.read_permission.as_deref(),
            Some("shareholder_account:read")
        );
    }

    #[tokio::test]
    async fn a_new_price_keeps_the_old_one_and_audits_it_as_before() {
        let kit = Shareholders::new();
        let old = kit.price(kit.marco, 5_000);

        set(&kit, &kit.kit.owner(), request(&kit, 6_000))
            .await
            .unwrap();

        assert_eq!(kit.kit.store.state().shareholder_prices.len(), 2);
        let action = &kit.kit.store.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["id"], json!(old.id()));
        assert_eq!(
            action.before.as_ref().unwrap()["price_per_sack"],
            json!(5_000)
        );
    }

    #[tokio::test]
    async fn only_the_owner_sets_it() {
        let kit = Shareholders::new();
        let member = kit.kit.member(&[
            "shareholder_account:read",
            "shareholder_account:post",
            "title:read",
        ]);

        assert_eq!(
            code(set(&kit, &member, request(&kit, 6_000)).await),
            "forbidden"
        );
        assert!(kit.kit.store.state().shareholder_prices.is_empty());
    }

    #[tokio::test]
    async fn refuses_in_order_price_shareholder_product_and_grain() {
        let kit = Shareholders::new();
        let owner = kit.kit.owner();

        assert_eq!(code(set(&kit, &owner, request(&kit, 0)).await), "invalid");
        assert_eq!(
            code(set(&kit, &owner, request(&kit, 10_000_000_000_001)).await),
            "invalid"
        );
        assert_eq!(
            code(
                set(
                    &kit,
                    &owner,
                    SetShareholderReferencePriceRequest {
                        retry: None,
                        partner_id: kit.kit.producer,
                        product_id: Uuid::now_v7(),
                        price_per_sack: 6_000,
                    }
                )
                .await
            ),
            "not_a_shareholder"
        );
        assert_eq!(
            code(
                set(
                    &kit,
                    &owner,
                    SetShareholderReferencePriceRequest {
                        product_id: Uuid::now_v7(),
                        ..request(&kit, 6_000)
                    }
                )
                .await
            ),
            "not_found"
        );
        assert_eq!(
            code(
                set(
                    &kit,
                    &owner,
                    SetShareholderReferencePriceRequest {
                        product_id: kit.kit.diesel.id,
                        ..request(&kit, 6_000)
                    }
                )
                .await
            ),
            "product_not_grain"
        );
        assert!(kit.kit.store.state().shareholder_prices.is_empty());
        assert!(kit.kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_removed_partner_is_no_longer_a_shareholder() {
        let kit = Shareholders::new();
        kit.kit.partners.remove(kit.kit.company_id, kit.marco);

        assert_eq!(
            code(set(&kit, &kit.kit.owner(), request(&kit, 6_000)).await),
            "not_a_shareholder"
        );
    }

    #[tokio::test]
    async fn it_posts_nothing_else() {
        let kit = Shareholders::new();
        let titles = kit.kit.store.state().titles.len();

        set(&kit, &kit.kit.owner(), request(&kit, 6_000))
            .await
            .unwrap();

        let state = kit.kit.store.state();
        assert_eq!(state.titles.len(), titles);
        assert!(state.settlements.is_empty());
        assert!(state.transactions.is_empty());
        assert!(state.events.is_empty());
    }
}
