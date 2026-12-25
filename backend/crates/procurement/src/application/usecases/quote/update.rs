use rust_decimal::Decimal;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::quote_action;
use crate::application::usecases::{Labels, Ports, Repositories, find_for_quoting, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote::QuoteChanges;

pub struct UpdateQuoteRequest {
    pub request_id: Uuid,
    pub quote_id: Uuid,
    pub version: Option<i64>,
    pub store_name: Option<String>,
    pub product_unit_price: Option<i64>,
    pub service_unit_price: Option<i64>,
    pub link: Option<Option<String>>,
    pub model: Option<Option<String>>,
    pub quantity: Option<Option<Decimal>>,
    pub freight: Option<i64>,
    pub notes: Option<Option<String>>,
}

pub struct UpdateQuoteResponse {
    pub data: PurchaseRequest,
    pub labels: Labels,
}

pub struct UpdateQuoteUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateQuoteUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateQuoteRequest,
    ) -> Result<UpdateQuoteResponse, UseCaseError> {
        let (mut purchase_request, _) = find_for_quoting(
            &self.repositories,
            &self.ports,
            actor,
            "quote:update",
            request.request_id,
            request.version,
        )
        .await?;
        purchase_request.check_open()?;
        purchase_request
            .quote(request.quote_id)
            .ok_or(UseCaseError::NotFound("quote"))?;
        let before = purchase_request.clone();
        let changed = purchase_request.change_quote(
            request.quote_id,
            &QuoteChanges {
                store_name: request.store_name,
                product_unit_price: request.product_unit_price,
                service_unit_price: request.service_unit_price,
                link: request.link,
                model: request.model,
                quantity: request.quantity,
                freight: request.freight,
                notes: request.notes,
            },
        )?;
        if changed {
            let action = quote_action(
                actor,
                "update",
                request.quote_id,
                &before,
                &purchase_request,
            );
            self.repositories
                .requests
                .save(&purchase_request, &action, &[])
                .await?;
            purchase_request.saved();
        }

        let labels = labels(&self.ports, actor, &[&purchase_request]).await?;
        Ok(UpdateQuoteResponse {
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

    fn usecase(kit: &Kit) -> UpdateQuoteUseCase {
        UpdateQuoteUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn change(request_id: Uuid, quote_id: Uuid, price: Option<i64>) -> UpdateQuoteRequest {
        UpdateQuoteRequest {
            request_id,
            quote_id,
            version: None,
            store_name: None,
            product_unit_price: price,
            service_unit_price: None,
            link: None,
            model: None,
            quantity: None,
            freight: None,
            notes: None,
        }
    }

    #[tokio::test]
    async fn fixes_a_quote_and_moves_the_lowest() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        let updated = usecase(&kit)
            .handle(
                &kit.member(&["quote:update"]),
                change(stored.id(), a, Some(3_000)),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.lowest_total(), Some(35_000));
        assert!(updated.is_lowest(updated.quote(a).unwrap()));
        assert_eq!(kit.store.action_names(), ["procurement.quote.update"]);
    }

    #[tokio::test]
    async fn a_change_to_the_same_values_writes_nothing() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        usecase(&kit)
            .handle(&kit.owner(), change(stored.id(), a, Some(3_800)))
            .await
            .unwrap();

        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_quote_not_of_the_request_is_not_found() {
        let kit = Kit::new();
        let (stored, _) = kit.quoted();

        let result = usecase(&kit)
            .handle(&kit.owner(), change(stored.id(), Uuid::now_v7(), Some(1)))
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("quote"))));
    }

    #[tokio::test]
    async fn the_quotes_of_a_chosen_or_bought_request_do_not_change() {
        let kit = Kit::new();
        let (awaiting, [a, _, _]) = kit.awaiting(None);
        let other = Kit::new();
        let (bought, [a2, _, _]) = other.bought();

        let chosen = usecase(&kit)
            .handle(&kit.owner(), change(awaiting.id(), a, Some(1)))
            .await;
        let after_buy = usecase(&other)
            .handle(&other.owner(), change(bought.id(), a2, Some(1)))
            .await;

        assert!(matches!(
            chosen,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_choice_made",
                ..
            }))
        ));
        assert!(matches!(
            after_buy,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_request_bought",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn needs_quote_update() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.member(&["quote:create"]),
                change(stored.id(), a, Some(1)),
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
        let (foreign, [a, _, _]) = other.quoted();
        kit.adopt(&other);

        let result = usecase(&kit)
            .handle(&kit.owner(), change(foreign.id(), a, Some(1)))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("purchase_request"))
        ));
        assert_eq!(
            kit.stored(foreign.id()).quotes()[0].product_unit_price(),
            3_800
        );
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateQuoteRequest {
                    version: Some(stored.version() + 1),
                    ..change(stored.id(), a, Some(1))
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_change_that_breaks_the_invariant_is_invalid_and_writes_nothing() {
        let kit = Kit::new();
        let (stored, [_, b, _]) = kit.quoted();

        let both_zero = usecase(&kit)
            .handle(&kit.owner(), change(stored.id(), b, Some(0)))
            .await;
        let negative = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateQuoteRequest {
                    service_unit_price: Some(-5),
                    ..change(stored.id(), b, None)
                },
            )
            .await;
        let no_store = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateQuoteRequest {
                    store_name: Some("  ".to_string()),
                    ..change(stored.id(), b, None)
                },
            )
            .await;

        assert!(matches!(
            both_zero,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "product_unit_price",
                ..
            }))
        ));
        assert!(matches!(
            negative,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "service_unit_price",
                ..
            }))
        ));
        assert!(matches!(
            no_store,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "store_name",
                ..
            }))
        ));
        assert_eq!(
            kit.stored(stored.id()).quotes()[1].product_unit_price(),
            4_100
        );
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_rejected_request_takes_a_quote_fix_and_stays_rejected() {
        let kit = Kit::new();
        let (mut stored, [a, _, c]) = kit.quoted_request();
        stored
            .choose(
                &crate::application::usecases::fixtures::pick(c, Some("Entrega")),
                true,
                None,
                chrono::Utc::now(),
            )
            .unwrap();
        stored
            .reject(None, kit.owner_id, chrono::Utc::now())
            .unwrap();
        kit.seed(&stored);

        let fixed = usecase(&kit)
            .handle(&kit.owner(), change(stored.id(), a, Some(3_900)))
            .await
            .unwrap()
            .data;

        assert_eq!(
            fixed.status(),
            crate::enterprise::value_objects::request_status::PurchaseRequestStatus::Rejected
        );
        assert_eq!(fixed.quotes()[0].product_unit_price(), 3_900);
    }

    #[tokio::test]
    async fn the_fix_is_audited_with_the_store_name_as_a_personal_field() {
        let kit = Kit::new();
        let (stored, [a, _, _]) = kit.quoted();

        usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateQuoteRequest {
                    store_name: Some("Casa do Construtor".to_string()),
                    ..change(stored.id(), a, Some(3_700))
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "procurement.quote.update");
        assert_eq!(action.entity, "quote");
        assert_eq!(action.entity_id, a);
        assert_eq!(
            action.before.as_ref().unwrap()["quotes"][0]["product_unit_price"],
            3_800
        );
        assert_eq!(
            action.after.as_ref().unwrap()["quotes"][0]["product_unit_price"],
            3_700
        );
        assert!(
            action
                .personal_fields
                .contains(&"/quotes/0/store_name".to_string())
        );
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn a_changed_total_takes_the_mark_off_in_the_same_write() {
        let kit = Kit::new();
        let (mut stored, [a, ..]) = kit.quoted_request();
        stored
            .mark_quote(a, Some("Entrega"), None, chrono::Utc::now())
            .unwrap();
        kit.seed(&stored);

        let changed = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateQuoteRequest {
                    freight: Some(500),
                    ..change(stored.id(), a, None)
                },
            )
            .await
            .unwrap()
            .data;

        assert!(changed.mark().is_none());
        assert_eq!(changed.total_of(&changed.quotes()[0]), Some(43_500));
        let action = &kit.store.actions()[0];
        assert!(action.before.as_ref().unwrap()["mark"].is_object());
        assert!(action.after.as_ref().unwrap()["mark"].is_null());
    }
}
