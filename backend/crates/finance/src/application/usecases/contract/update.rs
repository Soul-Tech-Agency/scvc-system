use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, view};
use super::register::check_harvest;
use super::{IN_USE, contract_json, ensure_number_free, label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::quality_standard::{
    QualityItemInput, items_json, personal_paths, quality_items,
};
use crate::application::usecases::{Labels, Ports, Repositories, find_product, load_labels, rule};
use crate::enterprise::entities::quality_standard::{CONTRACT_FIELD, ContractQuality};
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

pub struct UpdateContractRequest {
    pub id: Uuid,
    pub number: Option<Option<String>>,
    pub notes: Option<Option<String>>,
    pub delivery_from: Option<NaiveDate>,
    pub delivery_until: Option<NaiveDate>,
    pub payment_term_days: Option<Option<i32>>,
    pub payment_due_on: Option<Option<NaiveDate>>,
    pub quantity: Option<i64>,
    pub pricing: Option<String>,
    pub price_per_sack: Option<Option<i64>>,
    pub premium: Option<Option<i64>>,
    pub payment_modality: Option<String>,
    pub harvest_id: Option<Uuid>,
    pub quality_items: Option<Vec<QualityItemInput>>,
}

pub struct UpdateContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct UpdateContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateContractRequest,
    ) -> Result<UpdateContractResponse, UseCaseError> {
        actor.require("contract:update")?;

        let stored = self
            .repositories
            .contracts
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        let current = view(&self.repositories, actor.company_id(), stored.clone()).await?;
        let mut contract = stored.clone();

        let number = match &request.number {
            Some(Some(text)) => Some(ContractNumber::new(text)?),
            Some(None) if contract.number().is_some() => {
                return Err(ContractNumber::missing().into());
            }
            _ => None,
        };
        if let Some(notes) = &request.notes {
            contract.set_notes(notes.as_deref())?;
        }
        if request.delivery_from.is_some() || request.delivery_until.is_some() {
            contract.set_delivery(
                request.delivery_from.unwrap_or(contract.delivery_from()),
                request.delivery_until.unwrap_or(contract.delivery_until()),
            )?;
        }
        if let Some(quantity) = request.quantity {
            let used = current
                .figures
                .delivered
                .max(current.figures.fixed)
                .max(current.figures.covered);
            if quantity < used {
                return Err(rule(
                    "contract_quantity_below_used",
                    "A quantidade não pode ficar abaixo do que já foi entregue, fixado ou ligado.",
                ));
            }
            contract.set_quantity(quantity)?;
        }

        let pricing = match (&request.pricing, request.price_per_sack) {
            (None, None) => contract.pricing(),
            (Some(kind), price) => Pricing::new(kind, price.flatten())?,
            (None, Some(price)) => Pricing::new(contract.pricing().as_str(), price)?,
        };
        let modality = match &request.payment_modality {
            Some(modality) => modality.parse::<PaymentModality>()?,
            None => contract.payment().modality(),
        };
        contract.set_terms(
            pricing,
            request.premium.unwrap_or(contract.premium()),
            modality,
            request
                .payment_term_days
                .unwrap_or(contract.payment().term_days()),
            request
                .payment_due_on
                .unwrap_or(contract.payment().due_on()),
        )?;
        if let Some(harvest_id) = request.harvest_id
            && harvest_id != contract.harvest_id()
        {
            if current.figures.covered > 0 {
                return Err(rule(
                    "contract_linked",
                    "A safra não pode mudar enquanto o contrato tem ligações com outros contratos.",
                ));
            }
            let product =
                find_product(&self.ports, actor.company_id(), contract.product_id()).await?;
            check_harvest(
                &self.ports,
                actor.company_id(),
                harvest_id,
                product.subcategory.as_deref(),
            )
            .await?;
            contract.set_harvest(harvest_id);
        }
        let commercial_change = contract.pricing() != stored.pricing()
            || contract.premium() != stored.premium()
            || contract.payment().modality() != stored.payment().modality()
            || contract.harvest_id() != stored.harvest_id();
        if commercial_change
            && self
                .repositories
                .contracts
                .in_use(actor.company_id(), contract.id())
                .await?
        {
            return Err(rule("contract_in_use", IN_USE));
        }
        if let Some(number) = number
            && contract.number() != Some(&number)
        {
            ensure_number_free(
                &self.repositories,
                actor.company_id(),
                contract.kind(),
                &number,
                Some(contract.id()),
            )
            .await?;
            contract.set_number(number);
        }

        let quality = match request.quality_items.as_deref() {
            Some(inputs) => {
                ContractQuality::check_kind(contract.kind())?;
                let items = quality_items(CONTRACT_FIELD, inputs)?;
                if items == current.quality_items {
                    None
                } else {
                    stored.check_open()?;
                    Some(ContractQuality::new(&contract, items)?)
                }
            }
            None => None,
        };

        let data = if contract == stored && quality.is_none() {
            current
        } else {
            let mut before = contract_json(&stored);
            let mut after = contract_json(&contract);
            let mut personal = vec!["/notes".to_string()];
            if let Some(quality) = &quality {
                before["quality_items"] = items_json(&current.quality_items);
                after["quality_items"] = items_json(quality.items());
                personal.extend(personal_paths(
                    "/quality_items",
                    &[&current.quality_items, quality.items()],
                ));
            }
            let action =
                ActionPerformed::new(actor, "finance.contract.update", "contract", contract.id())
                    .before(before)
                    .after(after)
                    .personal_fields(personal)
                    .subject_ids([contract.partner_id()]);
            let mut changes = Changes::audited(action);
            if contract == stored {
                changes.touched_contracts.push(stored.clone());
            } else {
                changes.contracts.push(Stored::Changed(contract.clone()));
            }
            changes.contract_qualities.extend(quality);
            self.repositories.unit_of_work.commit(changes).await?;
            let saved = self
                .repositories
                .contracts
                .find(actor.company_id(), contract.id())
                .await?
                .ok_or(UseCaseError::NotFound("contract"))?;
            view(&self.repositories, actor.company_id(), saved).await?
        };
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&data.contract)),
        )
        .await?;
        Ok(UpdateContractResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date, sacks};
    use crate::enterprise::entities::contract_link::ContractLink;
    use crate::enterprise::entities::fixation::Fixation;
    use crate::enterprise::value_objects::contract_kind::ContractKind;

    fn request(id: Uuid) -> UpdateContractRequest {
        UpdateContractRequest {
            id,
            number: None,
            notes: None,
            delivery_from: None,
            delivery_until: None,
            payment_term_days: None,
            payment_due_on: None,
            quantity: None,
            pricing: None,
            price_per_sack: None,
            premium: None,
            payment_modality: None,
            harvest_id: None,
            quality_items: None,
        }
    }

    #[tokio::test]
    async fn switches_a_term_contract_from_days_to_a_fixed_date() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::Term,
            Some(30),
            None,
        );

        let updated = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["contract:update"]),
                UpdateContractRequest {
                    payment_term_days: Some(None),
                    payment_due_on: Some(Some(date("2026-04-30"))),
                    notes: Some(Some("Nº 123".to_string())),
                    ..request(contract.id())
                },
            )
            .await
            .unwrap()
            .data
            .contract;

        assert_eq!(updated.payment().due_on(), Some(date("2026-04-30")));
        assert_eq!(updated.payment().term_days(), None);
        assert_eq!(updated.notes(), Some("Nº 123"));
        assert_eq!(kit.store.action_names(), ["finance.contract.update"]);
    }

    #[tokio::test]
    async fn the_pricing_and_the_harvest_lock_after_a_fixation() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let fixation = Fixation::new(
            kit.company_id,
            contract.id(),
            sacks(100),
            13_000,
            date("2026-03-10"),
        )
        .unwrap();
        kit.store.seed(|state| state.fixations.push(fixation));
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        pricing: Some("fixed".to_string()),
                        price_per_sack: Some(Some(6_500)),
                        payment_modality: Some("on_delivery".to_string()),
                        payment_term_days: Some(None),
                        ..request(contract.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_in_use",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        quantity: Some(sacks(99)),
                        ..request(contract.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_quantity_below_used",
                ..
            }))
        ));
        assert!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        quantity: Some(sacks(100)),
                        ..request(contract.id())
                    }
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn the_harvest_changes_only_to_one_of_the_crop_and_not_while_linked() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        harvest_id: Some(kit.corn_harvest.id),
                        ..request(sale.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "harvest_crop_mismatch",
                ..
            }))
        ));
        let moved = usecase
            .handle(
                &kit.owner(),
                UpdateContractRequest {
                    harvest_id: Some(kit.old_harvest.id),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap()
            .data
            .contract;
        assert_eq!(moved.harvest_id(), kit.old_harvest.id);
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(10)).unwrap();
        kit.store.seed(|state| state.links.push(link));
        assert!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        harvest_id: Some(kit.harvest.id),
                        ..request(purchase.id())
                    }
                )
                .await
                .is_ok()
        );
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        harvest_id: Some(kit.harvest.id),
                        ..request(sale.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_linked",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_quantity_cannot_go_below_what_is_delivered_fixed_or_linked() {
        let kit = Kit::new();
        let delivered = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let linked = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let mut purchase = crate::enterprise::entities::purchase::Purchase::new(
            crate::enterprise::entities::purchase::PurchaseDraft {
                company_id: kit.company_id,
                producer_id: kit.producer,
                product_id: kit.soybean.id,
                quantity: sacks(200),
                purchased_on: date("2026-03-10"),
                harvest_id: Some(kit.harvest.id),
            },
        )
        .unwrap();
        purchase
            .price_by_contract(delivered.id(), 6_000, None)
            .unwrap();
        let link =
            ContractLink::new(kit.company_id, linked.id(), delivered.id(), sacks(300)).unwrap();
        kit.store.seed(|state| {
            state.purchases.push(purchase);
            state.links.push(link);
        });
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for (id, below, exactly) in [
            (delivered.id(), sacks(299), sacks(300)),
            (linked.id(), sacks(299), sacks(300)),
        ] {
            assert!(
                matches!(
                    usecase
                        .handle(
                            &kit.owner(),
                            UpdateContractRequest {
                                quantity: Some(below),
                                ..request(id)
                            }
                        )
                        .await,
                    Err(UseCaseError::Domain(DomainError::Rule {
                        code: "contract_quantity_below_used",
                        ..
                    }))
                ),
                "{id}"
            );
            let updated = usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        quantity: Some(exactly),
                        ..request(id)
                    },
                )
                .await
                .unwrap()
                .data;
            assert_eq!(updated.contract.quantity(), exactly);
            assert_eq!(updated.figures.uncovered, 0);
        }
        let fresh = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        quantity: Some(0),
                        ..request(fresh.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "quantity",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_contract_of_another_company_is_not_found_and_an_update_without_change_writes_nothing()
     {
        let kit = Kit::new();
        let other = Kit::new();
        let foreign = other.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let own = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let missing = usecase.handle(&kit.owner(), request(foreign.id())).await;
        let unchanged = usecase
            .handle(
                &kit.owner(),
                UpdateContractRequest {
                    quantity: Some(sacks(500)),
                    ..request(own.id())
                },
            )
            .await
            .unwrap();

        assert!(matches!(missing, Err(UseCaseError::NotFound("contract"))));
        assert_eq!(unchanged.data.contract.quantity(), sacks(500));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn requires_contract_update() {
        let kit = Kit::new();

        assert!(matches!(
            UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["contract:read"]), request(Uuid::now_v7()))
                .await,
            Err(UseCaseError::Forbidden("contract:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_notes_before_and_after_and_names_the_counterparty() {
        let kit = Kit::new();
        let contract = kit.noted(
            kit.contract(
                ContractKind::Sale,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
            "Entrega na balsa",
        );

        UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateContractRequest {
                    notes: Some(Some("Nº 123".to_string())),
                    ..request(contract.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_typed_text_is_personal(action, &["Entrega na balsa", "Nº 123"]);
        assert_eq!(action.subject_ids, [kit.buyer]);
    }

    #[tokio::test]
    async fn the_audit_marks_the_notes_a_contract_loses() {
        let kit = Kit::new();
        let contract = kit.noted(
            kit.contract(
                ContractKind::Purchase,
                500,
                Pricing::Fixed(6_000),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
            "Entrega na balsa",
        );

        UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateContractRequest {
                    notes: Some(None),
                    ..request(contract.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.after.as_ref().unwrap()["notes"].is_null());
        assert_typed_text_is_personal(action, &["Entrega na balsa"]);
        assert_eq!(action.subject_ids, [kit.producer]);
    }

    fn sale(kit: &Kit) -> crate::enterprise::entities::contract::Contract {
        kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        )
    }

    fn renumber(id: Uuid, number: Option<&str>) -> UpdateContractRequest {
        UpdateContractRequest {
            number: Some(number.map(str::to_string)),
            ..request(id)
        }
    }

    #[tokio::test]
    async fn a_closed_contract_takes_a_new_number() {
        let kit = Kit::new();
        let mut closed = kit.numbered(sale(&kit), "004/2026");
        closed.close();
        kit.store.seed(|state| {
            state.contracts.retain(|stored| stored.id() != closed.id());
            state.contracts.push(closed.clone());
        });

        let updated = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["contract:update"]),
                renumber(closed.id(), Some(" CT-7781 ")),
            )
            .await
            .unwrap()
            .data
            .contract;

        assert_eq!(
            updated.number().map(ContractNumber::as_str),
            Some("CT-7781")
        );
        assert!(updated.closed_at().is_some());
        let action = &kit.store.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["number"], "004/2026");
        assert_eq!(action.after.as_ref().unwrap()["number"], "CT-7781");
        assert!(action.personal_fields.iter().all(|path| path != "/number"));
    }

    #[tokio::test]
    async fn a_number_cannot_be_cleared_nor_empty_long_or_broken() {
        let kit = Kit::new();
        let contract = kit.numbered(sale(&kit), "004/2026");
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let long = "1".repeat(31);
        for number in [None, Some(""), Some(long.as_str()), Some("004\u{7}2026")] {
            assert!(
                matches!(
                    usecase
                        .handle(&kit.owner(), renumber(contract.id(), number))
                        .await,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "number",
                        ..
                    }))
                ),
                "{number:?}"
            );
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_contract_without_a_number_stays_without_one_on_null() {
        let kit = Kit::new();
        let legacy = sale(&kit);

        let unchanged = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), renumber(legacy.id(), None))
            .await
            .unwrap();

        assert_eq!(unchanged.data.contract.number(), None);
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_number_another_contract_of_the_kind_has_is_in_use() {
        let kit = Kit::new();
        kit.numbered(sale(&kit), "004/2026");
        let other = kit.numbered(sale(&kit), "005/2026");
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let taken = usecase
            .handle(&kit.owner(), renumber(other.id(), Some(" 004/2026 ")))
            .await;
        let unchanged = usecase
            .handle(&kit.owner(), renumber(other.id(), Some("005/2026")))
            .await
            .unwrap();
        let other_kind = usecase
            .handle(&kit.owner(), renumber(purchase.id(), Some("004/2026")))
            .await
            .unwrap();

        assert!(matches!(
            taken,
            Err(UseCaseError::Conflict { code: "contract_number_in_use", message })
                if message == "Já existe um contrato de venda com o número 004/2026."
        ));
        assert_eq!(
            unchanged.data.contract.number().map(ContractNumber::as_str),
            Some("005/2026")
        );
        assert_eq!(
            other_kind
                .data
                .contract
                .number()
                .map(ContractNumber::as_str),
            Some("004/2026")
        );
        assert_eq!(kit.store.action_names(), ["finance.contract.update"]);
    }

    #[tokio::test]
    async fn a_contract_may_change_the_case_of_its_own_number() {
        let kit = Kit::new();
        let contract = kit.numbered(sale(&kit), "ct-7781");

        let updated = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), renumber(contract.id(), Some("CT-7781")))
            .await
            .unwrap();

        assert_eq!(
            updated.data.contract.number().map(ContractNumber::as_str),
            Some("CT-7781")
        );
    }

    #[tokio::test]
    async fn a_removed_contracts_number_may_be_taken_by_an_update() {
        let kit = Kit::new();
        let mut removed = kit.numbered(sale(&kit), "004/2026");
        removed.remove();
        kit.store.seed(|state| {
            state.contracts.retain(|stored| stored.id() != removed.id());
            state.contracts.push(removed.clone());
        });
        let live = sale(&kit);

        let updated = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), renumber(live.id(), Some("004/2026")))
            .await
            .unwrap();

        assert_eq!(
            updated.data.contract.number().map(ContractNumber::as_str),
            Some("004/2026")
        );
    }

    #[tokio::test]
    async fn the_number_changes_after_a_fixation_while_the_terms_stay_locked() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let fixation = Fixation::new(
            kit.company_id,
            contract.id(),
            sacks(100),
            13_000,
            date("2026-03-10"),
        )
        .unwrap();
        kit.store.seed(|state| state.fixations.push(fixation));
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let renumbered = usecase
            .handle(&kit.owner(), renumber(contract.id(), Some("CT-7781")))
            .await
            .unwrap();
        let locked = usecase
            .handle(
                &kit.owner(),
                UpdateContractRequest {
                    pricing: Some("fixed".to_string()),
                    price_per_sack: Some(Some(6_500)),
                    payment_modality: Some("on_delivery".to_string()),
                    payment_term_days: Some(None),
                    ..request(contract.id())
                },
            )
            .await;

        assert_eq!(
            renumbered
                .data
                .contract
                .number()
                .map(ContractNumber::as_str),
            Some("CT-7781")
        );
        assert!(matches!(
            locked,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_in_use",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_numbers_of_another_company_do_not_collide_in_an_update() {
        let kit = Kit::new();
        kit.contract_of_another_company(ContractKind::Sale, Some("CT-7781"));
        let own = sale(&kit);

        let updated = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), renumber(own.id(), Some("ct-7781")))
            .await
            .unwrap();

        assert_eq!(
            updated.data.contract.number().map(ContractNumber::as_str),
            Some("ct-7781")
        );
    }

    #[tokio::test]
    async fn a_contract_of_another_company_is_not_found_by_number_in_the_same_store() {
        let kit = Kit::new();
        let foreign = kit.contract_of_another_company(ContractKind::Sale, Some("CT-7781"));

        let result = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), renumber(foreign.id(), Some("CT-9")))
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("contract"))));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_number_typed_in_the_system_format_moves_the_next_suggestion_and_another_does_not() {
        use chrono::Datelike;

        use crate::application::usecases::contract::next_number::{
            NextContractNumberRequest, NextContractNumberUseCase,
        };
        use crate::enterprise::value_objects::calendar::today;

        let kit = Kit::new();
        let year = today().year();
        let legacy = sale(&kit);
        let buyers = sale(&kit);
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let next = || async {
            NextContractNumberUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.owner(),
                    NextContractNumberRequest {
                        kind: "sale".to_string(),
                    },
                )
                .await
                .unwrap()
                .data
                .as_str()
                .to_string()
        };
        assert_eq!(next().await, format!("001/{year}"));

        usecase
            .handle(&kit.owner(), renumber(buyers.id(), Some("CT-7781")))
            .await
            .unwrap();
        let after_buyers = next().await;
        usecase
            .handle(
                &kit.owner(),
                renumber(legacy.id(), Some(&format!("003/{year}"))),
            )
            .await
            .unwrap();
        let after_typed = next().await;

        assert_eq!(after_buyers, format!("001/{year}"));
        assert_eq!(after_typed, format!("004/{year}"));
    }

    #[tokio::test]
    async fn a_contract_without_a_number_refuses_an_empty_or_broken_one() {
        let kit = Kit::new();
        let legacy = sale(&kit);
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let long = "1".repeat(31);
        for number in ["", "   ", long.as_str(), "004\n2026"] {
            assert!(
                matches!(
                    usecase
                        .handle(&kit.owner(), renumber(legacy.id(), Some(number)))
                        .await,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "number",
                        ..
                    }))
                ),
                "{number:?}"
            );
        }
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn giving_a_number_to_a_contract_without_one_audits_it_from_null_and_marks_nothing_personal()
     {
        let kit = Kit::new();
        let legacy = sale(&kit);

        UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["contract:update"]),
                renumber(legacy.id(), Some("004/2026")),
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "finance.contract.update");
        assert!(action.before.as_ref().unwrap()["number"].is_null());
        assert_eq!(action.after.as_ref().unwrap()["number"], "004/2026");
        assert!(action.personal_fields.iter().all(|path| path != "/number"));
        assert_eq!(action.subject_ids, [kit.buyer]);
        assert!(kit.store.events().is_empty());
    }

    mod quality {
        use super::*;
        use crate::application::usecases::quality_standard::testing::{
            maximum, seed_standard, soybean_standard, text,
        };
        use crate::enterprise::entities::contract::Contract;
        use crate::enterprise::entities::quality_standard::QualityItems;

        fn usecase(kit: &Kit) -> UpdateContractUseCase {
            UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        }

        fn sale_contract(kit: &Kit) -> Contract {
            kit.contract(
                ContractKind::Sale,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            )
        }

        fn with_items(kit: &Kit, contract: &Contract, inputs: &[QualityItemInput]) -> QualityItems {
            let items = quality_items(CONTRACT_FIELD, inputs).unwrap();
            let quality = ContractQuality::new(contract, items.clone()).unwrap();
            kit.store
                .seed(|state| state.contract_qualities.push(quality));
            items
        }

        fn items_request(id: Uuid, inputs: Vec<QualityItemInput>) -> UpdateContractRequest {
            UpdateContractRequest {
                quality_items: Some(inputs),
                ..request(id)
            }
        }

        fn umidade(items: &QualityItems) -> Option<String> {
            items
                .items()
                .iter()
                .find(|item| item.name() == "Umidade")
                .and_then(|item| item.limit().max_value())
                .map(|value| value.to_string())
        }

        fn stored_items(kit: &Kit, contract_id: Uuid) -> QualityItems {
            kit.store
                .state()
                .contract_qualities
                .iter()
                .find(|quality| quality.contract_id() == contract_id)
                .map(|quality| quality.items().clone())
                .unwrap_or_default()
        }

        fn changed_umidade() -> Vec<QualityItemInput> {
            let mut inputs = soybean_standard();
            inputs[0] = maximum("Umidade", "13.00", "percent");
            inputs
        }

        #[tokio::test]
        async fn changes_the_contract_items_and_keeps_the_company_standard() {
            let kit = Kit::new();
            let standard = seed_standard(&kit, kit.soybean.id, &soybean_standard());
            let contract = sale_contract(&kit);
            with_items(&kit, &contract, &soybean_standard());

            let response = usecase(&kit)
                .handle(
                    &kit.member(&["contract:update"]),
                    items_request(contract.id(), changed_umidade()),
                )
                .await
                .unwrap();

            assert_eq!(umidade(&response.data.quality_items).as_deref(), Some("13"));
            assert_eq!(
                umidade(&stored_items(&kit, contract.id())).as_deref(),
                Some("13")
            );
            assert_eq!(umidade(standard.items()).as_deref(), Some("14"));
            assert_eq!(kit.store.state().quality_standards, [standard]);
            let stored = kit.store.state().contracts[0].clone();
            assert_eq!(stored.version(), contract.version() + 1);
        }

        #[tokio::test]
        async fn the_change_is_in_the_contract_audit_with_names_and_texts_marked() {
            let kit = Kit::new();
            let contract = kit.noted(sale_contract(&kit), "Entrega no porto");
            with_items(&kit, &contract, &soybean_standard());

            usecase(&kit)
                .handle(
                    &kit.owner(),
                    items_request(contract.id(), changed_umidade()),
                )
                .await
                .unwrap();

            let action = &kit.store.actions()[0];
            assert_eq!(action.action, "finance.contract.update");
            assert_eq!(action.entity_id, contract.id());
            assert_eq!(
                action.before.as_ref().unwrap()["quality_items"][0]["max_value"],
                "14"
            );
            assert_eq!(
                action.after.as_ref().unwrap()["quality_items"][0]["max_value"],
                "13"
            );
            assert_eq!(action.subject_ids, [kit.buyer]);
            assert_typed_text_is_personal(
                action,
                &[
                    "Umidade",
                    "Insetos vivos",
                    "Tipo de produto",
                    "Declarado Intacta",
                ],
            );
        }

        #[tokio::test]
        async fn a_contract_from_before_the_feature_gets_its_first_items() {
            let kit = Kit::new();
            let contract = sale_contract(&kit);

            let response = usecase(&kit)
                .handle(
                    &kit.owner(),
                    items_request(
                        contract.id(),
                        vec![text("Tipo de produto", "Declarado Intacta")],
                    ),
                )
                .await
                .unwrap();

            assert_eq!(response.data.quality_items.len(), 1);
            assert_eq!(stored_items(&kit, contract.id()).len(), 1);
        }

        #[tokio::test]
        async fn an_empty_list_removes_the_contract_items() {
            let kit = Kit::new();
            let contract = sale_contract(&kit);
            with_items(&kit, &contract, &soybean_standard());

            let response = usecase(&kit)
                .handle(&kit.owner(), items_request(contract.id(), vec![]))
                .await
                .unwrap();

            assert!(response.data.quality_items.is_empty());
            assert!(kit.store.state().contract_qualities.is_empty());
        }

        #[tokio::test]
        async fn the_same_items_change_nothing() {
            let kit = Kit::new();
            let contract = sale_contract(&kit);
            with_items(&kit, &contract, &soybean_standard());

            let response = usecase(&kit)
                .handle(
                    &kit.owner(),
                    items_request(contract.id(), soybean_standard()),
                )
                .await
                .unwrap();

            assert_eq!(response.data.quality_items.len(), 5);
            assert_eq!(kit.store.commits(), 0);
        }

        #[tokio::test]
        async fn an_open_contract_with_deliveries_changes_its_items() {
            let kit = Kit::new();
            let contract = sale_contract(&kit);
            let mut delivered = kit.sale(kit.buyer, 100, "2026-03-10T12:00:00Z");
            delivered
                .price_by_fixed_contract(contract.id(), 6_500)
                .unwrap();
            kit.store_sale(&delivered);

            let response = usecase(&kit)
                .handle(
                    &kit.owner(),
                    items_request(contract.id(), changed_umidade()),
                )
                .await
                .unwrap();

            assert_eq!(response.data.figures.delivered, sacks(100));
            assert_eq!(umidade(&response.data.quality_items).as_deref(), Some("13"));
        }

        #[tokio::test]
        async fn a_closed_contract_refuses_other_items_and_accepts_the_same_ones() {
            let kit = Kit::new();
            let mut contract = sale_contract(&kit);
            with_items(&kit, &contract, &soybean_standard());
            contract.close();
            kit.store.seed(|state| {
                state
                    .contracts
                    .retain(|stored| stored.id() != contract.id());
                state.contracts.push(contract.clone());
            });

            let refused = usecase(&kit)
                .handle(
                    &kit.owner(),
                    items_request(contract.id(), changed_umidade()),
                )
                .await;
            let same = usecase(&kit)
                .handle(
                    &kit.owner(),
                    items_request(contract.id(), soybean_standard()),
                )
                .await;

            assert!(matches!(
                refused,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "contract_closed",
                    ..
                }))
            ));
            assert!(same.is_ok());
            assert_eq!(kit.store.commits(), 0);
            assert_eq!(
                umidade(&stored_items(&kit, contract.id())).as_deref(),
                Some("14")
            );
        }

        #[tokio::test]
        async fn a_purchase_contract_refuses_quality_items() {
            let kit = Kit::new();
            let contract = kit.contract(
                ContractKind::Purchase,
                500,
                Pricing::Fixed(6_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );

            assert!(matches!(
                usecase(&kit)
                    .handle(&kit.owner(), items_request(contract.id(), soybean_standard()))
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "quality_items",
                    message,
                })) if message == "Só contratos de venda têm padrão de classificação."
            ));
        }

        #[tokio::test]
        async fn invalid_items_are_refused_on_quality_items() {
            let kit = Kit::new();
            let contract = sale_contract(&kit);

            assert!(matches!(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        items_request(
                            contract.id(),
                            vec![maximum("Umidade", "14", "percent"), text("UMIDADE", "x")]
                        )
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "quality_items",
                    message,
                })) if message == "Este item já está no padrão."
            ));
        }

        #[tokio::test]
        async fn an_update_without_items_keeps_them_and_leaves_them_out_of_the_audit() {
            let kit = Kit::new();
            let contract = sale_contract(&kit);
            let items = with_items(&kit, &contract, &soybean_standard());

            let response = usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        notes: Some(Some("Entrega no porto".to_string())),
                        ..request(contract.id())
                    },
                )
                .await
                .unwrap();

            assert_eq!(response.data.quality_items, items);
            assert_eq!(stored_items(&kit, contract.id()), items);
            let action = &kit.store.actions()[0];
            assert!(
                action
                    .before
                    .as_ref()
                    .unwrap()
                    .get("quality_items")
                    .is_none()
            );
            assert!(
                action
                    .after
                    .as_ref()
                    .unwrap()
                    .get("quality_items")
                    .is_none()
            );
            assert_eq!(action.personal_fields, ["/notes"]);
        }

        #[tokio::test]
        async fn items_and_notes_change_together_in_one_audited_update() {
            let kit = Kit::new();
            let contract = sale_contract(&kit);
            with_items(&kit, &contract, &soybean_standard());

            let response = usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        notes: Some(Some("Entrega no porto".to_string())),
                        ..items_request(contract.id(), changed_umidade())
                    },
                )
                .await
                .unwrap();

            assert_eq!(response.data.contract.notes(), Some("Entrega no porto"));
            assert_eq!(umidade(&response.data.quality_items).as_deref(), Some("13"));
            assert_eq!(kit.store.commits(), 1);
            assert_eq!(kit.store.action_names(), ["finance.contract.update"]);
            let action = &kit.store.actions()[0];
            assert_eq!(action.after.as_ref().unwrap()["notes"], "Entrega no porto");
            assert_eq!(
                action.after.as_ref().unwrap()["quality_items"][0]["max_value"],
                "13"
            );
            assert_typed_text_is_personal(
                action,
                &[
                    "Entrega no porto",
                    "Umidade",
                    "Tipo de produto",
                    "Declarado Intacta",
                ],
            );
        }

        #[tokio::test]
        async fn the_same_items_in_another_order_are_a_change() {
            let kit = Kit::new();
            let contract = sale_contract(&kit);
            with_items(&kit, &contract, &soybean_standard());
            let mut reordered = soybean_standard();
            reordered.reverse();

            let response = usecase(&kit)
                .handle(&kit.owner(), items_request(contract.id(), reordered))
                .await
                .unwrap();

            let listed: Vec<(i16, &str)> = response
                .data
                .quality_items
                .items()
                .iter()
                .map(|item| (item.position(), item.name()))
                .collect();
            assert_eq!(
                listed,
                [
                    (1, "Tipo de produto"),
                    (2, "Insetos vivos"),
                    (3, "Ardidos e avariados (total)"),
                    (4, "Matérias estranhas e impurezas"),
                    (5, "Umidade"),
                ]
            );
            assert_eq!(kit.store.commits(), 1);
        }

        #[tokio::test]
        async fn removing_the_items_audits_the_old_ones_and_an_empty_list_after() {
            let kit = Kit::new();
            let contract = kit.noted(sale_contract(&kit), "Entrega no porto");
            with_items(&kit, &contract, &soybean_standard());

            usecase(&kit)
                .handle(&kit.owner(), items_request(contract.id(), vec![]))
                .await
                .unwrap();

            let action = &kit.store.actions()[0];
            assert_eq!(
                action.before.as_ref().unwrap()["quality_items"]
                    .as_array()
                    .map(Vec::len),
                Some(5)
            );
            assert_eq!(
                action.after.as_ref().unwrap()["quality_items"],
                serde_json::json!([])
            );
            assert_typed_text_is_personal(
                action,
                &[
                    "Umidade",
                    "Insetos vivos",
                    "Tipo de produto",
                    "Declarado Intacta",
                ],
            );
        }

        #[tokio::test]
        async fn the_items_change_publishes_no_event_and_leaves_other_contracts_alone() {
            let kit = Kit::new();
            let contract = sale_contract(&kit);
            let other = sale_contract(&kit);
            with_items(&kit, &contract, &soybean_standard());
            let other_items = with_items(&kit, &other, &soybean_standard());

            usecase(&kit)
                .handle(
                    &kit.owner(),
                    items_request(contract.id(), changed_umidade()),
                )
                .await
                .unwrap();

            assert!(kit.store.events().is_empty());
            assert_eq!(stored_items(&kit, other.id()), other_items);
            assert_eq!(
                umidade(&stored_items(&kit, contract.id())).as_deref(),
                Some("13")
            );
        }

        #[tokio::test]
        async fn changing_the_items_requires_contract_update() {
            let kit = Kit::new();
            let contract = sale_contract(&kit);

            assert!(matches!(
                usecase(&kit)
                    .handle(
                        &kit.member(&["quality_standard:update", "contract:read"]),
                        items_request(contract.id(), soybean_standard())
                    )
                    .await,
                Err(UseCaseError::Forbidden("contract:update"))
            ));
        }

        #[tokio::test]
        async fn a_contract_of_another_company_is_not_found() {
            let kit = Kit::new();
            let foreign = kit.contract_of_another_company(ContractKind::Sale, None);

            assert!(matches!(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        items_request(foreign.id(), soybean_standard())
                    )
                    .await,
                Err(UseCaseError::NotFound("contract"))
            ));
            assert!(kit.store.state().contract_qualities.is_empty());
        }
    }
}
