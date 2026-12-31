use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, owe, view};
use super::register::check_harvest;
use super::{
    CONTRACTS_BY_VALUE_OPEN, IN_USE, contract_by_value_unavailable, contract_json,
    detail_label_ids, ensure_number_free,
};
use crate::application::repositories::traits::unit_of_work::{Changes, ContractTolerance, Stored};
use crate::application::usecases::barter::{barter_value, check_barter};
use crate::application::usecases::brokerage::{
    Book, BrokeragePatch, Leftover, NO_LEFTOVER, books_json, brokers, change_brokerage,
    linked_refusal, with_brokerage, write_books,
};
use crate::application::usecases::partner_contract::require_member;
use crate::application::usecases::quality_standard::{
    QualityItemInput, items_json, personal_paths, quality_items,
};
use crate::application::usecases::{
    Labels, Ports, Repositories, find_product, invalid, load_labels, require_partners, rule,
};
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::contract::{Contract, quantity_or_value};
use crate::enterprise::entities::quality_standard::{CONTRACT_FIELD, ContractQuality};
use crate::enterprise::entities::settlement::reversal_reason;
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
    /// Cents, instead of `quantity`: a contract by value.
    pub agreed_value: Option<i64>,
    pub pricing: Option<String>,
    pub price_per_sack: Option<Option<i64>>,
    pub premium: Option<Option<i64>>,
    pub payment_modality: Option<String>,
    pub harvest_id: Option<Uuid>,
    pub quality_items: Option<Vec<QualityItemInput>>,
    pub brokerage: Option<BrokeragePatch>,
    pub barter_purchase_ids: Option<Vec<Uuid>>,
    pub additional_buyer_ids: Option<Vec<Uuid>>,
}

pub struct UpdateContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct UpdateContractUseCase {
    repositories: Repositories,
    ports: Ports,
    by_value_open: bool,
    leftover: Option<(Leftover, String)>,
}

impl UpdateContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            by_value_open: CONTRACTS_BY_VALUE_OPEN,
            leftover: None,
        }
    }

    /// What a paid broker who leaves keeps, and why the rest is not owed to him.
    pub fn with_broker_leftover(mut self, leftover: Option<(Leftover, String)>) -> Self {
        self.leftover = leftover;
        self
    }

    #[cfg(test)]
    pub fn without_by_value(mut self) -> Self {
        self.by_value_open = false;
        self
    }

    /// The value is never below what was delivered, and a linked contract keeps its quantity.
    async fn check_value(
        &self,
        stored: &Contract,
        covered: i64,
        agreed_value: i64,
    ) -> Result<(), UseCaseError> {
        if stored.agreed_value().is_none() {
            if covered > 0 {
                return Err(rule(
                    "contract_linked",
                    "Um contrato ligado a outros não pode passar a ser por valor.",
                ));
            }
            return Ok(());
        }
        let delivered = self
            .repositories
            .contracts
            .totals(stored.company_id(), &[stored.id()])
            .await?
            .get(&stored.id())
            .map_or(0, |totals| totals.delivered_value);
        if agreed_value < delivered {
            return Err(rule(
                "contract_quantity_below_used",
                "O valor não pode ficar abaixo do que já foi entregue.",
            ));
        }
        Ok(())
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateContractRequest,
    ) -> Result<UpdateContractResponse, UseCaseError> {
        actor.require("contract:update")?;
        request
            .price_per_sack
            .flatten()
            .map(|price| capped_money("price_per_sack", price))
            .transpose()?;
        request
            .premium
            .flatten()
            .map(|premium| capped_money("premium", premium))
            .transpose()?;
        request
            .agreed_value
            .map(|value| capped_money("agreed_value", value))
            .transpose()?;
        if request.quantity.is_some() && request.agreed_value.is_some() {
            return Err(quantity_or_value().into());
        }

        let stored = self
            .repositories
            .contracts
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        if !self.by_value_open
            && (stored.agreed_value().is_some() || request.agreed_value.is_some())
        {
            return Err(contract_by_value_unavailable());
        }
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
            if stored.quantity().is_some() && quantity < used {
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
        if request.barter_purchase_ids.is_some() {
            contract.set_barter(Vec::new())?;
        }
        if request.additional_buyer_ids.is_some() {
            contract.set_additional_buyers(Vec::new())?;
        }
        if let Some(agreed_value) = request.agreed_value {
            contract.set_agreed_value(agreed_value)?;
            self.check_value(&stored, current.figures.covered, agreed_value)
                .await?;
        }
        if contract.agreed_value() != stored.agreed_value() {
            stored.check_open()?;
        }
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
        if let Some(ids) = request.barter_purchase_ids {
            contract.set_barter(ids)?;
        }
        if let Some(ids) = request.additional_buyer_ids {
            contract.set_additional_buyers(ids)?;
        }
        let added_buyers: Vec<Uuid> = contract
            .additional_buyer_ids()
            .iter()
            .filter(|id| !stored.additional_buyer_ids().contains(id))
            .copied()
            .collect();
        let removed_buyers: Vec<Uuid> = stored
            .additional_buyer_ids()
            .iter()
            .filter(|id| !contract.additional_buyer_ids().contains(id))
            .copied()
            .collect();
        require_partners(&self.ports, actor.company_id(), &added_buyers).await?;
        if !removed_buyers.is_empty() {
            let delivered = self
                .repositories
                .contracts
                .sale_buyers(actor.company_id(), contract.id())
                .await?;
            if removed_buyers.iter().any(|id| delivered.contains(id)) {
                return Err(rule(
                    "contract_buyer_in_use",
                    "Este comprador já tem entregas neste contrato.",
                ));
            }
        }
        let barter_change = contract.barter_purchase_ids() != stored.barter_purchase_ids();
        if barter_change {
            check_barter(&self.repositories, &contract).await?;
        } else if !contract.barter_purchase_ids().is_empty()
            && contract.quantity() != stored.quantity()
            && contract
                .check_barter_quantity(barter_value(&self.repositories, &contract).await?)
                .is_err()
        {
            return Err(rule(
                "contract_quantity_below_used",
                "A quantidade não pode ficar abaixo do que já foi entregue, fixado ou ligado.",
            ));
        } else if !contract.barter_purchase_ids().is_empty()
            && contract.pricing() != stored.pricing()
        {
            contract.check_barter_quantity(barter_value(&self.repositories, &contract).await?)?;
        }
        let other_basis = contract.agreed_value().is_some() != stored.agreed_value().is_some();
        let commercial_change = barter_change
            || other_basis
            || contract.pricing() != stored.pricing()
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

        let leftover = match &self.leftover {
            Some((leftover, reason)) => {
                require_member(actor, "contract:update")?;
                if request.brokerage.is_none() {
                    return Err(invalid("brokerage_leftover", NO_LEFTOVER));
                }
                Some((*leftover, reversal_reason(reason)?))
            }
            None => None,
        };

        let books = match &request.brokerage {
            Some(patch) => {
                change_brokerage(
                    &self.repositories,
                    &self.ports,
                    actor,
                    &stored,
                    patch,
                    leftover.as_ref().map(|(leftover, _)| *leftover),
                )
                .await?
            }
            None => Vec::new(),
        };

        let mut data = if contract == stored && quality.is_none() && books.is_empty() {
            current
        } else {
            let before_brokerage = current.brokerage.as_ref();
            let after_brokerage: Option<&Brokerage> = if books.is_empty() {
                before_brokerage
            } else {
                books
                    .iter()
                    .find(|book| book.is_live())
                    .map(Book::brokerage)
            };
            let mut before = with_brokerage(contract_json(&stored), before_brokerage);
            let mut after = with_brokerage(contract_json(&contract), after_brokerage);
            let mut personal = vec!["/notes".to_string()];
            if let Some(quality) = &quality {
                before["quality_items"] = items_json(&current.quality_items);
                after["quality_items"] = items_json(quality.items());
                personal.extend(personal_paths(
                    "/quality_items",
                    &[&current.quality_items, quality.items()],
                ));
            }
            if !books.is_empty() {
                after["brokerage_changes"] = books_json(&books);
            }
            if let Some((leftover, reason)) = &leftover {
                after["brokerage_leftover"] = json!({
                    "keeps": leftover.keeps,
                    "passes": leftover.passes,
                    "reason": reason,
                });
                personal.push("/brokerage_leftover/reason".to_string());
            }
            if other_basis && let Some(stamp) = current.tolerated {
                before["tolerated_at"] = json!(stamp.at);
                after["tolerated_at"] = json!(null);
            }
            let mut subjects = vec![contract.partner_id()];
            subjects.extend(added_buyers.iter().copied());
            subjects.extend(removed_buyers.iter().copied());
            subjects.extend(before_brokerage.map(Brokerage::broker_id));
            subjects.extend(brokers(&books));
            subjects.sort();
            subjects.dedup();
            let action =
                ActionPerformed::new(actor, "finance.contract.update", "contract", contract.id())
                    .before(before)
                    .after(after)
                    .personal_fields(personal)
                    .read_permission("contract:read")
                    .subject_ids(subjects);
            let mut changes = Changes::audited(action);
            if other_basis {
                changes.tolerances.push(ContractTolerance {
                    company_id: contract.company_id(),
                    contract_id: contract.id(),
                    tolerated: None,
                });
            }
            if contract == stored {
                changes.touched_contracts.push(stored.clone());
            } else {
                changes.contracts.push(Stored::Changed(contract.clone()));
            }
            changes.contract_qualities.extend(quality);
            write_books(&books, &mut changes);
            changes
                .periods
                .extend(books.iter().flat_map(Book::touched_months));
            self.repositories
                .unit_of_work
                .commit(changes)
                .await
                .map_err(linked_refusal("contract_in_use"))?;
            let saved = self
                .repositories
                .contracts
                .find(actor.company_id(), contract.id())
                .await?
                .ok_or(UseCaseError::NotFound("contract"))?;
            view(&self.repositories, actor.company_id(), saved).await?
        };
        owe(&self.repositories, actor, std::slice::from_mut(&mut data)).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            detail_label_ids(actor, &data),
        )
        .await?;
        Ok(UpdateContractResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use crate::application::usecases::brokerage::{
        AppliesTo, BROKER_CHOICE_REQUIRED, LEFTOVER_NEEDS_BILLS, LEFTOVER_ON_SCREEN,
        LEFTOVER_REQUIRED, ONLY_NEW_LOADS, PREVIOUS_DUE_ON_REQUIRED,
    };
    use shared_kernel::Actor;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{
        Kit, assert_typed_text_is_personal, assert_typed_text_sits_on_personal_paths, date, sacks,
    };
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
            agreed_value: None,
            pricing: None,
            price_per_sack: None,
            premium: None,
            payment_modality: None,
            harvest_id: None,
            quality_items: None,
            brokerage: None,
            barter_purchase_ids: None,
            additional_buyer_ids: None,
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
    async fn switched_off_a_contract_by_value_is_not_updated() {
        let kit = Kit::new();
        let contract = kit
            .contract(
                ContractKind::Sale,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            )
            .by_value(10_000_000);
        kit.store
            .seed(|state| state.contracts = vec![contract.clone()]);
        let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .without_by_value();

        for request in [
            UpdateContractRequest {
                quantity: Some(sacks(500)),
                ..request(contract.id())
            },
            UpdateContractRequest {
                notes: Some(Some("Nº 123".to_string())),
                ..request(contract.id())
            },
        ] {
            assert!(matches!(
                usecase.handle(&kit.owner(), request).await,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "contract_by_value_unavailable",
                    ..
                }))
            ));
        }
        assert!(kit.store.action_names().is_empty());
    }

    #[tokio::test]
    async fn a_contract_never_changes_to_the_board_price() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnDelivery,
            None,
            None,
        );

        assert!(matches!(
            UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        pricing: Some("board_price".to_string()),
                        ..request(contract.id())
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "pricing",
                ..
            }))
        ));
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
                purchased_at: None,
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
            assert_eq!(updated.contract.quantity(), Some(exactly));
            assert_eq!(updated.figures.uncovered, Some(0));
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
        assert_eq!(unchanged.data.contract.quantity(), Some(sacks(500)));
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
                .price_by_fixed_contract(contract.id(), 6_500, None)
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

    mod brokerage {
        use super::*;
        use crate::application::usecases::brokerage::{BrokerageInput, RateInput, RateValueInput};
        use crate::application::usecases::contract::close::{
            CloseContractRequest, CloseContractUseCase,
        };
        use crate::application::usecases::contract::register::{
            RegisterContractRequest, RegisterContractUseCase,
        };
        use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
        use crate::enterprise::entities::brokerage::Brokerage;
        use crate::enterprise::entities::commission::Commission;
        use crate::enterprise::entities::contract::Contract;
        use crate::enterprise::value_objects::broker_leftover::BrokerLeftover;
        use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;

        fn per_sack(cents: i64) -> Option<RateInput> {
            Some(RateInput {
                kind: "per_sack".to_string(),
                value: Some(RateValueInput::Cents(cents)),
            })
        }

        fn fixed(cents: i64) -> Option<RateInput> {
            Some(RateInput {
                kind: "fixed".to_string(),
                value: Some(RateValueInput::Cents(cents)),
            })
        }

        fn set(input: BrokerageInput) -> Option<BrokeragePatch> {
            Some(BrokeragePatch::Set(input))
        }

        async fn change(
            kit: &Kit,
            contract: &Contract,
            brokerage: Option<BrokeragePatch>,
        ) -> Result<UpdateContractResponse, UseCaseError> {
            UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        brokerage,
                        ..request(contract.id())
                    },
                )
                .await
        }

        async fn change_keeping(
            kit: &Kit,
            actor: &Actor,
            contract: &Contract,
            brokerage: Option<BrokeragePatch>,
            keeps: Option<i64>,
        ) -> Result<UpdateContractResponse, UseCaseError> {
            leaving(kit, actor, contract, brokerage, keeps, None).await
        }

        async fn leaving(
            kit: &Kit,
            actor: &Actor,
            contract: &Contract,
            brokerage: Option<BrokeragePatch>,
            keeps: Option<i64>,
            passes: Option<i64>,
        ) -> Result<UpdateContractResponse, UseCaseError> {
            UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .with_broker_leftover(
                    keeps.map(|keeps| (Leftover { keeps, passes }, "Saiu".to_string())),
                )
                .handle(
                    actor,
                    UpdateContractRequest {
                        brokerage,
                        ..request(contract.id())
                    },
                )
                .await
        }

        /// A fixed amount of R$ 500,00 with R$ 300,00 paid, and another partner to replace him.
        async fn partly_paid(kit: &Kit) -> (Contract, Brokerage, Uuid) {
            let contract = fixed_contract(kit).await;
            let brokerage = current(kit).unwrap();
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 30_000);
            let other = Uuid::now_v7();
            kit.partners.set(kit.company_id, other, "Outro Corretor");
            (contract, brokerage, other)
        }

        fn replace_by(broker: Uuid, cents: i64) -> Option<BrokeragePatch> {
            set(BrokerageInput {
                broker_id: Some(broker),
                rate: fixed(cents),
                ..BrokerageInput::default()
            })
        }

        #[tokio::test]
        async fn replacing_a_broker_leaves_earlier_commissions_and_correcting_moves_them() {
            for (applies_to, brokerages) in [(AppliesTo::NewLoads, 2), (AppliesTo::Unpaid, 1)] {
                let kit = Kit::new();
                let contract = fixed_contract(&kit).await;
                let other = Uuid::now_v7();
                kit.partners.set(kit.company_id, other, "Outro Corretor");

                change(
                    &kit,
                    &contract,
                    set(BrokerageInput {
                        broker_id: Some(other),
                        rate: fixed(50_000),
                        applies_to: Some(applies_to),
                        ..BrokerageInput::default()
                    }),
                )
                .await
                .unwrap();

                assert_eq!(kit.store.state().brokerages.len(), brokerages);
                assert_eq!(current(&kit).unwrap().broker_id(), other);
            }
        }

        #[tokio::test]
        async fn what_is_left_of_a_partly_paid_commission_is_paid_dropped_or_passed_on() {
            for (keeps, new_amount) in [(50_000, 10_000), (30_000, 10_000), (30_000, 20_000)] {
                let kit = Kit::new();
                let (contract, brokerage, other) = partly_paid(&kit).await;

                change_keeping(
                    &kit,
                    &kit.owner(),
                    &contract,
                    replace_by(other, new_amount),
                    Some(keeps),
                )
                .await
                .unwrap();

                let old = kit.broker_payable(brokerage.id()).unwrap();
                assert_eq!((old.amount(), old.settled()), (keeps, 30_000));
                let next = current(&kit).unwrap();
                assert_eq!(kit.broker_payable(next.id()).unwrap().amount(), new_amount);
            }
        }

        #[tokio::test]
        async fn what_is_passed_on_of_a_fixed_amount_is_added_to_the_new_broker_s() {
            let kit = Kit::new();
            let (contract, brokerage, other) = partly_paid(&kit).await;

            leaving(
                &kit,
                &kit.owner(),
                &contract,
                replace_by(other, 10_000),
                Some(30_000),
                Some(20_000),
            )
            .await
            .unwrap();

            let old = brokerage_of(&kit, brokerage.id());
            assert_eq!(old.leftover(), Some(BrokerLeftover::Passed));
            assert_eq!(kit.broker_payable(old.id()).unwrap().amount(), 30_000);
            let next = current(&kit).unwrap();
            assert_eq!(kit.broker_payable(next.id()).unwrap().amount(), 30_000);
        }

        #[tokio::test]
        async fn a_partly_paid_commission_needs_an_explicit_choice_from_who_may_give_it() {
            let kit = Kit::new();
            let (contract, brokerage, other) = partly_paid(&kit).await;
            let assistant = Actor::assistant(
                None,
                Uuid::now_v7(),
                kit.company_id,
                true,
                Default::default(),
                shared_kernel::AssistantReach::Member,
                Uuid::now_v7(),
            );
            let key = |permissions: &[&str]| {
                Actor::integration(
                    None,
                    Uuid::now_v7(),
                    kit.company_id,
                    permissions.iter().map(ToString::to_string).collect(),
                )
            };

            for (actor, keeps, wanted) in [
                (kit.owner(), None, LEFTOVER_REQUIRED),
                (
                    key(&["contract:update", "title:read", "commission:read"]),
                    None,
                    LEFTOVER_REQUIRED,
                ),
                (
                    key(&["contract:update"]),
                    Some(50_000),
                    LEFTOVER_NEEDS_BILLS,
                ),
                (assistant, None, LEFTOVER_ON_SCREEN),
                (kit.member(&["contract:update"]), None, LEFTOVER_NEEDS_BILLS),
                (
                    kit.member(&["contract:update"]),
                    Some(50_000),
                    LEFTOVER_NEEDS_BILLS,
                ),
            ] {
                for patch in [replace_by(other, 10_000), Some(BrokeragePatch::Remove)] {
                    let result = change_keeping(&kit, &actor, &contract, patch, keeps).await;

                    match result {
                        Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                            assert_eq!(field, "brokerage_leftover");
                            assert_eq!(message, wanted);
                        }
                        other => panic!("expected {wanted}, got {:?}", other.err()),
                    }
                }
            }
            assert_eq!(kit.brokerages().len(), 1);
            assert_eq!(current(&kit).unwrap().id(), brokerage.id());
            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!((payable.amount(), payable.settled()), (50_000, 30_000));
        }

        /// Two loads at `rate`, with R$ 10,00 paid, and another partner to replace the broker.
        async fn partly_paid_by_load(
            kit: &Kit,
            rate: CommissionRate,
        ) -> (Contract, Brokerage, i64, Uuid) {
            let contract = kit.contract(
                ContractKind::Sale,
                2_000,
                Pricing::Fixed(13_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let brokerage = kit.brokerage(&contract, rate, Some("2026-06-30"));
            for day in ["2026-03-10T15:00:00Z", "2026-03-11T15:00:00Z"] {
                deliver(kit, &contract, day).await;
            }
            let bill = kit.broker_payable(brokerage.id()).unwrap();
            kit.pay(&bill, 1_000);
            (contract, brokerage, bill.amount(), another_broker(kit))
        }

        #[tokio::test]
        async fn a_partly_paid_per_sack_or_percentage_broker_is_replaced_and_keeps_what_he_earned()
        {
            for rate in [CommissionRate::PerSack(10), CommissionRate::Percentage(50)] {
                let kit = Kit::new();
                let (contract, brokerage, earned, other) = partly_paid_by_load(&kit, rate).await;

                change(
                    &kit,
                    &contract,
                    set(replacement(other, AppliesTo::NewLoads)),
                )
                .await
                .unwrap();

                let old = kit.broker_payable(brokerage.id()).unwrap();
                assert_eq!((old.amount(), old.settled()), (earned, 1_000));
                assert_eq!(brokerage_of(&kit, brokerage.id()).leftover(), None);
                assert_eq!(current(&kit).unwrap().broker_id(), other);
            }
        }

        #[tokio::test]
        async fn the_assistant_never_takes_out_a_paid_broker_who_still_has_to_receive() {
            for rate in [CommissionRate::PerSack(10), CommissionRate::Percentage(50)] {
                let kit = Kit::new();
                let (contract, brokerage, earned, other) = partly_paid_by_load(&kit, rate).await;
                let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
                let replaced = || set(replacement(other, AppliesTo::NewLoads));

                for patch in [replaced(), Some(BrokeragePatch::Remove)] {
                    let result = change_keeping(&kit, &assistant, &contract, patch, None).await;

                    let wanted = ("brokerage_leftover", LEFTOVER_ON_SCREEN.to_string());
                    assert_eq!(refused(result), wanted);
                }
                assert_eq!(kit.brokerages().len(), 1);

                let bill = kit.broker_payable(brokerage.id()).unwrap();
                kit.pay(&bill, earned - 1_000);
                change_keeping(&kit, &assistant, &contract, replaced(), None)
                    .await
                    .unwrap();
                assert_eq!(current(&kit).unwrap().broker_id(), other);
            }
        }

        #[tokio::test]
        async fn what_is_left_of_a_per_sack_or_percentage_broker_is_paid_dropped_or_passed_on() {
            for rate in [CommissionRate::PerSack(10), CommissionRate::Percentage(50)] {
                for (keeps, passes, leftover) in [
                    (None, None, None),
                    (Some(1_000), None, Some(BrokerLeftover::Dropped)),
                    (Some(1_000), Some(700), Some(BrokerLeftover::Passed)),
                ] {
                    let kit = Kit::new();
                    let (contract, brokerage, earned, other) =
                        partly_paid_by_load(&kit, rate).await;
                    let keeps = keeps.unwrap_or(earned);

                    leaving(
                        &kit,
                        &kit.owner(),
                        &contract,
                        set(replacement(other, AppliesTo::NewLoads)),
                        Some(keeps),
                        passes,
                    )
                    .await
                    .unwrap();

                    let old = kit.broker_payable(brokerage.id()).unwrap();
                    assert_eq!((old.amount(), old.settled()), (keeps, 1_000));
                    assert_eq!(brokerage_of(&kit, brokerage.id()).leftover(), leftover);
                    let next = current(&kit).unwrap();
                    assert_eq!((next.broker_id(), next.rate()), (other, rate));
                    let received = kit.broker_payable(next.id()).map(|bill| bill.amount());
                    assert_eq!(received, passes);
                    let of = |brokerage_id: Uuid| -> i64 {
                        kit.commissions()
                            .iter()
                            .filter(|commission| commission.brokerage_id() == brokerage_id)
                            .map(Commission::counted)
                            .sum()
                    };
                    assert_eq!(of(brokerage.id()), keeps);
                    assert_eq!(of(next.id()), passes.unwrap_or(0));
                }
            }
        }

        #[tokio::test]
        async fn what_he_keeps_and_what_is_passed_on_stay_within_what_he_earned() {
            let kit = Kit::new();
            let (contract, brokerage, earned, other) =
                partly_paid_by_load(&kit, CommissionRate::PerSack(10)).await;
            let replaced = || set(replacement(other, AppliesTo::NewLoads));
            let removed = || Some(BrokeragePatch::Remove);

            for (patch, keeps, passes, wanted) in [
                (replaced(), 999, None, "keeps"),
                (replaced(), earned + 1, None, "keeps"),
                (replaced(), 1_000, Some(0), "passes"),
                (replaced(), 1_000, Some(earned - 999), "passes"),
                (replaced(), earned, Some(1), "passes"),
                (removed(), 1_000, Some(500), "passes"),
            ] {
                let result =
                    leaving(&kit, &kit.owner(), &contract, patch, Some(keeps), passes).await;

                assert_eq!(refused(result).0, wanted, "{keeps} {passes:?}");
            }

            assert_eq!(kit.brokerages().len(), 1);
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), earned);
        }

        #[tokio::test]
        async fn dropping_the_rest_never_changes_a_commission_of_a_closed_month() {
            let kit = Kit::new();
            let (contract, brokerage, earned, other) =
                partly_paid_by_load(&kit, CommissionRate::PerSack(10)).await;
            kit.store.close_month(kit.company_id, date("2026-03-01"));
            let replaced = || set(replacement(other, AppliesTo::NewLoads));
            let owner = kit.owner();

            let result = change_keeping(&kit, &owner, &contract, replaced(), Some(1_000)).await;

            assert!(matches!(
                result,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
            ));
            change_keeping(&kit, &owner, &contract, replaced(), Some(earned))
                .await
                .unwrap();
            let old = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!((old.amount(), old.settled()), (earned, 1_000));
            assert_eq!(current(&kit).unwrap().broker_id(), other);
        }

        #[tokio::test]
        async fn what_was_passed_on_survives_every_later_rate_of_the_new_broker() {
            let kit = Kit::new();
            let (contract, _, _, other) =
                partly_paid_by_load(&kit, CommissionRate::PerSack(10)).await;
            leaving(
                &kit,
                &kit.owner(),
                &contract,
                set(replacement(other, AppliesTo::NewLoads)),
                Some(1_000),
                Some(700),
            )
            .await
            .unwrap();
            let next = current(&kit).unwrap().id();
            deliver_today(&kit, &contract).await;
            let bill = || kit.broker_payable(next).unwrap().amount();
            assert_eq!(bill(), 5_700);

            for (rate, wanted) in [
                (per_sack(12), 6_700),
                (fixed(40_000), 40_700),
                (fixed(700), 1_400),
                (fixed(30_000), 30_700),
                (per_sack(10), 5_700),
            ] {
                change(
                    &kit,
                    &contract,
                    set(BrokerageInput {
                        rate,
                        ..BrokerageInput::default()
                    }),
                )
                .await
                .unwrap();

                assert_eq!(bill(), wanted);
                assert_eq!(current(&kit).unwrap().id(), next);
            }
        }

        #[tokio::test]
        async fn a_load_entered_later_is_of_the_broker_of_its_day() {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);
            let other = another_broker(&kit);
            change(
                &kit,
                &contract,
                set(replacement(other, AppliesTo::NewLoads)),
            )
            .await
            .unwrap();
            kit.end_brokerage(brokerage.id(), "2026-04-01T15:00:00Z");

            deliver(&kit, &contract, "2026-03-31T15:00:00Z").await;
            deliver(&kit, &contract, "2026-04-01T15:00:00Z").await;

            let next = current(&kit).unwrap().id();
            let owners: Vec<Uuid> = kit
                .commissions()
                .iter()
                .map(Commission::brokerage_id)
                .collect();
            assert_eq!(owners, [brokerage.id(), brokerage.id(), next]);
            let old = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!((old.amount(), old.settled()), (10_000, 5_000));
            assert_eq!(kit.broker_payable(next).unwrap().amount(), 5_000);
        }

        #[tokio::test]
        async fn a_load_entered_later_follows_what_was_decided_when_its_broker_left() {
            for (passes, wanted) in [(None, None), (Some(700), Some(5_700))] {
                let kit = Kit::new();
                let (contract, brokerage, _, other) =
                    partly_paid_by_load(&kit, CommissionRate::PerSack(10)).await;
                leaving(
                    &kit,
                    &kit.owner(),
                    &contract,
                    set(replacement(other, AppliesTo::NewLoads)),
                    Some(1_000),
                    passes,
                )
                .await
                .unwrap();
                kit.end_brokerage(brokerage.id(), "2026-04-01T15:00:00Z");

                deliver(&kit, &contract, "2026-03-31T15:00:00Z").await;

                let next = current(&kit).unwrap().id();
                let received = kit.broker_payable(next).map(|bill| bill.amount());
                assert_eq!(received, wanted);
                assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 1_000);
            }
        }

        #[tokio::test]
        async fn a_new_rate_never_earns_again_a_load_whose_rest_was_dropped_or_passed_on() {
            for passes in [None, Some(700)] {
                let kit = Kit::new();
                let (contract, _, _, other) =
                    partly_paid_by_load(&kit, CommissionRate::PerSack(10)).await;
                leaving(
                    &kit,
                    &kit.owner(),
                    &contract,
                    set(BrokerageInput {
                        rate: fixed(40_000),
                        ..replacement(other, AppliesTo::NewLoads)
                    }),
                    Some(1_000),
                    passes,
                )
                .await
                .unwrap();
                let next = current(&kit).unwrap().id();

                change(
                    &kit,
                    &contract,
                    set(BrokerageInput {
                        rate: per_sack(10),
                        ..BrokerageInput::default()
                    }),
                )
                .await
                .unwrap();

                let received = kit.broker_payable(next).map(|bill| bill.amount());
                assert_eq!(received, passes);
            }
        }

        #[tokio::test]
        async fn the_record_of_the_change_says_what_he_keeps_what_is_passed_on_and_why() {
            let kit = Kit::new();
            let (contract, _, _, other) =
                partly_paid_by_load(&kit, CommissionRate::PerSack(10)).await;

            leaving(
                &kit,
                &kit.owner(),
                &contract,
                set(replacement(other, AppliesTo::NewLoads)),
                Some(1_000),
                Some(700),
            )
            .await
            .unwrap();

            let actions = kit.store.actions();
            let action = actions
                .iter()
                .rfind(|action| action.action == "finance.contract.update")
                .unwrap();
            assert_eq!(
                action.after.as_ref().unwrap()["brokerage_leftover"],
                json!({ "keeps": 1_000, "passes": 700, "reason": "Saiu" })
            );
            assert_typed_text_sits_on_personal_paths(action, &["Saiu"]);
            assert_eq!(action.read_permission.as_deref(), Some("contract:read"));
        }

        #[tokio::test]
        async fn of_two_changes_of_a_partly_paid_broker_at_once_only_one_happens() {
            let kit = Kit::new();
            let (contract, brokerage, other) = partly_paid(&kit).await;
            let owner = kit.owner();
            let drop_left = || {
                change_keeping(
                    &kit,
                    &owner,
                    &contract,
                    replace_by(other, 20_000),
                    Some(30_000),
                )
            };

            let (first, second) = tokio::join!(drop_left(), drop_left());

            assert_ne!(first.is_ok(), second.is_ok());
            assert_eq!(kit.brokerages().len(), 2);
            let old = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!((old.amount(), old.settled()), (30_000, 30_000));
        }

        async fn deliver(kit: &Kit, contract: &Contract, occurred_at: &str) {
            let sale = kit.sale(kit.buyer, 500, occurred_at);
            UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        id: sale.id(),
                        buyer_id: None,
                        price_per_sack: None,
                        contract_id: Some(contract.id()),
                        due_on: None,
                        version: None,
                        confirm_end_allocations: None,
                        confirm_over_contract: None,
                    },
                )
                .await
                .unwrap();
        }

        /// A load after any change of broker the test made.
        async fn deliver_today(kit: &Kit, contract: &Contract) {
            deliver(kit, contract, &chrono::Utc::now().to_rfc3339()).await;
        }

        #[tokio::test]
        async fn a_new_commission_is_not_earned_on_an_undone_load() {
            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            deliver(&kit, &contract, "2026-03-10T15:00:00Z").await;
            kit.store.seed(|state| state.sales[0].undo(true));

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: per_sack(10),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            assert!(
                kit.commissions()
                    .iter()
                    .all(|commission| !commission.status().is_active())
            );
        }

        async fn brokered(kit: &Kit, due_on: Option<&str>) -> (Contract, Brokerage) {
            let contract = kit.contract(
                ContractKind::Sale,
                2_000,
                Pricing::Fixed(13_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), due_on);
            deliver(kit, &contract, "2026-03-10T15:00:00Z").await;
            (contract, brokerage)
        }

        fn replacement(broker: Uuid, applies_to: AppliesTo) -> BrokerageInput {
            BrokerageInput {
                broker_id: Some(broker),
                applies_to: Some(applies_to),
                ..BrokerageInput::default()
            }
        }

        fn another_broker(kit: &Kit) -> Uuid {
            let other = Uuid::now_v7();
            kit.partners.set(kit.company_id, other, "Outro Corretor");
            other
        }

        fn refused(result: Result<UpdateContractResponse, UseCaseError>) -> (&'static str, String) {
            match result {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    (field, message.to_string())
                }
                other => panic!("expected a refusal, got {:?}", other.err()),
            }
        }

        fn brokerage_of(kit: &Kit, id: Uuid) -> Brokerage {
            kit.brokerages()
                .into_iter()
                .find(|stored| stored.id() == id)
                .unwrap()
        }

        #[tokio::test]
        async fn replacing_a_broker_without_a_date_asks_for_it_and_bills_the_old_one() {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, None).await;
            let other = another_broker(&kit);
            let input = replacement(other, AppliesTo::NewLoads);

            let (field, message) = refused(change(&kit, &contract, set(input.clone())).await);
            assert_eq!(field, "brokerage_previous_due_on");
            assert_eq!(message, PREVIOUS_DUE_ON_REQUIRED);
            assert_eq!(kit.brokerages().len(), 1);

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    previous_due_on: Some(date("2026-07-15")),
                    ..input
                }),
            )
            .await
            .unwrap();
            deliver_today(&kit, &contract).await;

            let old = brokerage_of(&kit, brokerage.id());
            assert!(old.ended_at().is_some());
            assert_eq!(old.due_on(), Some(date("2026-07-15")));
            let next = current(&kit).unwrap();
            assert_eq!(next.due_on(), None);
            let commissions = kit.commissions();
            assert_eq!(commissions[0].brokerage_id(), brokerage.id());
            assert_eq!(commissions[1].brokerage_id(), next.id());
            let bill = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(bill.partner_id(), Some(kit.broker));
            assert_eq!(bill.amount(), 5_000);
            assert!(kit.broker_payable(next.id()).is_none());
        }

        #[tokio::test]
        async fn a_percentage_not_priced_yet_stays_with_the_old_broker_and_needs_his_date() {
            let kit = Kit::new();
            let contract = kit.contract(
                ContractKind::Sale,
                2_000,
                Pricing::ToBeFixed,
                PaymentModality::OnFixation,
                None,
                None,
            );
            let percentage = RateInput {
                kind: "percentage".to_string(),
                value: Some(RateValueInput::Text("0.50".to_string())),
            };
            let brokerage = kit.brokerage(&contract, percentage.rate().unwrap(), None);
            deliver(&kit, &contract, "2026-03-10T15:00:00Z").await;
            let other = another_broker(&kit);
            let input = replacement(other, AppliesTo::NewLoads);

            let (field, _) = refused(change(&kit, &contract, set(input.clone())).await);
            assert_eq!(field, "brokerage_previous_due_on");

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    previous_due_on: Some(date("2026-07-15")),
                    ..input
                }),
            )
            .await
            .unwrap();

            let commissions = kit.commissions();
            assert_eq!(commissions.len(), 1);
            assert_eq!(commissions[0].brokerage_id(), brokerage.id());
            assert_eq!(commissions[0].value(), None);
            assert_eq!(
                brokerage_of(&kit, brokerage.id()).due_on(),
                Some(date("2026-07-15"))
            );
        }

        #[tokio::test]
        async fn the_assistant_and_a_key_must_say_whether_it_replaces_or_corrects() {
            let kit = Kit::new();
            let (contract, _) = brokered(&kit, Some("2026-06-30")).await;
            let other = another_broker(&kit);
            let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
            let key = Actor::integration(
                None,
                Uuid::now_v7(),
                kit.company_id,
                std::iter::once("contract:update".to_string()).collect(),
            );
            let patch = set(BrokerageInput {
                broker_id: Some(other),
                ..BrokerageInput::default()
            });

            for actor in [assistant, key] {
                let result = change_keeping(&kit, &actor, &contract, patch.clone(), None).await;

                let (field, message) = refused(result);
                assert_eq!(field, "brokerage_applies_to");
                assert_eq!(message, BROKER_CHOICE_REQUIRED);
            }
            assert_eq!(kit.brokerages().len(), 1);
            assert_eq!(current(&kit).unwrap().broker_id(), kit.broker);
        }

        #[tokio::test]
        async fn after_a_payment_it_is_no_longer_possible_to_move_the_unpaid_ones() {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 1_000);
            let other = another_broker(&kit);

            let result = change(&kit, &contract, set(replacement(other, AppliesTo::Unpaid))).await;

            let (field, message) = refused(result);
            assert_eq!(field, "brokerage_applies_to");
            assert_eq!(message, ONLY_NEW_LOADS);
            assert_eq!(kit.brokerages().len(), 1);
        }

        #[tokio::test]
        async fn correcting_moves_the_commission_and_its_bill_and_replacing_does_not() {
            for applies_to in [AppliesTo::NewLoads, AppliesTo::Unpaid] {
                let kit = Kit::new();
                let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
                let other = another_broker(&kit);

                change(&kit, &contract, set(replacement(other, applies_to)))
                    .await
                    .unwrap();

                let owner_of_first = if applies_to == AppliesTo::NewLoads {
                    kit.broker
                } else {
                    other
                };
                let commissions = kit.commissions();
                assert_eq!(commissions.len(), 1);
                assert_eq!(commissions[0].brokerage_id(), brokerage.id());
                assert_eq!(
                    brokerage_of(&kit, brokerage.id()).broker_id(),
                    owner_of_first
                );
                let bill = kit.broker_payable(brokerage.id()).unwrap();
                assert_eq!(bill.partner_id(), Some(owner_of_first));
                assert_eq!(bill.amount(), 5_000);
            }
        }

        #[tokio::test]
        async fn a_replaced_fixed_amount_covers_the_earlier_loads_of_a_later_rate() {
            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            deliver(&kit, &contract, "2026-03-10T15:00:00Z").await;
            let other = another_broker(&kit);
            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: fixed(40_000),
                    ..replacement(other, AppliesTo::NewLoads)
                }),
            )
            .await
            .unwrap();
            let next = current(&kit).unwrap();

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: per_sack(10),
                    applies_to: Some(AppliesTo::Unpaid),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            assert!(
                kit.commissions()
                    .iter()
                    .filter(|commission| commission.brokerage_id() == next.id())
                    .all(|commission| !commission.status().is_active())
            );
        }

        #[tokio::test]
        async fn a_replaced_fixed_amount_does_not_cover_the_day_he_was_replaced() {
            let kit = Kit::new();
            let contract = kit.contract(
                ContractKind::Sale,
                2_000,
                Pricing::Fixed(13_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let old = kit.brokerage(&contract, CommissionRate::Fixed(50_000), Some("2026-06-30"));
            let other = another_broker(&kit);
            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: fixed(40_000),
                    ..replacement(other, AppliesTo::NewLoads)
                }),
            )
            .await
            .unwrap();
            kit.end_brokerage(old.id(), "2026-04-01T15:00:00Z");
            for day in ["2026-03-31T15:00:00Z", "2026-04-01T15:00:00Z"] {
                deliver(&kit, &contract, day).await;
            }

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: per_sack(10),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            let next = current(&kit).unwrap();
            assert_eq!(kit.broker_payable(next.id()).unwrap().amount(), 5_000);
        }

        #[tokio::test]
        async fn a_new_commission_is_not_earned_on_an_undone_purchase() {
            let kit = Kit::new();
            let contract = kit.contract(
                ContractKind::Purchase,
                2_000,
                Pricing::Fixed(6_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            kit.brokerage(&contract, CommissionRate::Fixed(50_000), Some("2026-06-30"));
            let mut purchase = crate::enterprise::entities::purchase::Purchase::new(
                crate::enterprise::entities::purchase::PurchaseDraft {
                    company_id: kit.company_id,
                    producer_id: kit.producer,
                    product_id: kit.soybean.id,
                    quantity: sacks(200),
                    purchased_on: date("2026-03-10"),
                    purchased_at: None,
                    harvest_id: Some(kit.harvest.id),
                },
            )
            .unwrap();
            purchase
                .price_by_contract(contract.id(), 6_000, None)
                .unwrap();
            purchase.undo(true, None);
            kit.store.seed(|state| state.purchases.push(purchase));

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: per_sack(10),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            assert!(
                kit.commissions()
                    .iter()
                    .all(|commission| !commission.status().is_active())
            );
        }

        fn current(kit: &Kit) -> Option<Brokerage> {
            kit.brokerages().into_iter().find(Brokerage::is_current)
        }

        fn values(kit: &Kit) -> Vec<Option<i64>> {
            kit.commissions().iter().map(Commission::value).collect()
        }

        #[tokio::test]
        async fn a_new_rate_before_any_payment_values_every_commission_again() {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
            deliver(&kit, &contract, "2026-03-11T15:00:00Z").await;

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: per_sack(12),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            assert_eq!(values(&kit), [Some(6_000), Some(6_000)]);
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 12_000);
            assert_eq!(current(&kit).unwrap().id(), brokerage.id());
        }

        #[tokio::test]
        async fn a_new_rate_never_values_again_a_commission_of_a_closed_month() {
            let kit = Kit::new();
            let (contract, _) = brokered(&kit, Some("2026-06-30")).await;
            let before = values(&kit);
            let closed = "2026-03-01".parse().unwrap();
            kit.store.close_month(kit.company_id, closed);

            let refused = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: per_sack(12),
                    ..BrokerageInput::default()
                }),
            )
            .await;

            assert!(matches!(
                refused,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == closed
            ));
            assert_eq!(values(&kit), before);
        }

        #[tokio::test]
        async fn the_brokers_bill_and_his_commissions_do_not_change_in_a_closed_month() {
            let other = Uuid::now_v7();
            let due_on = |due_on: Option<&str>| {
                set(BrokerageInput {
                    due_on: Some(due_on.map(date)),
                    ..BrokerageInput::default()
                })
            };
            let new_broker = set(BrokerageInput {
                broker_id: Some(other),
                ..BrokerageInput::default()
            });
            for (closed, patch) in [
                ("2026-06-01", due_on(Some("2026-07-31"))),
                ("2026-07-01", due_on(Some("2026-07-31"))),
                ("2026-06-01", due_on(None)),
                ("2026-06-01", new_broker.clone()),
                ("2026-03-01", new_broker),
                ("2026-06-01", Some(BrokeragePatch::Remove)),
            ] {
                let kit = Kit::new();
                let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
                kit.partners.set(kit.company_id, other, "Outro Corretor");
                kit.store.close_month(kit.company_id, date(closed));

                let refused = change(&kit, &contract, patch).await;

                assert!(
                    matches!(
                        refused,
                        Err(UseCaseError::PeriodClosed { month, .. }) if month == date(closed)
                    ),
                    "{closed}"
                );
                let payable = kit.broker_payable(brokerage.id()).unwrap();
                assert_eq!(payable.partner_id(), Some(kit.broker));
                assert_eq!(payable.installments()[0].due_on(), date("2026-06-30"));
            }
        }

        #[tokio::test]
        async fn a_new_broker_before_any_payment_takes_every_commission_and_the_payable() {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
            let other = Uuid::now_v7();
            kit.partners.set(kit.company_id, other, "Outro Corretor");

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    broker_id: Some(other),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            let brokerages = kit.brokerages();
            assert_eq!(brokerages.len(), 1);
            assert_eq!(brokerages[0].broker_id(), other);
            assert_eq!(kit.commissions()[0].brokerage_id(), brokerage.id());
            assert_eq!(
                kit.broker_payable(brokerage.id()).unwrap().partner_id(),
                Some(other)
            );
        }

        #[tokio::test]
        async fn removing_the_broker_before_any_payment_removes_his_brokerage_commissions_and_payable()
         {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;

            let response = change(&kit, &contract, Some(BrokeragePatch::Remove))
                .await
                .unwrap();

            assert!(response.data.brokerage.is_none());
            assert!(kit.brokerages().is_empty());
            assert!(kit.commissions().is_empty());
            assert!(kit.broker_payable(brokerage.id()).is_none());
        }

        #[tokio::test]
        async fn after_a_payment_a_new_rate_ends_the_brokerage_and_a_new_one_takes_the_next_deliveries()
         {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: per_sack(12),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();
            deliver_today(&kit, &contract).await;

            let ended = kit
                .brokerages()
                .into_iter()
                .find(|stored| stored.id() == brokerage.id())
                .unwrap();
            assert!(ended.ended_at().is_some());
            assert_eq!(ended.rate(), CommissionRate::PerSack(10));
            let next = current(&kit).unwrap();
            assert_eq!(next.rate(), CommissionRate::PerSack(12));
            assert_eq!(next.due_on(), Some(date("2026-06-30")));
            let commissions = kit.commissions();
            assert_eq!(commissions[0].brokerage_id(), brokerage.id());
            assert_eq!(commissions[0].value(), Some(5_000));
            assert_eq!(commissions[1].brokerage_id(), next.id());
            assert_eq!(commissions[1].value(), Some(6_000));
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);
            assert_eq!(kit.broker_payable(next.id()).unwrap().amount(), 6_000);
        }

        #[tokio::test]
        async fn after_a_payment_removing_the_broker_keeps_what_was_earned_and_later_deliveries_earn_nothing()
         {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 1_000);

            change(&kit, &contract, Some(BrokeragePatch::Remove))
                .await
                .unwrap();
            deliver_today(&kit, &contract).await;

            assert!(current(&kit).is_none());
            assert_eq!(kit.brokerages().len(), 1);
            assert_eq!(values(&kit), [Some(5_000)]);
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);
        }

        #[tokio::test]
        async fn a_date_set_later_generates_one_payable_of_the_commissions_also_on_a_closed_contract()
         {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, None).await;
            deliver(&kit, &contract, "2026-03-11T15:00:00Z").await;
            CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    CloseContractRequest {
                        id: contract.id(),
                        charge: None,
                    },
                )
                .await
                .unwrap();
            assert!(kit.broker_payable(brokerage.id()).is_none());

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    due_on: Some(Some(date("2026-07-15"))),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.amount(), 10_000);
            assert_eq!(payable.installments().len(), 1);
            assert_eq!(payable.installments()[0].due_on(), date("2026-07-15"));
        }

        #[tokio::test]
        async fn a_new_date_before_any_payment_moves_the_payable_and_clearing_it_removes_the_payable()
         {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    due_on: Some(Some(date("2026-08-01"))),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();
            let moved = kit.broker_payable(brokerage.id()).unwrap();
            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    due_on: Some(None),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            assert_eq!(moved.installments()[0].due_on(), date("2026-08-01"));
            assert_eq!(moved.amount(), 5_000);
            assert!(kit.broker_payable(brokerage.id()).is_none());
            assert_eq!(values(&kit), [Some(5_000)]);
        }

        #[tokio::test]
        async fn switching_to_a_fixed_amount_before_any_payment_replaces_the_commissions() {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: fixed(50_000),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            let commissions = kit.commissions();
            assert_eq!(commissions.len(), 1);
            assert_eq!(commissions[0].origin(), CommissionOrigin::Fixed);
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 50_000);
        }

        async fn fixed_contract(kit: &Kit) -> Contract {
            RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterContractRequest {
                        retry: None,
                        kind: "sale".to_string(),
                        number: None,
                        partner_id: kit.buyer,
                        product_id: kit.soybean.id,
                        harvest_id: Some(kit.harvest.id),
                        quantity: Some(sacks(500)),
                        agreed_value: None,
                        pricing: "fixed".to_string(),
                        price_per_sack: Some(6_500),
                        premium: None,
                        payment_modality: "on_delivery".to_string(),
                        payment_term_days: None,
                        payment_due_on: None,
                        delivery_from: date("2026-02-01"),
                        delivery_until: date("2026-04-30"),
                        notes: None,
                        brokerage: Some(BrokerageInput {
                            broker_id: Some(kit.broker),
                            rate: fixed(50_000),
                            due_on: Some(Some(date("2026-06-30"))),
                            on_net: None,
                            applies_to: None,
                            previous_due_on: None,
                        }),
                        quality_items: None,
                        barter_purchase_ids: None,
                        additional_buyer_ids: None,
                    },
                )
                .await
                .unwrap()
                .data
                .contract
        }

        #[tokio::test]
        async fn a_fixed_amount_after_a_payment_changes_but_never_below_what_was_paid() {
            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = current(&kit).unwrap();
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 30_000);

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: fixed(60_000),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();
            let below = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: fixed(20_000),
                    ..BrokerageInput::default()
                }),
            )
            .await;

            assert_eq!(current(&kit).unwrap().id(), brokerage.id());
            assert_eq!(values(&kit), [Some(60_000)]);
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 60_000);
            match below {
                Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                    assert_eq!(code, "commission_below_paid");
                    assert_eq!(
                        message,
                        "O valor da comissão não pode ficar abaixo do que já foi pago ao corretor."
                    );
                }
                other => panic!("expected commission_below_paid, got {:?}", other.err()),
            }
        }

        #[tokio::test]
        async fn the_closed_month_answers_before_the_paid_broker_s_bill() {
            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = current(&kit).unwrap();
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 30_000);
            let earned_on = kit.commissions()[0].earned_on();
            for (closed, input) in [
                (
                    earned_on,
                    BrokerageInput {
                        rate: fixed(20_000),
                        ..BrokerageInput::default()
                    },
                ),
                (
                    date("2026-06-30"),
                    BrokerageInput {
                        due_on: Some(Some(date("2026-09-30"))),
                        ..BrokerageInput::default()
                    },
                ),
            ] {
                kit.store.seed(|state| state.month_closes.clear());
                kit.store.close_month(kit.company_id, closed);

                let result = change(&kit, &contract, set(input)).await;

                assert!(
                    matches!(result, Err(UseCaseError::PeriodClosed { .. })),
                    "{closed}"
                );
            }

            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 1_000);
            kit.store.close_month(kit.company_id, date("2026-03-01"));

            let result = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: per_sack(12),
                    applies_to: Some(AppliesTo::Unpaid),
                    ..BrokerageInput::default()
                }),
            )
            .await;

            assert!(matches!(
                result,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
            ));
        }

        #[tokio::test]
        async fn the_date_of_a_fixed_amount_after_a_payment_does_not_change() {
            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = current(&kit).unwrap();
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 30_000);

            let result = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    due_on: Some(Some(date("2026-09-30"))),
                    ..BrokerageInput::default()
                }),
            )
            .await;

            assert!(matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "title_has_settlements",
                    ..
                }))
            ));
        }

        #[tokio::test]
        async fn the_date_of_a_fixed_amount_after_a_creditor_forgiveness_answers_the_not_charged_text()
         {
            use crate::application::usecases::not_charged::origin_guard::testing::{
                assert_refused_for_not_charged, not_charge,
            };

            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = current(&kit).unwrap();
            not_charge(&kit, &kit.broker_payable(brokerage.id()).unwrap(), 30_000).await;
            let commits = kit.store.commits();

            let result = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    due_on: Some(Some(date("2026-09-30"))),
                    ..BrokerageInput::default()
                }),
            )
            .await;

            assert_refused_for_not_charged(result.map(|_| ()));
            assert_eq!(kit.store.commits(), commits);
        }

        #[tokio::test]
        async fn a_fixed_amount_below_paid_only_by_the_forgiven_part_answers_the_not_charged_text()
        {
            use crate::application::usecases::not_charged::origin_guard::testing::not_charge;

            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = current(&kit).unwrap();
            not_charge(&kit, &kit.broker_payable(brokerage.id()).unwrap(), 30_000).await;
            let commits = kit.store.commits();

            let below = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: fixed(20_000),
                    ..BrokerageInput::default()
                }),
            )
            .await;

            match below {
                Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                    assert_eq!(code, "commission_below_paid");
                    assert_eq!(message, "Estorne o Não cobrado antes.");
                }
                other => panic!("expected commission_below_paid, got {:?}", other.err()),
            }
            assert_eq!(kit.store.commits(), commits);
        }

        #[tokio::test]
        async fn a_fixed_amount_below_what_was_paid_with_money_keeps_the_below_paid_text() {
            use crate::application::usecases::not_charged::origin_guard::testing::not_charge;

            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = current(&kit).unwrap();
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 20_000);
            not_charge(&kit, &kit.broker_payable(brokerage.id()).unwrap(), 10_000).await;

            let below = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: fixed(10_000),
                    ..BrokerageInput::default()
                }),
            )
            .await;

            match below {
                Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                    assert_eq!(code, "commission_below_paid");
                    assert_eq!(
                        message,
                        "O valor da comissão não pode ficar abaixo do que já foi pago ao corretor."
                    );
                }
                other => panic!("expected commission_below_paid, got {:?}", other.err()),
            }
        }

        #[tokio::test]
        async fn a_new_broker_of_a_fixed_amount_after_a_payment_starts_a_new_brokerage() {
            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = current(&kit).unwrap();
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 30_000);
            let other = Uuid::now_v7();
            kit.partners.set(kit.company_id, other, "Outro Corretor");

            change_keeping(
                &kit,
                &kit.owner(),
                &contract,
                set(BrokerageInput {
                    broker_id: Some(other),
                    rate: fixed(20_000),
                    ..BrokerageInput::default()
                }),
                Some(50_000),
            )
            .await
            .unwrap();

            let next = current(&kit).unwrap();
            assert_ne!(next.id(), brokerage.id());
            assert_eq!(next.broker_id(), other);
            assert_eq!(values(&kit), [Some(50_000), Some(20_000)]);
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 50_000);
            assert_eq!(
                kit.broker_payable(next.id()).unwrap().partner_id(),
                Some(other)
            );
        }

        #[tokio::test]
        async fn the_record_of_a_broker_change_names_the_old_and_the_new_broker() {
            let kit = Kit::new();
            let (contract, _) = brokered(&kit, Some("2026-06-30")).await;
            let other = Uuid::now_v7();
            kit.partners.set(kit.company_id, other, "Outro Corretor");

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    broker_id: Some(other),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            let action = kit
                .store
                .actions()
                .into_iter()
                .find(|action| action.action == "finance.contract.update")
                .unwrap();
            assert!(action.subject_ids.contains(&kit.buyer));
            assert!(action.subject_ids.contains(&kit.broker));
            assert!(action.subject_ids.contains(&other));
            assert_eq!(
                action.before.as_ref().unwrap()["brokerage"]["broker_id"],
                kit.broker.to_string()
            );
            assert_eq!(
                action.after.as_ref().unwrap()["brokerage"]["broker_id"],
                other.to_string()
            );
        }

        #[tokio::test]
        async fn a_broker_who_is_not_a_partner_of_the_company_is_not_found() {
            let kit = Kit::new();
            let (contract, _) = brokered(&kit, Some("2026-06-30")).await;

            let result = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    broker_id: Some(Uuid::now_v7()),
                    ..BrokerageInput::default()
                }),
            )
            .await;

            assert!(matches!(result, Err(UseCaseError::NotFound("partner"))));
        }

        #[tokio::test]
        async fn a_member_without_contract_update_cannot_change_the_broker() {
            let kit = Kit::new();
            let (contract, _) = brokered(&kit, Some("2026-06-30")).await;

            let result = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["contract:read", "contract:create"]),
                    UpdateContractRequest {
                        brokerage: Some(BrokeragePatch::Remove),
                        ..request(contract.id())
                    },
                )
                .await;

            assert!(matches!(
                result,
                Err(UseCaseError::Forbidden("contract:update"))
            ));
            assert_eq!(kit.brokerages().len(), 1);
        }

        #[tokio::test]
        async fn after_a_payment_a_new_broker_ends_the_brokerage_and_a_new_one_takes_the_next_deliveries()
         {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);
            let other = Uuid::now_v7();
            kit.partners.set(kit.company_id, other, "Outro Corretor");

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    broker_id: Some(other),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();
            deliver_today(&kit, &contract).await;

            let ended = kit
                .brokerages()
                .into_iter()
                .find(|stored| stored.id() == brokerage.id())
                .unwrap();
            assert!(ended.ended_at().is_some());
            assert_eq!(ended.broker_id(), kit.broker);
            let next = current(&kit).unwrap();
            assert_eq!(next.broker_id(), other);
            assert_eq!(next.rate(), CommissionRate::PerSack(10));
            assert_eq!(next.due_on(), Some(date("2026-06-30")));
            let commissions = kit.commissions();
            assert_eq!(commissions[0].brokerage_id(), brokerage.id());
            assert_eq!(commissions[1].brokerage_id(), next.id());
            assert_eq!(values(&kit), [Some(5_000), Some(5_000)]);
            let paid = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(paid.partner_id(), Some(kit.broker));
            assert_eq!(paid.amount(), 5_000);
            let new = kit.broker_payable(next.id()).unwrap();
            assert_eq!(new.partner_id(), Some(other));
            assert_eq!(new.amount(), 5_000);
        }

        #[tokio::test]
        async fn after_a_payment_a_new_date_ends_the_brokerage_and_the_next_deliveries_fall_due_on_it()
         {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    due_on: Some(Some(date("2026-09-30"))),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();
            deliver_today(&kit, &contract).await;

            let ended = kit
                .brokerages()
                .into_iter()
                .find(|stored| stored.id() == brokerage.id())
                .unwrap();
            assert!(ended.ended_at().is_some());
            assert_eq!(ended.due_on(), Some(date("2026-06-30")));
            let next = current(&kit).unwrap();
            assert_eq!(next.due_on(), Some(date("2026-09-30")));
            assert_eq!(next.broker_id(), kit.broker);
            let old = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(old.amount(), 5_000);
            assert_eq!(old.installments()[0].due_on(), date("2026-06-30"));
            let new = kit.broker_payable(next.id()).unwrap();
            assert_eq!(new.amount(), 5_000);
            assert_eq!(new.installments()[0].due_on(), date("2026-09-30"));
        }

        #[tokio::test]
        async fn a_commission_that_is_not_valid_changes_nothing() {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
            let commits = kit.store.commits();

            for kind in [
                ("per_sack", RateValueInput::Cents(0)),
                ("fixed", RateValueInput::Cents(-1)),
                ("percentage", RateValueInput::Text("100.01".to_string())),
                ("percentage", RateValueInput::Text("0.001".to_string())),
            ] {
                let result = change(
                    &kit,
                    &contract,
                    set(BrokerageInput {
                        rate: Some(RateInput {
                            kind: kind.0.to_string(),
                            value: Some(kind.1.clone()),
                        }),
                        ..BrokerageInput::default()
                    }),
                )
                .await;

                assert!(
                    matches!(
                        result,
                        Err(UseCaseError::Domain(DomainError::Invalid {
                            field: "rate",
                            ..
                        }))
                    ),
                    "{kind:?}"
                );
            }

            assert_eq!(kit.store.commits(), commits);
            assert_eq!(values(&kit), [Some(5_000)]);
            assert_eq!(current(&kit).unwrap().rate(), CommissionRate::PerSack(10));
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);
        }

        #[tokio::test]
        async fn the_terms_it_already_has_write_nothing() {
            let kit = Kit::new();
            let (contract, _) = brokered(&kit, Some("2026-06-30")).await;
            let commits = kit.store.commits();

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    broker_id: Some(kit.broker),
                    rate: per_sack(10),
                    due_on: Some(Some(date("2026-06-30"))),
                    on_net: None,
                    applies_to: None,
                    previous_due_on: None,
                }),
            )
            .await
            .unwrap();

            assert_eq!(kit.store.commits(), commits);
        }

        #[tokio::test]
        async fn a_closed_contract_keeps_its_broker_and_changes_his_commission() {
            let kit = Kit::new();
            let contract = kit.contract(
                ContractKind::Sale,
                2_000,
                Pricing::Fixed(13_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let response = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    broker_id: Some(kit.broker),
                    rate: per_sack(10),
                    due_on: Some(Some(date("2026-07-15"))),
                    on_net: None,
                    applies_to: None,
                    previous_due_on: None,
                }),
            )
            .await
            .unwrap();
            deliver(&kit, &contract, "2026-03-10T15:00:00Z").await;
            CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    CloseContractRequest {
                        id: contract.id(),
                        charge: None,
                    },
                )
                .await
                .unwrap();

            let rated = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: per_sack(12),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            assert!(rated.data.contract.closed_at().is_some());
            assert_eq!(response.data.brokerage.unwrap().broker_id(), kit.broker);
            assert_eq!(
                rated.data.brokerage.unwrap().rate(),
                CommissionRate::PerSack(12)
            );
            assert_eq!(values(&kit), [Some(6_000)]);
        }

        #[tokio::test]
        async fn a_fixed_amount_before_any_payment_changes_in_place_with_its_payable() {
            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = current(&kit).unwrap();

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: fixed(70_000),
                    due_on: Some(Some(date("2026-08-31"))),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            assert_eq!(current(&kit).unwrap().id(), brokerage.id());
            assert_eq!(values(&kit), [Some(70_000)]);
            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.amount(), 70_000);
            assert_eq!(payable.installments()[0].due_on(), date("2026-08-31"));
        }

        #[tokio::test]
        async fn switching_from_a_fixed_amount_to_per_sack_earns_one_commission_per_delivery_not_canceled()
         {
            use crate::application::usecases::sale::cancel::{
                CancelSaleRequest, CancelSaleUseCase,
            };

            let kit = Kit::new();
            let contract = kit.contract(
                ContractKind::Sale,
                2_000,
                Pricing::ToBeFixed,
                PaymentModality::OnFixation,
                None,
                None,
            );
            let brokerage =
                kit.brokerage(&contract, CommissionRate::Fixed(50_000), Some("2026-06-30"));
            deliver(&kit, &contract, "2026-03-10T15:00:00Z").await;
            let canceled = kit.sale(kit.buyer, 500, "2026-03-11T15:00:00Z");
            UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        id: canceled.id(),
                        buyer_id: None,
                        price_per_sack: None,
                        contract_id: Some(contract.id()),
                        due_on: None,
                        version: None,
                        confirm_end_allocations: None,
                        confirm_over_contract: None,
                    },
                )
                .await
                .unwrap();
            CancelSaleUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), CancelSaleRequest { id: canceled.id() })
                .await
                .unwrap();

            change(
                &kit,
                &contract,
                set(BrokerageInput {
                    rate: per_sack(10),
                    ..BrokerageInput::default()
                }),
            )
            .await
            .unwrap();

            let commissions = kit.commissions();
            assert_eq!(commissions.len(), 1);
            assert!(matches!(
                commissions[0].origin(),
                CommissionOrigin::SaleAllocation(_)
            ));
            assert_eq!(commissions[0].value(), Some(5_000));
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);
        }

        #[tokio::test]
        async fn a_member_with_contract_update_only_sees_the_terms_in_the_answer() {
            let kit = Kit::new();
            let (contract, _) = brokered(&kit, Some("2026-06-30")).await;

            let response = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["contract:update"]),
                    UpdateContractRequest {
                        brokerage: set(BrokerageInput {
                            rate: per_sack(12),
                            ..BrokerageInput::default()
                        }),
                        ..request(contract.id())
                    },
                )
                .await
                .unwrap();

            assert_eq!(
                response.data.brokerage.unwrap().rate(),
                CommissionRate::PerSack(12)
            );
            assert!(response.data.owed.is_none());
            assert_eq!(values(&kit), [Some(6_000)]);
        }

        #[tokio::test]
        async fn a_new_broker_on_a_contract_without_one_needs_his_commission() {
            let kit = Kit::new();
            let contract = kit.contract(
                ContractKind::Sale,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            );

            let result = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    broker_id: Some(kit.broker),
                    ..BrokerageInput::default()
                }),
            )
            .await;

            assert!(matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "rate",
                    ..
                }))
            ));
        }

        #[tokio::test]
        async fn after_a_payment_a_new_broker_of_a_fixed_amount_needs_the_amount_given_for_him() {
            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = current(&kit).unwrap();
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 30_000);
            let other = Uuid::now_v7();
            kit.partners.set(kit.company_id, other, "Outro Corretor");

            let result = change_keeping(
                &kit,
                &kit.owner(),
                &contract,
                set(BrokerageInput {
                    broker_id: Some(other),
                    ..BrokerageInput::default()
                }),
                Some(50_000),
            )
            .await;

            match result {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "rate");
                    assert_eq!(message, "Informe a comissão do corretor.");
                }
                other => panic!("expected invalid rate, got {:?}", other.err()),
            }
            assert_eq!(kit.brokerages().len(), 1);
            assert_eq!(current(&kit).unwrap().id(), brokerage.id());
            assert_eq!(values(&kit), [Some(50_000)]);
        }

        fn assert_started(result: Result<UpdateContractResponse, UseCaseError>) {
            match result {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "broker_id");
                    assert_eq!(
                        message,
                        crate::application::usecases::brokerage::CONTRACT_STARTED
                    );
                }
                other => panic!("expected the started refusal, got {:?}", other.err()),
            }
        }

        #[tokio::test]
        async fn no_broker_is_added_to_a_contract_with_deliveries() {
            let kit = Kit::new();
            let contract = kit.contract(
                ContractKind::Sale,
                2_000,
                Pricing::Fixed(13_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            deliver(&kit, &contract, "2026-03-10T15:00:00Z").await;

            let result = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    broker_id: Some(kit.broker),
                    rate: per_sack(10),
                    due_on: Some(Some(date("2026-06-30"))),
                    on_net: None,
                    applies_to: None,
                    previous_due_on: None,
                }),
            )
            .await;

            assert_started(result);
            assert!(kit.brokerages().is_empty());
        }

        #[tokio::test]
        async fn a_removed_broker_is_not_added_again_once_the_contract_started() {
            let kit = Kit::new();
            let (contract, brokerage) = brokered(&kit, Some("2026-06-30")).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);
            change(&kit, &contract, Some(BrokeragePatch::Remove))
                .await
                .unwrap();

            let result = change(
                &kit,
                &contract,
                set(BrokerageInput {
                    broker_id: Some(kit.broker),
                    rate: per_sack(10),
                    due_on: None,
                    on_net: None,
                    applies_to: None,
                    previous_due_on: None,
                }),
            )
            .await;

            assert_started(result);
            assert_eq!(kit.brokerages().len(), 1);
        }
    }
}
