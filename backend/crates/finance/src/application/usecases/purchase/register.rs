use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, PurchaseRegistered};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ContractInput, SpotPriceInput, label_ids, purchase_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::board_price::register::PRODUCT_NOT_GRAIN;
use crate::application::usecases::commercial::{price_purchase, purchase_title};
use crate::application::usecases::contract::register::check_harvest;
use crate::application::usecases::title::{InstallmentInput, drafts};
use crate::application::usecases::{
    Labels, Ports, Repositories, find_product, invalid, load_labels, require_partner, rule,
    system_category,
};
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
use crate::enterprise::value_objects::calendar::start_of;
use crate::enterprise::value_objects::system_category::SystemCategory;

pub struct RegisterPurchaseRequest {
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub purchased_on: NaiveDate,
    pub spot_price: Option<SpotPriceInput>,
    pub contract: Option<ContractInput>,
    pub installments: Option<Vec<InstallmentInput>>,
}

pub struct RegisterPurchaseResponse {
    pub data: Purchase,
    pub labels: Labels,
}

pub struct RegisterPurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterPurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPurchaseRequest,
    ) -> Result<RegisterPurchaseResponse, UseCaseError> {
        actor.require("purchase:create")?;

        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: actor.company_id(),
            producer_id: request.producer_id,
            product_id: request.product_id,
            quantity: request.quantity,
            purchased_on: request.purchased_on,
            harvest_id: request.harvest_id,
        })?;
        if request.installments.is_some()
            && request.spot_price.is_none()
            && request.contract.is_none()
        {
            return Err(invalid(
                "installments",
                "As parcelas só podem ser informadas junto com o preço da compra.",
            ));
        }
        require_partner(&self.ports, actor.company_id(), request.producer_id).await?;
        let product = find_product(&self.ports, actor.company_id(), request.product_id).await?;
        if !product.is_grain() {
            return Err(rule("product_not_grain", PRODUCT_NOT_GRAIN));
        }
        if let Some(harvest_id) = request.harvest_id {
            check_harvest(
                &self.ports,
                actor.company_id(),
                harvest_id,
                product.subcategory.as_deref(),
            )
            .await?;
        }
        let balance = self
            .ports
            .stock
            .quantity(
                actor.company_id(),
                product.id,
                Some(request.producer_id),
                request.harvest_id,
            )
            .await?;
        if balance < request.quantity {
            return Err(rule(
                "insufficient_stock",
                "O produtor não tem essa quantidade desse grão e dessa safra no armazém.",
            ));
        }
        let contract = price_purchase(
            &self.repositories,
            &mut purchase,
            Some(&product.name),
            request.spot_price.map(|spot| spot.request()),
            request.contract.map(|contract| contract.request()),
        )
        .await?;
        let title = if purchase.value().is_some() {
            let category =
                system_category(&self.repositories, actor, SystemCategory::GrainPurchase).await?;
            purchase_title(
                &purchase,
                contract.as_ref(),
                Some(&product.name),
                category.id(),
                request.installments.as_deref().map(drafts),
            )?
        } else {
            None
        };

        let action = ActionPerformed::new(
            actor,
            "finance.purchase.register",
            "purchase",
            purchase.id(),
        )
        .after(json!({
            "purchase": purchase_json(&purchase),
            "title_id": title.as_ref().map(|title| title.id()),
        }))
        .subject_ids([purchase.producer_id()]);
        let mut changes = Changes::audited(action);
        changes.events.push(EventEnvelope::new(
            actor,
            &PurchaseRegistered {
                purchase_id: purchase.id(),
                company_id: actor.company_id(),
                producer_id: purchase.producer_id(),
                product_id: purchase.product_id(),
                harvest_id: purchase.harvest_id(),
                quantity: purchase.quantity(),
                occurred_at: start_of(purchase.purchased_on()),
            },
        ));
        changes.purchases.push(Stored::New(purchase.clone()));
        if let Some(title) = title {
            changes.titles.push(Stored::New(title));
        }
        if let Some(contract) = contract {
            changes.touched_contracts.push(contract);
        }
        self.repositories.unit_of_work.commit(changes).await?;

        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&purchase)),
        )
        .await?;
        Ok(RegisterPurchaseResponse {
            data: purchase,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, decode, sacks};
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn request(kit: &Kit, sacks_count: i64, purchased_on: &str) -> RegisterPurchaseRequest {
        RegisterPurchaseRequest {
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            harvest_id: Some(kit.harvest.id),
            quantity: sacks(sacks_count),
            purchased_on: date(purchased_on),
            spot_price: None,
            contract: None,
            installments: None,
        }
    }

    fn with_stock(kit: &Kit, sacks_count: i64) {
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(sacks_count),
        );
    }

    #[tokio::test]
    async fn a_spot_purchase_takes_the_lousa_of_the_day_plus_the_premium_in_two_installments() {
        let kit = Kit::new();
        with_stock(&kit, 600);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 5_900);

        let purchase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["purchase:create"]),
                RegisterPurchaseRequest {
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: Some(200),
                    }),
                    installments: Some(vec![
                        InstallmentInput {
                            due_on: date("2026-04-09"),
                            amount: 1_098_000,
                        },
                        InstallmentInput {
                            due_on: date("2026-05-09"),
                            amount: 1_098_000,
                        },
                    ]),
                    ..request(&kit, 360, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purchase.status(), CommercialStatus::Priced);
        assert_eq!(purchase.item().price_per_sack(), Some(6_100));
        assert_eq!(purchase.value(), Some(2_196_000));
        let titles = kit.store.titles();
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].origin(), TitleOrigin::Purchase(purchase.id()));
        assert_eq!(titles[0].installments().len(), 2);
        assert_eq!(titles[0].description(), "Compra de Soja em 10/03/2026");
        assert_eq!(titles[0].partner_id(), kit.producer);
        let event: PurchaseRegistered = decode(&kit.store.events()[0]);
        assert_eq!(event.quantity, sacks(360));
        assert_eq!(event.harvest_id, Some(kit.harvest.id));
        assert_eq!(
            event.occurred_at,
            "2026-03-10T03:00:00Z"
                .parse::<chrono::DateTime<chrono::Utc>>()
                .unwrap()
        );
    }

    #[tokio::test]
    async fn a_fixation_of_a_purchase_contract_takes_the_lousa_in_effect_at_that_moment() {
        let kit = Kit::new();
        with_stock(&kit, 800);
        let morning = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        kit.board_price(kit.soybean.id, "2026-03-10T17:00:00Z", 12_150);
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );

        let purchase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: Some(morning.id()),
                    }),
                    ..request(&kit, 200, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purchase.item().price_per_sack(), Some(12_100));
        assert_eq!(purchase.item().board_price_id(), Some(morning.id()));
        assert_eq!(purchase.value(), Some(2_420_000));
        assert_eq!(purchase.contract_id(), Some(contract.id()));
        let title = &kit.store.titles()[0];
        assert_eq!(title.installments()[0].due_on(), date("2026-03-10"));
        assert_eq!(kit.store.state().contracts[0].version(), 1);
    }

    #[tokio::test]
    async fn a_later_lousa_entry_does_not_change_a_priced_purchase() {
        let kit = Kit::new();
        with_stock(&kit, 800);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let purchase = usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: Some(100),
                    }),
                    ..request(&kit, 200, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;

        kit.board_price(kit.soybean.id, "2026-03-10T20:00:00Z", 13_000);

        let stored = kit.store.state().purchases[0].clone();
        assert_eq!(stored.item().price_per_sack(), Some(12_100));
        assert_eq!(stored.spot_price().unwrap().board_price(), 12_000);
        assert_eq!(stored, purchase);
    }

    #[tokio::test]
    async fn the_named_entry_must_be_in_effect_on_that_date() {
        let kit = Kit::new();
        with_stock(&kit, 800);
        kit.board_price(kit.soybean.id, "2026-03-08T11:00:00Z", 11_000);
        let previous_day = kit.board_price(kit.soybean.id, "2026-03-09T11:00:00Z", 11_500);
        let next_day = kit.board_price(kit.soybean.id, "2026-03-11T11:00:00Z", 12_500);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let spot = |board_price_id| SpotPriceInput {
            board_price_id: Some(board_price_id),
            premium: None,
        };

        let purchase = usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    spot_price: Some(spot(previous_day.id())),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(purchase.item().price_per_sack(), Some(11_500));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        spot_price: Some(spot(next_day.id())),
                        ..request(&kit, 10, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "board_price_not_in_effect",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn without_a_lousa_in_effect_it_is_refused() {
        let kit = Kit::new();
        with_stock(&kit, 800);

        match RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: None,
                    }),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "board_price_missing");
                assert_eq!(message, "Não há lousa de Soja em vigor nesse momento.");
            }
            other => panic!("expected board_price_missing, got {:?}", other.err()),
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn the_producer_must_have_the_quantity_of_that_harvest() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );

        assert!(matches!(
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        contract: Some(ContractInput {
                            contract_id: contract.id(),
                            board_price_id: None,
                        }),
                        ..request(&kit, 200, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "insufficient_stock",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_contract_of_another_harvest_is_refused() {
        let kit = Kit::new();
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.old_harvest.id),
            sacks(500),
        );
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        assert!(matches!(
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        harvest_id: Some(kit.old_harvest.id),
                        contract: Some(ContractInput {
                            contract_id: contract.id(),
                            board_price_id: None,
                        }),
                        ..request(&kit, 100, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_harvest_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn due_dates_follow_the_contract_modality() {
        for (modality, days, due_on, expected) in [
            (PaymentModality::OnDelivery, None, None, "2026-03-10"),
            (PaymentModality::Term, Some(30), None, "2026-04-09"),
            (
                PaymentModality::Term,
                None,
                Some("2026-04-30"),
                "2026-04-30",
            ),
        ] {
            let kit = Kit::new();
            with_stock(&kit, 100);
            let contract = kit.contract(
                ContractKind::Purchase,
                500,
                Pricing::Fixed(6_000),
                modality,
                days,
                due_on,
            );

            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        contract: Some(ContractInput {
                            contract_id: contract.id(),
                            board_price_id: None,
                        }),
                        ..request(&kit, 100, "2026-03-10")
                    },
                )
                .await
                .unwrap();

            assert_eq!(
                kit.store.titles()[0].installments()[0].due_on(),
                date(expected)
            );
        }
    }

    #[tokio::test]
    async fn a_fixation_is_due_the_days_after_it_and_a_fixed_date_never_before_the_purchase() {
        for (pricing, modality, days, due_on, expected) in [
            (
                Pricing::ToBeFixed,
                PaymentModality::OnFixation,
                Some(5),
                None,
                "2026-03-15",
            ),
            (
                Pricing::ToBeFixed,
                PaymentModality::OnFixation,
                None,
                None,
                "2026-03-10",
            ),
            (
                Pricing::ToBeFixed,
                PaymentModality::OnDelivery,
                None,
                None,
                "2026-03-10",
            ),
            (
                Pricing::ToBeFixed,
                PaymentModality::Term,
                Some(30),
                None,
                "2026-04-09",
            ),
            (
                Pricing::Fixed(6_000),
                PaymentModality::Term,
                None,
                Some("2026-03-01"),
                "2026-03-10",
            ),
            (
                Pricing::Fixed(6_000),
                PaymentModality::Term,
                Some(0),
                None,
                "2026-03-10",
            ),
        ] {
            let kit = Kit::new();
            with_stock(&kit, 100);
            kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
            let contract =
                kit.contract(ContractKind::Purchase, 500, pricing, modality, days, due_on);

            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        contract: Some(ContractInput {
                            contract_id: contract.id(),
                            board_price_id: None,
                        }),
                        ..request(&kit, 100, "2026-03-10")
                    },
                )
                .await
                .unwrap();

            assert_eq!(
                kit.store.titles()[0].installments()[0].due_on(),
                date(expected),
                "{modality:?} {days:?} {due_on:?}"
            );
        }
    }

    #[tokio::test]
    async fn the_value_of_a_fixation_rounds_half_up_to_the_cent_with_the_premium() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_345);
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnDelivery,
            None,
            None,
        );

        let purchase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    quantity: 30_000,
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    ..request(&kit, 1, "2026-03-10")
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purchase.item().price_per_sack(), Some(12_445));
        assert_eq!(purchase.value(), Some(6_223));
        assert_eq!(kit.store.titles()[0].amount(), 6_223);
    }

    #[tokio::test]
    async fn the_audit_of_a_purchase_names_the_producer_and_carries_no_name() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 6_000);

        RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: Some(50),
                    }),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await
            .unwrap();

        let actions = kit.store.actions();
        let purchase = actions
            .iter()
            .find(|action| action.action == "finance.purchase.register")
            .unwrap();
        assert_eq!(purchase.entity, "purchase");
        assert_eq!(purchase.subject_ids, [kit.producer]);
        assert!(purchase.before.is_none());
        assert!(purchase.personal_fields.is_empty());
        let after = purchase.after.as_ref().unwrap().to_string();
        assert!(!after.contains("João"));
        assert!(after.contains(&kit.producer.to_string()));
        assert_eq!(kit.store.events().len(), 1);
    }

    #[tokio::test]
    async fn a_product_a_harvest_or_a_contract_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        with_stock(&kit, 100);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let product = usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    product_id: Uuid::now_v7(),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await;
        let harvest = usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    harvest_id: Some(Uuid::now_v7()),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await;
        let foreign_contract = other.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let contract = usecase
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    contract: Some(ContractInput {
                        contract_id: foreign_contract.id(),
                        board_price_id: None,
                    }),
                    ..request(&kit, 10, "2026-03-10")
                },
            )
            .await;

        assert!(matches!(product, Err(UseCaseError::NotFound("product"))));
        assert!(matches!(harvest, Err(UseCaseError::NotFound("harvest"))));
        assert!(matches!(contract, Err(UseCaseError::NotFound("contract"))));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_purchase_in_the_future_or_of_no_quantity_is_invalid() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let tomorrow = crate::enterprise::value_objects::calendar::today()
            .succ_opt()
            .unwrap();

        for (quantity, purchased_on, field) in [
            (sacks(1), tomorrow, "purchased_on"),
            (0, date("2026-03-10"), "quantity"),
            (-1, date("2026-03-10"), "quantity"),
        ] {
            let result = usecase
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        quantity,
                        purchased_on,
                        ..request(&kit, 1, "2026-03-10")
                    },
                )
                .await;

            assert!(
                matches!(
                    result,
                    Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) if got == field
                ),
                "{field}"
            );
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn without_a_price_it_waits_and_installments_need_a_price() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        installments: Some(vec![]),
                        ..request(&kit, 10, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "installments",
                ..
            }))
        ));
        let purchase = usecase
            .handle(&kit.owner(), request(&kit, 10, "2026-03-10"))
            .await
            .unwrap()
            .data;
        assert_eq!(purchase.status(), CommercialStatus::Pending);
        assert!(kit.store.titles().is_empty());
        assert_eq!(kit.store.events().len(), 1);
    }

    #[tokio::test]
    async fn the_installments_must_add_up_to_the_value() {
        let kit = Kit::new();
        with_stock(&kit, 100);
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 6_000);

        assert!(matches!(
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        spot_price: Some(SpotPriceInput {
                            board_price_id: None,
                            premium: None
                        }),
                        installments: Some(vec![InstallmentInput {
                            due_on: date("2026-04-10"),
                            amount: 1,
                        }]),
                        ..request(&kit, 10, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "installments_total_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_producer_and_the_product_belong_to_the_company() {
        let kit = Kit::new();
        let usecase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        producer_id: Uuid::now_v7(),
                        ..request(&kit, 10, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RegisterPurchaseRequest {
                        product_id: kit.diesel.id,
                        harvest_id: None,
                        ..request(&kit, 10, "2026-03-10")
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_not_grain",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_purchase_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["purchase:read"]),
                    request(&kit, 1, "2026-03-10")
                )
                .await,
            Err(UseCaseError::Forbidden("purchase:create"))
        ));
    }
}
