use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, Detailed, DetailedStatus, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::lousa::price_if_left_behind;
use super::reallocation::{LineRequest, Target, over_contract_json, reallocate};
use super::{label_ids, sale_json};
use crate::application::repositories::traits::unit_of_work::{Stored, UnsettledTitles};
use crate::application::usecases::brokerage::{books_json, brokers, write_books};
use crate::application::usecases::commercial::{
    NEGOTIATION_ENFORCED, allocation_title_origins, fixation_titles, reversed_amounts,
};
use crate::application::usecases::contract_advance::undo_deduction::only_deducted;
use crate::application::usecases::not_charged::origin_guard::{DEDUCTION_LIVE, NOT_CHARGED_LIVE};
use crate::application::usecases::period_lock;
use crate::application::usecases::reversal::reversals_json;
use crate::application::usecases::{
    Labels, Ports, Repositories, invalid, load_labels, require_partner,
};
use crate::enterprise::entities::sale::{RemainderPricing, Sale};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::allocation::AllocationChange;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct UpdateSaleRequest {
    pub id: Uuid,
    pub buyer_id: Option<Uuid>,
    pub price_per_sack: Option<i64>,
    pub contract_id: Option<Uuid>,
    /// Only with a typed price; without it the receivable takes the date of the one it replaces or,
    /// with none, the company's term for buyers.
    pub due_on: Option<NaiveDate>,
    pub version: Option<i64>,
    pub confirm_end_allocations: Option<bool>,
    pub confirm_over_contract: Option<bool>,
}

fn is_split(sale: &Sale) -> bool {
    !sale.allocations().active().is_empty() && sale.whole_allocation().is_none()
}

/// Whether the edit ends a split. The whole load on one contract is no split: it moves with the
/// same request as before there were allocations.
fn ends_split(stored: &Sale, request: &UpdateSaleRequest) -> bool {
    is_split(stored) && (request.price_per_sack.is_some() || request.contract_id.is_some())
}

/// A new buyer redoes the receivables and the commissions of a split's parts.
fn changes_split_buyer(stored: &Sale, request: &UpdateSaleRequest) -> bool {
    is_split(stored) && request.buyer_id.is_some() && request.buyer_id != stored.buyer_id()
}

pub struct UpdateSaleResponse {
    pub data: Sale,
    pub labels: Labels,
}

pub struct UpdateSaleUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateSaleUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateSaleRequest,
    ) -> Result<UpdateSaleResponse, UseCaseError> {
        actor.require("sale:update")?;
        if NEGOTIATION_ENFORCED && request.price_per_sack.is_some() {
            actor.require("price:negotiate")?;
        }
        request
            .price_per_sack
            .map(|price| capped_money("price_per_sack", price))
            .transpose()?;

        let stored = self
            .repositories
            .sales
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sale"))?;
        stored.check_pending()?;
        if request.price_per_sack.is_some() && request.contract_id.is_some() {
            return Err(invalid(
                "contract_id",
                "Informe o preço ou o contrato da venda, não os dois.",
            ));
        }
        if let Some(due_on) = request.due_on {
            if request.price_per_sack.is_none() {
                return Err(invalid(
                    "due_on",
                    "O vencimento só pode ser escolhido com um preço digitado.",
                ));
            }
            if due_on < stored.sold_on() {
                return Err(invalid(
                    "due_on",
                    "O vencimento não pode ser antes da data da venda.",
                ));
            }
        }
        if request
            .version
            .is_some_and(|version| version != stored.version())
        {
            return Err(UseCaseError::Repository(RepositoryError::Conflict(
                "finance.sales".to_string(),
            )));
        }
        let confirm_over_contract = request.confirm_over_contract == Some(true);
        let ends_split = ends_split(&stored, &request);
        let mut unsettled = None;
        if ends_split {
            let month = PeriodTouch::month(stored.company_id(), stored.sold_on());
            period_lock::refuse_closed(&self.repositories, &[month]).await?;
            unsettled = Some(self.check_not_locked(actor, &stored, &request).await?);
        }
        let redoes_split = ends_split || changes_split_buyer(&stored, &request);
        if redoes_split {
            if request.confirm_end_allocations != Some(true) {
                return Err(UseCaseError::FieldRule {
                    code: "sale_split_confirmation_required",
                    message: if ends_split {
                        "Esta mudança desfaz a divisão desta venda entre contratos. Confirme para continuar."
                    } else {
                        "Trocar o comprador refaz as contas e as comissões das partes desta venda. Confirme para continuar."
                    }
                    .to_string(),
                    field: "confirm_end_allocations",
                });
            }
            if request.version.is_none() {
                return Err(invalid("version", "Informe a versão da venda."));
            }
        }
        let mut sale = stored.clone();
        if let Some(buyer_id) = request.buyer_id {
            require_partner(&self.ports, actor.company_id(), buyer_id).await?;
            sale.set_buyer(buyer_id)?;
        }
        if request.due_on.is_some() && sale.buyer_id().is_none() {
            return Err(invalid(
                "due_on",
                "Informe o comprador para escolher o vencimento.",
            ));
        }
        let current: Vec<LineRequest> = stored
            .allocations()
            .active()
            .iter()
            .map(|allocation| LineRequest {
                contract_id: allocation.target_id(),
                quantity: allocation.quantity(),
            })
            .collect();
        let (lines, remainder) = match (request.price_per_sack, request.contract_id) {
            (Some(price), _) => (Vec::new(), RemainderPricing::Typed(price)),
            (None, Some(contract_id)) => (
                vec![LineRequest {
                    contract_id,
                    quantity: stored.quantity(),
                }],
                RemainderPricing::Unpriced,
            ),
            (None, None) => (current, RemainderPricing::Keep),
        };
        let Some(done) = reallocate(
            &self.repositories,
            &self.ports,
            actor,
            &stored,
            sale,
            Target {
                lines: &lines,
                remainder,
                confirm_over_contract,
                due_on: request.due_on,
                paths: false,
                change: AllocationChange::replaced(actor.user_id()),
            },
        )
        .await?
        else {
            return self.respond(actor, stored).await;
        };
        let due_on = done.changes.titles.iter().find_map(|title| match title {
            Stored::New(title) if done.created_title_ids.first() == Some(&title.id()) => title
                .installments()
                .first()
                .map(|installment| installment.due_on()),
            _ => None,
        });
        let sale = done.sale;
        let mut changes = done.changes;
        let books = done.books;
        let mut subjects: Vec<Uuid> = stored
            .buyer_id()
            .into_iter()
            .chain(sale.buyer_id())
            .chain(brokers(&books))
            .collect();
        subjects.dedup();
        changes.actions.push(
            ActionPerformed::new(actor, "finance.sale.update", "sale", sale.id())
                .before(sale_json(&stored))
                .after(json!({
                    "sale": sale_json(&sale),
                    "title_id": done.created_title_ids.first(),
                    "due_on": due_on,
                    "confirm_end_allocations": redoes_split,
                    "confirm_over_contract": confirm_over_contract,
                    "over_contract": over_contract_json(&done.over_contract),
                    "commissions": books_json(&books),
                    "reversals": reversals_json(&changes),
                }))
                .subject_ids(subjects),
        );
        write_books(&books, &mut changes);
        changes.unsettled_titles = unsettled;
        period_lock::commit(&self.repositories, changes).await?;

        self.respond(actor, sale).await
    }

    async fn check_not_locked(
        &self,
        actor: &Actor,
        stored: &Sale,
        request: &UpdateSaleRequest,
    ) -> Result<UnsettledTitles, UseCaseError> {
        let company_id = actor.company_id();
        let fixation_titles = fixation_titles(&self.repositories, company_id, stored).await?;
        let ids: Vec<Uuid> = fixation_titles
            .values()
            .map(|(title, _)| title.id())
            .collect();
        let reversed = reversed_amounts(&self.repositories, company_id, &ids).await?;
        let mut guarded = UnsettledTitles {
            company_id,
            title_ids: Vec::new(),
        };
        for allocation in stored.allocations().active() {
            let own = self
                .repositories
                .titles
                .by_origins(
                    company_id,
                    &allocation_title_origins(stored, allocation.id()),
                )
                .await?;
            let fed: Vec<&Title> = stored
                .allocation_items(allocation.id())
                .filter_map(|item| item.fixation_id())
                .filter_map(|fixation_id| fixation_titles.get(&fixation_id))
                .map(|(title, _)| title)
                .collect();
            guarded
                .title_ids
                .extend(own.iter().chain(fed.iter().copied()).map(Title::id));
            let mut blocking: Vec<Uuid> = own
                .iter()
                .chain(fed.iter().copied())
                .filter(|title| title.settled() > reversed.get(&title.id()).copied().unwrap_or(0))
                .map(Title::id)
                .collect();
            blocking.sort();
            let Some(title_id) = blocking.first().copied() else {
                continue;
            };
            let number = self
                .repositories
                .contracts
                .find(company_id, allocation.target_id())
                .await?
                .and_then(|contract| contract.number().map(|number| number.as_str().to_string()))
                .unwrap_or_else(|| "sem número".to_string());
            let (field, what) = if request.price_per_sack.is_some() {
                ("price_per_sack", "o preço")
            } else {
                ("contract_id", "o contrato")
            };
            let message = if self
                .repositories
                .settlements
                .has_live_not_charged(company_id, &[title_id])
                .await?
            {
                NOT_CHARGED_LIVE.to_string()
            } else if only_deducted(&self.repositories, company_id, &[title_id]).await? {
                DEDUCTION_LIVE.to_string()
            } else {
                format!(
                    "Não é possível mudar {what}: a parte do contrato {number} já tem recebimento ou nota autorizada. Estorne as baixas ou cancele a nota antes."
                )
            };
            return Err(Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "sale_split_locked",
                message,
            )
            .with_field(field)
            .with_title(title_id)
            .with_contract(allocation.target_id())
            .into());
        }
        guarded.title_ids.sort();
        guarded.title_ids.dedup();
        Ok(guarded)
    }

    async fn respond(&self, actor: &Actor, sale: Sale) -> Result<UpdateSaleResponse, UseCaseError> {
        let sale = price_if_left_behind(&self.repositories, &self.ports, actor, sale).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(actor, std::iter::once(&sale)),
        )
        .await?;
        Ok(UpdateSaleResponse { data: sale, labels })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::value_objects::calendar::today;
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::payment_terms::add_business_days;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::reversal_reason::ReversalReason;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn request(id: Uuid) -> UpdateSaleRequest {
        UpdateSaleRequest {
            id,
            buyer_id: None,
            price_per_sack: None,
            contract_id: None,
            due_on: None,
            version: None,
            confirm_end_allocations: None,
            confirm_over_contract: None,
        }
    }

    #[tokio::test]
    async fn the_price_and_the_buyer_of_a_sale_of_a_closed_month_do_not_change() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        kit.store.close_month(kit.company_id, date("2026-03-01"));
        let usecase = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for change in [
            UpdateSaleRequest {
                price_per_sack: Some(6_500),
                ..request(sale.id())
            },
            UpdateSaleRequest {
                buyer_id: Some(kit.supplier),
                ..request(sale.id())
            },
        ] {
            assert!(matches!(
                usecase.handle(&kit.owner(), change).await,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
            ));
        }
        assert!(kit.store.titles().is_empty());
        assert_eq!(kit.store.state().sales, [sale]);
    }

    #[tokio::test]
    async fn a_typed_price_prices_the_sale_and_generates_its_receivable_due_on_its_date() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        let priced = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["sale:update"]),
                UpdateSaleRequest {
                    price_per_sack: Some(6_500),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(priced.status(), CommercialStatus::Priced);
        let title = &kit.store.titles()[0];
        assert_eq!(title.origin(), TitleOrigin::Sale(sale.id()));
        assert_eq!(title.amount(), 650_000);
        assert_eq!(title.partner_id(), Some(kit.buyer));
        assert_eq!(title.installments()[0].due_on(), date("2026-03-10"));
        assert_eq!(title.description(), "Venda de Soja em 10/03/2026");
    }

    #[tokio::test]
    async fn without_a_typed_date_the_term_for_buyers_counts_from_the_day_of_the_price() {
        let kit = Kit::new();
        kit.payment_terms(Some(2), Some(30));
        let usecase = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let with_buyer = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let waiting = kit.sale_without_buyer(100, "2026-03-12T15:00:00Z");
        let typed = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let price = |sale: Uuid| UpdateSaleRequest {
            price_per_sack: Some(6_500),
            ..request(sale)
        };

        for change in [
            price(with_buyer.id()),
            price(waiting.id()),
            UpdateSaleRequest {
                buyer_id: Some(kit.buyer),
                ..request(waiting.id())
            },
            UpdateSaleRequest {
                due_on: Some(date("2026-03-10")),
                ..price(typed.id())
            },
        ] {
            usecase.handle(&kit.owner(), change).await.unwrap();
        }

        let due = |sale: Uuid| {
            kit.store
                .titles()
                .iter()
                .find(|title| title.origin() == TitleOrigin::Sale(sale))
                .map(|title| title.installments()[0].due_on())
        };
        let by_term = Some(add_business_days(today(), 2));
        assert_eq!(due(with_buyer.id()), by_term);
        assert_eq!(due(waiting.id()), by_term);
        assert_eq!(due(typed.id()), Some(date("2026-03-10")));
    }

    #[tokio::test]
    async fn a_price_is_refused_when_its_bill_would_be_due_in_a_closed_month() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        kit.store.close_month(kit.company_id, date("2026-04-01"));

        let refused = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    price_per_sack: Some(6_500),
                    due_on: Some(date("2026-04-20")),
                    ..request(sale.id())
                },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-04-01")
        ));
        assert_eq!(kit.store.state().sales, [sale]);
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn a_typed_price_takes_a_typed_due_date_never_before_the_sale() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let usecase = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let priced = |due_on: &str| UpdateSaleRequest {
            price_per_sack: Some(6_500),
            due_on: Some(date(due_on)),
            ..request(sale.id())
        };

        assert!(matches!(
            usecase.handle(&kit.owner(), priced("2026-03-09")).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "due_on",
                ..
            }))
        ));
        assert!(kit.store.titles().is_empty());

        usecase
            .handle(&kit.owner(), priced("2026-04-20"))
            .await
            .unwrap();
        assert_eq!(
            kit.store.titles()[0].installments()[0].due_on(),
            date("2026-04-20")
        );
    }

    #[tokio::test]
    async fn a_fixed_contract_a_prazo_of_thirty_days_is_due_thirty_days_later() {
        let kit = Kit::new();
        kit.payment_terms(Some(2), None);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::Term,
            Some(30),
            None,
        );

        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    contract_id: Some(contract.id()),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(
            kit.store.titles()[0].installments()[0].due_on(),
            date("2026-04-09")
        );
    }

    #[tokio::test]
    async fn a_fixed_contract_gives_the_allocation_its_own_receivable_named_after_the_contract() {
        use crate::enterprise::value_objects::contract_number::ContractNumber;

        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.store.seed(|state| {
            for stored in &mut state.contracts {
                stored.set_number(ContractNumber::new("007/2026").unwrap());
            }
        });

        let allocated = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    contract_id: Some(contract.id()),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap()
            .data;

        let allocation_id = allocated.whole_allocation_id().unwrap();
        let titles = kit.store.titles();
        assert_eq!(titles.len(), 1);
        assert_eq!(
            titles[0].origin(),
            TitleOrigin::SaleAllocation(allocation_id)
        );
        assert_eq!(titles[0].amount(), 650_000);
        assert_eq!(titles[0].partner_id(), Some(kit.buyer));
        assert_eq!(titles[0].installments()[0].due_on(), date("2026-03-10"));
        assert_eq!(
            titles[0].description(),
            "Venda de Soja em 10/03/2026 · contrato 007/2026"
        );
    }

    #[tokio::test]
    async fn a_contract_to_be_fixed_prices_what_its_fixations_cover_and_waits_for_the_rest() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 900, "2026-03-12T15:00:00Z");
        let contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(5),
            None,
        );
        let fixation = kit.fixation(&contract, 600, 13_000, "2026-03-10");

        let allocated = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    contract_id: Some(contract.id()),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(allocated.status(), CommercialStatus::Pending);
        assert_eq!(allocated.unpriced_quantity(), sacks(300));
        let titles = kit.store.titles();
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].origin(), TitleOrigin::Fixation(fixation.id()));
        assert_eq!(titles[0].amount(), 7_800_000);
        assert_eq!(titles[0].installments()[0].due_on(), date("2026-03-17"));
    }

    #[tokio::test]
    async fn a_whole_load_past_its_contract_asks_and_is_saved_once_confirmed() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 150, "2026-03-10T15:00:00Z");
        let contract = kit.contract(
            ContractKind::Sale,
            100,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        let whole = |confirm| UpdateSaleRequest {
            contract_id: Some(contract.id()),
            confirm_over_contract: confirm,
            ..request(sale.id())
        };

        for unconfirmed in [None, Some(false)] {
            let over = over_contract(patch(&kit, whole(unconfirmed)).await);
            assert_eq!(over[0].contract_id, contract.id());
            assert_eq!(over[0].excess, sacks(50));
        }
        assert!(kit.store.live_titles().is_empty());
        assert!(kit.store.actions().is_empty());

        let saved = patch(&kit, whole(Some(true))).await.unwrap();

        assert_eq!(saved.contract_id(), Some(contract.id()));
        assert_eq!(kit.store.live_titles().len(), 1);
        let after = kit.store.actions().pop().unwrap().after.unwrap();
        assert_eq!(after["confirm_over_contract"], true);
        assert_eq!(after["over_contract"][0]["excess"], sacks(50));
    }

    #[tokio::test]
    async fn only_the_load_that_passes_what_the_contract_still_lacks_is_asked() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            250,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let load = |sale: &Sale| UpdateSaleRequest {
            contract_id: Some(contract.id()),
            ..request(sale.id())
        };
        let first = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let filling = kit.sale(kit.buyer, 150, "2026-03-11T15:00:00Z");
        let past = kit.sale(kit.buyer, 10, "2026-03-12T15:00:00Z");

        patch(&kit, load(&first)).await.unwrap();
        patch(&kit, load(&filling)).await.unwrap();
        let over = over_contract(patch(&kit, load(&past)).await);

        assert_eq!(over[0].excess, sacks(10));
    }

    #[tokio::test]
    async fn a_load_already_past_its_contract_is_not_asked_again() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            100,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let sale = kit.sale(kit.buyer, 150, "2026-03-10T15:00:00Z");
        let whole = patch(
            &kit,
            UpdateSaleRequest {
                contract_id: Some(contract.id()),
                confirm_over_contract: Some(true),
                ..request(sale.id())
            },
        )
        .await
        .unwrap();

        let same = patch(
            &kit,
            UpdateSaleRequest {
                contract_id: Some(contract.id()),
                ..request(sale.id())
            },
        )
        .await
        .unwrap();

        assert_eq!(same.whole_allocation_id(), whole.whole_allocation_id());
    }

    #[tokio::test]
    async fn without_contract_read_the_refusal_names_the_contract_and_not_the_excess() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 150, "2026-03-10T15:00:00Z");
        let contract = kit.contract(
            ContractKind::Sale,
            100,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        let result = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["sale:update"]),
                UpdateSaleRequest {
                    contract_id: Some(contract.id()),
                    ..request(sale.id())
                },
            )
            .await;

        let Err(UseCaseError::Detailed(detailed)) = result.map(|_| ()) else {
            panic!("expected allocation_over_contract");
        };
        assert_eq!(detailed.code, "allocation_over_contract");
        assert_eq!(detailed.contract_id, Some(contract.id()));
        assert!(detailed.over_contract.is_empty());
        assert!(!detailed.message.contains("kg"));
    }

    #[tokio::test]
    async fn the_contract_must_be_of_the_buyer_and_of_the_sale_harvest() {
        let kit = Kit::new();
        let sale = kit.sale(kit.producer, 100, "2026-03-10T15:00:00Z");
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        assert!(matches!(
            UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        contract_id: Some(contract.id()),
                        ..request(sale.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_a_pending_sale_changes_and_updating_needs_permission() {
        let kit = Kit::new();
        let mut sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        sale.price_typed(6_500, None).unwrap();
        kit.store_sale(&sale);
        let usecase = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        price_per_sack: Some(1),
                        ..request(sale.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "sale_not_pending",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&["sale:read"]), request(sale.id()))
                .await,
            Err(UseCaseError::Forbidden("sale:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_of_a_new_buyer_names_both_buyers_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    buyer_id: Some(kit.producer),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.sale.update")
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.buyer, kit.producer]);
    }

    #[tokio::test]
    async fn the_audit_of_a_typed_price_names_the_buyer_once() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    price_per_sack: Some(6_500),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.sale.update")
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.buyer]);
    }

    #[tokio::test]
    async fn the_audit_of_a_sale_that_gains_its_first_buyer_names_only_the_new_one() {
        let kit = Kit::new();
        let sale = kit.sale_without_buyer(100, "2026-03-10T15:00:00Z");

        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    buyer_id: Some(kit.buyer),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.sale.update")
            .unwrap();
        assert!(action.before.as_ref().unwrap()["buyer_id"].is_null());
        assert_eq!(action.subject_ids, [kit.buyer]);
    }

    async fn split(
        kit: &Kit,
        sale: &Sale,
        lines: &[(&crate::enterprise::entities::contract::Contract, i64)],
    ) -> Sale {
        use crate::application::usecases::sale::set_allocations::{
            SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
        };

        SetSaleAllocationsUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.fiscal_notes.clone(),
        )
        .handle(
            &kit.owner(),
            SetSaleAllocationsRequest {
                id: sale.id(),
                version: sale.version(),
                allocations: lines
                    .iter()
                    .map(|(contract, quantity)| LineRequest {
                        contract_id: contract.id(),
                        quantity: *quantity,
                    })
                    .collect(),
                remainder_price_per_sack: None,
                confirm_over_contract: false,
                confirm_end_allocations: false,
                correction: None,
            },
        )
        .await
        .unwrap()
        .data
    }

    #[tokio::test]
    async fn a_new_buyer_re_checks_every_allocated_contract_and_redoes_the_receivables_for_him() {
        let kit = Kit::new();
        let shared = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let only_buyer = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let mut open_to_both = shared.clone();
        open_to_both
            .set_additional_buyers(vec![kit.producer])
            .unwrap();
        kit.store.seed(|state| {
            state.contracts.retain(|stored| stored.id() != shared.id());
            state.contracts.push(open_to_both.clone());
        });
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let both = split(
            &kit,
            &sale,
            &[(&open_to_both, sacks(40)), (&only_buyer, sacks(20))],
        )
        .await;
        let before = kit.store.live_titles().len();

        let refused = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    buyer_id: Some(kit.producer),
                    version: Some(both.version()),
                    confirm_end_allocations: Some(true),
                    ..request(sale.id())
                },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_mismatch",
                ..
            }))
        ));
        assert_eq!(kit.store.live_titles().len(), before);
        assert!(
            kit.store
                .live_titles()
                .iter()
                .all(|title| title.partner_id() == Some(kit.buyer))
        );

        let one = split(&kit, &both, &[(&open_to_both, sacks(40))]).await;
        let old = kit
            .store
            .live_titles()
            .into_iter()
            .find(|title| {
                title.origin()
                    == TitleOrigin::SaleAllocation(
                        one.allocation_of(open_to_both.id()).unwrap().id(),
                    )
            })
            .unwrap();
        let moved = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    buyer_id: Some(kit.producer),
                    version: Some(one.version()),
                    confirm_end_allocations: Some(true),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap()
            .data;

        let reversal = kit.store.state().offsets.last().unwrap().clone();
        assert_eq!(reversal.reason_code(), Some(ReversalReason::BuyerChanged));
        assert_eq!(reversal.amount(), old.amount());
        let live = kit.store.active_titles();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].partner_id(), Some(kit.producer));
        assert_ne!(live[0].id(), old.id());
        assert_eq!(live[0].amount(), old.amount());
        assert_eq!(
            live[0].origin(),
            TitleOrigin::SaleAllocation(moved.allocation_of(open_to_both.id()).unwrap().id())
        );
        assert_ne!(
            moved.allocation_of(open_to_both.id()).unwrap().id(),
            one.allocation_of(open_to_both.id()).unwrap().id()
        );
    }

    fn fixed_contract(kit: &Kit) -> crate::enterprise::entities::contract::Contract {
        kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        )
    }

    fn over_contract(result: Result<Sale, UseCaseError>) -> Vec<shared_kernel::ErrorOverContract> {
        let Err(UseCaseError::Detailed(detailed)) = result else {
            panic!("expected allocation_over_contract, got {result:?}");
        };
        assert_eq!(detailed.code, "allocation_over_contract");
        detailed.over_contract
    }

    async fn patch(kit: &Kit, request: UpdateSaleRequest) -> Result<Sale, UseCaseError> {
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request)
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn a_typed_price_that_ends_a_share_with_a_settled_receivable_is_blocked() {
        let kit = Kit::new();
        let contract = fixed_contract(&kit);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = split(&kit, &sale, &[(&contract, sacks(40))]).await;
        let receivable = kit.store.live_titles().remove(0);
        let paid = kit.pay(&receivable, 1_000);

        let result = patch(
            &kit,
            UpdateSaleRequest {
                price_per_sack: Some(6_500),
                version: Some(split.version()),
                confirm_end_allocations: Some(true),
                ..request(split.id())
            },
        )
        .await;

        let Err(UseCaseError::Detailed(detailed)) = result else {
            panic!("expected sale_split_locked");
        };
        assert_eq!(detailed.code, "sale_split_locked");
        assert_eq!(detailed.field.as_deref(), Some("price_per_sack"));
        assert_eq!(detailed.title_id, Some(paid.id()));
        assert_eq!(detailed.contract_id, Some(contract.id()));
        let stored = kit
            .repositories
            .sales
            .find(kit.company_id, split.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored, split);
    }

    #[tokio::test]
    async fn another_contract_over_a_share_a_fixar_whose_fixation_receivable_is_paid_is_blocked() {
        let kit = Kit::new();
        let to_be_fixed = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let other = fixed_contract(&kit);
        let fixation = kit.fixation(&to_be_fixed, 30, 13_000, "2026-03-05");
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = split(&kit, &sale, &[(&to_be_fixed, sacks(40))]).await;
        let receivable = kit
            .store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == TitleOrigin::Fixation(fixation.id()))
            .unwrap();
        let paid = kit.pay(&receivable, 1_000);

        let result = patch(
            &kit,
            UpdateSaleRequest {
                contract_id: Some(other.id()),
                ..request(split.id())
            },
        )
        .await;

        let Err(UseCaseError::Detailed(detailed)) = result else {
            panic!("expected sale_split_locked");
        };
        assert_eq!(detailed.code, "sale_split_locked");
        assert_eq!(detailed.field.as_deref(), Some("contract_id"));
        assert_eq!(detailed.title_id, Some(paid.id()));
        assert_eq!(detailed.contract_id, Some(to_be_fixed.id()));
    }

    #[tokio::test]
    async fn ending_a_split_needs_the_confirmation_and_the_current_version_in_that_order() {
        let kit = Kit::new();
        let contract = fixed_contract(&kit);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = split(&kit, &sale, &[(&contract, sacks(40))]).await;
        let price = |version, confirm| UpdateSaleRequest {
            price_per_sack: Some(6_500),
            version,
            confirm_end_allocations: confirm,
            ..request(split.id())
        };

        let stale = patch(&kit, price(Some(split.version() + 1), Some(true))).await;
        let unconfirmed = patch(&kit, price(None, None)).await;
        let without_version = patch(&kit, price(None, Some(true))).await;

        assert!(matches!(
            stale,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(matches!(
            unconfirmed,
            Err(UseCaseError::FieldRule {
                code: "sale_split_confirmation_required",
                field: "confirm_end_allocations",
                ..
            })
        ));
        assert!(matches!(
            without_version,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "version",
                ..
            }))
        ));

        let priced = patch(&kit, price(Some(split.version()), Some(true)))
            .await
            .unwrap();

        assert!(priced.allocations().active().is_empty());
        assert_eq!(priced.price_per_sack(), Some(6_500));
        let action = kit
            .store
            .actions()
            .into_iter()
            .rfind(|action| action.action == "finance.sale.update")
            .unwrap();
        assert_eq!(action.after.unwrap()["confirm_end_allocations"], true);
    }

    #[tokio::test]
    async fn the_same_whole_contract_or_a_buyer_change_ends_nothing_and_needs_no_confirmation() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let whole = patch(
            &kit,
            UpdateSaleRequest {
                contract_id: Some(contract.id()),
                ..request(sale.id())
            },
        )
        .await
        .unwrap();

        let again = patch(
            &kit,
            UpdateSaleRequest {
                contract_id: Some(contract.id()),
                ..request(whole.id())
            },
        )
        .await
        .unwrap();

        assert_eq!(again.whole_allocation_id(), whole.whole_allocation_id());
    }

    #[tokio::test]
    async fn a_new_buyer_of_a_split_sale_needs_the_confirmation_and_the_version() {
        let kit = Kit::new();
        let contract = fixed_contract(&kit);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = split(&kit, &sale, &[(&contract, sacks(40))]).await;
        let titles = kit.store.titles();
        let new_buyer = || UpdateSaleRequest {
            buyer_id: Some(kit.producer),
            ..request(split.id())
        };

        let unconfirmed = patch(&kit, new_buyer()).await;
        let without_version = patch(
            &kit,
            UpdateSaleRequest {
                confirm_end_allocations: Some(true),
                ..new_buyer()
            },
        )
        .await;
        let same_buyer = patch(
            &kit,
            UpdateSaleRequest {
                buyer_id: Some(kit.buyer),
                ..request(split.id())
            },
        )
        .await;

        assert!(matches!(
            unconfirmed,
            Err(UseCaseError::FieldRule {
                code: "sale_split_confirmation_required",
                field: "confirm_end_allocations",
                ..
            })
        ));
        assert!(matches!(
            without_version,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "version",
                ..
            }))
        ));
        assert_eq!(same_buyer.unwrap().version(), split.version());
        assert_eq!(kit.store.titles(), titles);
    }

    #[tokio::test]
    async fn a_new_buyer_is_refused_while_an_allocated_receivable_has_a_settlement() {
        let kit = Kit::new();
        let mut contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        contract.set_additional_buyers(vec![kit.producer]).unwrap();
        kit.store.seed(|state| {
            state
                .contracts
                .retain(|stored| stored.id() != contract.id());
            state.contracts.push(contract.clone());
        });
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = split(&kit, &sale, &[(&contract, sacks(40))]).await;
        let receivable = kit.store.live_titles().remove(0);
        let paid = kit.pay(&receivable, 1_000);

        let result = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    buyer_id: Some(kit.producer),
                    version: Some(split.version()),
                    confirm_end_allocations: Some(true),
                    ..request(split.id())
                },
            )
            .await;

        let Err(UseCaseError::Detailed(detailed)) = result else {
            panic!("expected title_has_settlements");
        };
        assert_eq!(detailed.code, "title_has_settlements");
        assert_eq!(detailed.field, None);
        assert_eq!(detailed.title_id, Some(paid.id()));
        assert_eq!(detailed.contract_id, Some(contract.id()));
        let live = kit.store.live_titles();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].id(), paid.id());
        assert_eq!(live[0].partner_id(), Some(kit.buyer));
    }

    fn end_by_price(sale: &Sale) -> UpdateSaleRequest {
        UpdateSaleRequest {
            price_per_sack: Some(6_500),
            version: Some(sale.version()),
            confirm_end_allocations: Some(true),
            ..request(sale.id())
        }
    }

    fn locked(result: Result<Sale, UseCaseError>) -> (Option<Uuid>, Option<Uuid>) {
        let Err(UseCaseError::Detailed(detailed)) = result else {
            panic!("expected sale_split_locked, got {result:?}");
        };
        assert_eq!(detailed.code, "sale_split_locked");
        (detailed.title_id, detailed.contract_id)
    }

    #[tokio::test]
    async fn the_lock_is_checked_before_the_confirmation_and_the_version() {
        let kit = Kit::new();
        let contract = fixed_contract(&kit);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = split(&kit, &sale, &[(&contract, sacks(40))]).await;
        let receivable = kit.store.live_titles().remove(0);
        kit.pay(&receivable, 1_000);

        let result = patch(
            &kit,
            UpdateSaleRequest {
                price_per_sack: Some(6_500),
                ..request(split.id())
            },
        )
        .await;

        assert_eq!(locked(result).1, Some(contract.id()));
    }

    #[tokio::test]
    async fn the_lock_names_the_first_locked_part_by_position() {
        let kit = Kit::new();
        let first = fixed_contract(&kit);
        let second = fixed_contract(&kit);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = split(&kit, &sale, &[(&first, sacks(30)), (&second, sacks(30))]).await;
        for title in kit.store.live_titles() {
            kit.pay(&title, 1_000);
        }

        let result = patch(&kit, end_by_price(&split)).await;

        assert_eq!(locked(result).1, Some(first.id()));
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict_even_when_the_patch_ends_nothing() {
        let kit = Kit::new();
        let contract = fixed_contract(&kit);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = split(&kit, &sale, &[(&contract, sacks(40))]).await;

        let result = patch(
            &kit,
            UpdateSaleRequest {
                buyer_id: Some(kit.buyer),
                version: Some(split.version() + 1),
                ..request(split.id())
            },
        )
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
    }

    #[tokio::test]
    async fn a_priced_sale_is_refused_as_not_pending_before_the_version_is_compared() {
        let kit = Kit::new();
        let mut sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        sale.price_typed(6_500, None).unwrap();
        kit.store_sale(&sale);

        let result = patch(
            &kit,
            UpdateSaleRequest {
                price_per_sack: Some(1),
                version: Some(sale.version() + 5),
                ..request(sale.id())
            },
        )
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "sale_not_pending",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_price_and_a_contract_together_are_refused_on_the_contract() {
        let kit = Kit::new();
        let contract = fixed_contract(&kit);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        let result = patch(
            &kit,
            UpdateSaleRequest {
                price_per_sack: Some(6_500),
                contract_id: Some(contract.id()),
                ..request(sale.id())
            },
        )
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "contract_id",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn another_companys_sale_is_not_found_by_the_patch() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        let result = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &crate::application::usecases::fixtures::owner(Uuid::now_v7()),
                request(sale.id()),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("sale"))));
    }

    #[tokio::test]
    async fn a_payment_posted_on_a_fed_fixation_receivable_after_the_check_refuses_the_commit() {
        use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};

        let kit = Kit::new();
        let to_be_fixed = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let fixation = kit.fixation(&to_be_fixed, 30, 13_000, "2026-03-05");
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let first = split(&kit, &sale, &[(&to_be_fixed, sacks(20))]).await;
        let other = kit.sale(kit.buyer, 100, "2026-03-11T15:00:00Z");
        split(&kit, &other, &[(&to_be_fixed, sacks(20))]).await;
        let receivable = kit
            .store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == TitleOrigin::Fixation(fixation.id()))
            .unwrap();
        assert_eq!(receivable.amount(), 30 * 13_000);
        let payment = Settlement::new(SettlementDraft {
            company_id: kit.company_id,
            title_id: receivable.id(),
            installment_number: 1,
            account_id: Uuid::now_v7(),
            amount: 1_000,
            interest: 0,
            discount: 0,
            settled_on: date("2026-03-11"),
        })
        .unwrap();
        kit.store
            .seed(|state| state.settlements.push(payment.clone()));

        let result = patch(&kit, end_by_price(&first)).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        let stored = kit
            .repositories
            .sales
            .find(kit.company_id, first.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored, first);
        assert!(kit.store.live_titles().contains(&receivable));
    }

    #[tokio::test]
    async fn a_paid_receivable_still_under_origin_sale_from_before_the_allocations_blocks_the_patch()
     {
        use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
        use crate::enterprise::value_objects::title_kind::TitleKind;

        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let whole = split(&kit, &sale, &[(&contract, sacks(100))]).await;
        assert!(whole.holds_legacy_money(whole.whole_allocation().unwrap().id()));
        let legacy = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Receivable,
            partner_id: Some(kit.buyer),
            description: "Venda de Soja em 10/03/2026",
            category_id: kit.income().id(),
            origin: TitleOrigin::Sale(sale.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-03-10"),
                amount: 650_000,
            }],
        })
        .unwrap();
        let paid = kit.pay(&legacy, 1_000);

        let result = patch(&kit, end_by_price(&whole)).await;

        let Err(UseCaseError::Detailed(detailed)) = result else {
            panic!("expected title_has_settlements, got {result:?}");
        };
        assert_eq!(detailed.code, "title_has_settlements");
        assert_eq!(detailed.title_id, Some(paid.id()));
        assert_eq!(detailed.contract_id, Some(contract.id()));
        assert_eq!(kit.store.live_titles(), vec![paid]);
    }

    #[tokio::test]
    async fn a_barter_offset_without_any_cash_payment_blocks_the_patch() {
        use crate::enterprise::entities::input_purchase::{
            InputPurchase, InputPurchaseDraft, InputPurchaseItem,
        };
        use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
        use crate::enterprise::value_objects::title_kind::TitleKind;

        let kit = Kit::new();
        let category = kit.expense();
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.buyer,
            invoice_number: None,
            purchased_on: date("2025-09-10"),
            category_id: category.id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 12_000_000).unwrap()],
        })
        .unwrap();
        let payable = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.buyer),
            description: "Compra de insumos",
            category_id: category.id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-30"),
                amount: 12_000_000,
            }],
        })
        .unwrap();
        let mut barter = kit.contract(
            ContractKind::Sale,
            1_500,
            Pricing::Fixed(12_000),
            PaymentModality::Term,
            Some(30),
            None,
        );
        barter.set_barter(vec![purchase.id()]).unwrap();
        let plain = fixed_contract(&kit);
        kit.store.seed(|state| {
            state.input_purchases.push(purchase.clone());
            state.titles.push(payable.clone());
            state.contracts.retain(|stored| stored.id() != barter.id());
            state.contracts.push(barter.clone());
        });
        let sale = kit.sale(kit.buyer, 1_000, "2026-03-05T15:00:00Z");
        let split = split(&kit, &sale, &[(&plain, sacks(300)), (&barter, sacks(400))]).await;
        assert_eq!(kit.store.state().offsets.len(), 1);
        assert!(
            kit.store
                .state()
                .settlements
                .iter()
                .all(|settlement| settlement.offset_id().is_some())
        );
        let offset_receivable = kit
            .store
            .live_titles()
            .into_iter()
            .find(|title| {
                title.origin()
                    == TitleOrigin::SaleAllocation(split.allocation_of(barter.id()).unwrap().id())
            })
            .unwrap();

        let (title_id, contract_id) = locked(patch(&kit, end_by_price(&split)).await);

        assert_eq!(title_id, Some(offset_receivable.id()));
        assert_eq!(contract_id, Some(barter.id()));
        assert!(
            kit.store
                .state()
                .offsets
                .iter()
                .all(|offset| !offset.is_removed())
        );
    }

    #[tokio::test]
    async fn the_contract_of_a_partial_share_takes_the_whole_sale_and_ends_the_other_shares() {
        let kit = Kit::new();
        let kept = fixed_contract(&kit);
        let other = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = split(&kit, &sale, &[(&kept, sacks(40)), (&other, sacks(30))]).await;
        let partial = split.allocation_of(kept.id()).unwrap().id();

        let whole = patch(
            &kit,
            UpdateSaleRequest {
                contract_id: Some(kept.id()),
                version: Some(split.version()),
                confirm_end_allocations: Some(true),
                ..request(split.id())
            },
        )
        .await
        .unwrap();

        let active = whole.allocations().active();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].target_id(), kept.id());
        assert_eq!(active[0].quantity(), sacks(100));
        assert_ne!(active[0].id(), partial);
        assert_eq!(whole.status(), CommercialStatus::Priced);
        let live = kit.store.active_titles();
        assert_eq!(live.len(), 1);
        assert_eq!(
            live[0].origin(),
            TitleOrigin::SaleAllocation(active[0].id())
        );
        assert_eq!(live[0].amount(), 100 * 12_000);
    }

    #[tokio::test]
    async fn a_split_moved_whole_past_its_contract_asks_and_is_saved_once_confirmed() {
        let kit = Kit::new();
        let small = kit.contract(
            ContractKind::Sale,
            60,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = split(&kit, &sale, &[(&small, sacks(40))]).await;

        let whole = |confirm| UpdateSaleRequest {
            contract_id: Some(small.id()),
            version: Some(split.version()),
            confirm_end_allocations: Some(true),
            confirm_over_contract: confirm,
            ..request(split.id())
        };

        let over = over_contract(patch(&kit, whole(None)).await);
        assert_eq!(over[0].excess, sacks(40));
        assert!(kit.store.state().offsets.is_empty());

        let saved = patch(&kit, whole(Some(true))).await.unwrap();
        assert_eq!(saved.contract_id(), Some(small.id()));
    }

    #[tokio::test]
    async fn a_whole_load_changes_contract_and_price_with_the_request_of_before_the_split() {
        let kit = Kit::new();
        let to_be_fixed = |kit: &Kit| {
            kit.contract(
                ContractKind::Sale,
                1_000,
                Pricing::ToBeFixed,
                PaymentModality::OnFixation,
                Some(0),
                None,
            )
        };
        let (first, second) = (to_be_fixed(&kit), to_be_fixed(&kit));
        kit.fixation(&first, 60, 13_000, "2026-03-05");
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        for contract in [&first, &second] {
            let moved = patch(
                &kit,
                UpdateSaleRequest {
                    contract_id: Some(contract.id()),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap();
            assert_eq!(moved.contract_id(), Some(contract.id()));
        }

        let priced = patch(
            &kit,
            UpdateSaleRequest {
                price_per_sack: Some(6_500),
                ..request(sale.id())
            },
        )
        .await
        .unwrap();

        assert_eq!(priced.status(), CommercialStatus::Priced);
        assert!(priced.allocations().active().is_empty());
        let open: Vec<(TitleOrigin, i64)> = kit
            .store
            .active_titles()
            .iter()
            .filter(|title| title.open_amount() > 0)
            .map(|title| (title.origin(), title.open_amount()))
            .collect();
        assert_eq!(open, [(TitleOrigin::Sale(sale.id()), 650_000)]);
    }

    #[tokio::test]
    async fn a_fixation_receivable_with_only_a_reversed_share_does_not_lock_the_split() {
        let kit = Kit::new();
        let to_be_fixed = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        kit.fixation(&to_be_fixed, 60, 13_000, "2026-03-05");
        let first = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let second = kit.sale(kit.buyer, 100, "2026-03-11T15:00:00Z");
        let first = split(&kit, &first, &[(&to_be_fixed, sacks(20))]).await;
        let second = split(&kit, &second, &[(&to_be_fixed, sacks(30))]).await;

        patch(&kit, end_by_price(&first)).await.unwrap();
        patch(&kit, end_by_price(&second)).await.unwrap();

        let fixed = kit
            .store
            .active_titles()
            .into_iter()
            .find(|title| matches!(title.origin(), TitleOrigin::Fixation(_)))
            .unwrap();
        assert_eq!((fixed.amount(), fixed.open_amount()), (650_000, 0));
        assert_eq!(kit.store.state().offsets.len(), 2);
    }

    #[tokio::test]
    async fn a_waiting_sale_to_a_producer_still_takes_a_typed_price() {
        use crate::application::usecases::fixtures::moment;
        use crate::enterprise::entities::sale::SaleDraft;
        use shared_kernel::value_objects::MovementKind;

        let kit = Kit::new();
        let sale = Sale::new(SaleDraft {
            company_id: kit.company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Transfer,
            ticket_id: None,
            buyer_id: Some(kit.producer),
            product_id: kit.soybean.id,
            quantity: sacks(10),
            occurred_at: moment("2026-03-05T15:00:00Z"),
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        kit.store_sale(&sale);

        let priced = patch(
            &kit,
            UpdateSaleRequest {
                price_per_sack: Some(6_500),
                ..request(sale.id())
            },
        )
        .await
        .unwrap();

        assert_eq!(priced.status(), CommercialStatus::Priced);
        assert_eq!(priced.value(), Some(65_000));
    }

    mod brokerage {
        use super::*;
        use crate::application::usecases::fixtures::moment;
        use crate::enterprise::entities::commission::Commission;
        use crate::enterprise::entities::contract::Contract;
        use crate::enterprise::entities::sale::SaleDraft;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;
        use crate::enterprise::value_objects::title_kind::TitleKind;
        use shared_kernel::value_objects::MovementKind;

        fn sale_of_grams(kit: &Kit, grams: i64, occurred_at: &str) -> Sale {
            let sale = Sale::new(SaleDraft {
                company_id: kit.company_id,
                movement_id: Uuid::now_v7(),
                movement_kind: MovementKind::Exit,
                ticket_id: None,
                buyer_id: Some(kit.buyer),
                product_id: kit.soybean.id,
                quantity: grams,
                occurred_at: moment(occurred_at),
                harvest_id: Some(kit.harvest.id),
            })
            .unwrap();
            kit.store_sale(&sale);
            sale
        }

        fn sale_contract(kit: &Kit, pricing: Pricing) -> Contract {
            let modality = if pricing.is_to_be_fixed() {
                PaymentModality::OnFixation
            } else {
                PaymentModality::OnDelivery
            };
            kit.contract(ContractKind::Sale, 1_000, pricing, modality, None, None)
        }

        async fn update(kit: &Kit, request: UpdateSaleRequest) -> Result<Sale, UseCaseError> {
            let version = kit
                .repositories
                .sales
                .find(kit.company_id, request.id)
                .await
                .unwrap()
                .map(|sale| sale.version());
            let request = UpdateSaleRequest {
                version: request.version.or(version),
                confirm_end_allocations: request.confirm_end_allocations.or(Some(true)),
                ..request
            };
            UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request)
                .await
                .map(|response| response.data)
        }

        async fn allocate(kit: &Kit, sale: &Sale, contract: &Contract) -> Sale {
            update(
                kit,
                UpdateSaleRequest {
                    contract_id: Some(contract.id()),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap()
        }

        #[tokio::test]
        async fn each_sale_allocated_to_a_brokered_contract_grows_the_brokers_payable() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let first = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            let second = sale_of_grams(&kit, 27_450_000, "2026-03-12T15:00:00Z");

            allocate(&kit, &first, &contract).await;
            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.amount(), 5_000);
            allocate(&kit, &second, &contract).await;

            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.amount(), 9_575);
            assert_eq!(payable.kind(), TitleKind::Payable);
            assert_eq!(payable.partner_id(), Some(kit.broker));
            assert_eq!(
                payable.description(),
                "Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)"
            );
            assert_eq!(payable.installments().len(), 1);
            assert_eq!(payable.installments()[0].due_on(), date("2026-06-30"));
            let category = kit
                .store
                .state()
                .categories
                .clone()
                .into_iter()
                .find(|category| category.id() == payable.category_id())
                .unwrap();
            assert_eq!(category.name(), "Comissão de corretagem");
            let values: Vec<Option<i64>> =
                kit.commissions().iter().map(Commission::value).collect();
            assert_eq!(values, [Some(5_000), Some(4_575)]);
            assert_eq!(kit.commissions()[0].earned_on(), date("2026-03-10"));
        }

        #[tokio::test]
        async fn the_commission_is_earned_by_the_sales_allocation_to_the_contract() {
            use crate::enterprise::value_objects::commission_origin::CommissionOrigin;

            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            kit.brokerage(&contract, CommissionRate::PerSack(10), None);
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            let allocated = allocate(&kit, &sale, &contract).await;

            let commissions = kit.commissions();
            assert_eq!(commissions.len(), 1);
            assert_eq!(
                commissions[0].origin(),
                CommissionOrigin::SaleAllocation(allocated.whole_allocation_id().unwrap())
            );
            assert_eq!(commissions[0].value(), Some(5_000));
        }

        #[tokio::test]
        async fn a_payable_already_paid_grows_with_the_next_delivery() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let first = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            let second = sale_of_grams(&kit, 27_450_000, "2026-03-12T15:00:00Z");
            allocate(&kit, &first, &contract).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);

            allocate(&kit, &second, &contract).await;

            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.amount(), 9_575);
            assert_eq!(payable.settled(), 5_000);
            assert_eq!(payable.installments().len(), 1);
        }

        #[tokio::test]
        async fn a_broker_who_waits_for_the_harvest_earns_with_no_payable() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), None);
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            let commissions = kit.commissions();
            assert_eq!(commissions.len(), 1);
            assert_eq!(commissions[0].status(), CommissionStatus::Earned);
            assert_eq!(commissions[0].value(), Some(5_000));
            assert!(kit.broker_payable(brokerage.id()).is_none());
        }

        #[tokio::test]
        async fn a_sale_of_a_contract_without_a_broker_earns_nothing() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            assert!(kit.commissions().is_empty());
            assert!(kit.brokerages().is_empty());
        }

        #[tokio::test]
        async fn a_percentage_is_valued_on_the_value_of_the_priced_sale() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(6_500));
            let brokerage = kit.brokerage(
                &contract,
                CommissionRate::Percentage(50),
                Some("2026-06-30"),
            );
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            let commission = &kit.commissions()[0];
            assert_eq!(commission.value(), Some(16_250));
            assert_eq!(commission.status(), CommissionStatus::Earned);
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 16_250);
        }

        #[tokio::test]
        async fn a_percentage_waits_while_the_sale_waits_for_its_fixations() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::ToBeFixed);
            kit.brokerage(
                &contract,
                CommissionRate::Percentage(50),
                Some("2026-06-30"),
            );
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            let commission = &kit.commissions()[0];
            assert_eq!(commission.status(), CommissionStatus::Pending);
            assert_eq!(commission.value(), None);
        }

        #[tokio::test]
        async fn a_percentage_is_valued_at_once_when_fixations_already_price_all_of_the_sale() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::ToBeFixed);
            let brokerage = kit.brokerage(
                &contract,
                CommissionRate::Percentage(50),
                Some("2026-06-30"),
            );
            kit.fixation(&contract, 600, 6_500, "2026-03-05");
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            let commission = &kit.commissions()[0];
            assert_eq!(commission.status(), CommissionStatus::Earned);
            assert_eq!(commission.value(), Some(16_250));
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 16_250);
        }

        #[tokio::test]
        async fn a_pending_sale_moved_to_another_brokered_contract_earns_there_and_leaves_the_old_one()
         {
            let kit = Kit::new();
            let first = sale_contract(&kit, Pricing::ToBeFixed);
            let second = sale_contract(&kit, Pricing::ToBeFixed);
            let old = kit.brokerage(&first, CommissionRate::PerSack(10), Some("2026-06-30"));
            let new = kit.brokerage(&second, CommissionRate::PerSack(20), Some("2026-07-31"));
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            allocate(&kit, &sale, &first).await;
            assert_eq!(kit.broker_payable(old.id()).unwrap().amount(), 5_000);

            allocate(&kit, &sale, &second).await;

            let commissions = kit.commissions();
            assert_eq!(commissions.len(), 2);
            assert_eq!(commissions[0].brokerage_id(), old.id());
            assert_eq!(commissions[0].status(), CommissionStatus::Reversed);
            assert_eq!(commissions[1].brokerage_id(), new.id());
            assert_eq!(commissions[1].status(), CommissionStatus::Earned);
            assert_eq!(commissions[1].value(), Some(10_000));
            assert!(kit.broker_payable(old.id()).is_none());
            assert_eq!(kit.broker_payable(new.id()).unwrap().amount(), 10_000);
        }

        #[tokio::test]
        async fn a_pending_sale_leaving_a_brokered_contract_reverses_its_commission() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::ToBeFixed);
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            allocate(&kit, &sale, &contract).await;

            update(
                &kit,
                UpdateSaleRequest {
                    price_per_sack: Some(13_000),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap();

            assert_eq!(kit.commissions()[0].status(), CommissionStatus::Reversed);
            assert!(kit.broker_payable(brokerage.id()).is_none());
        }

        #[tokio::test]
        async fn a_pending_sale_whose_commission_was_forgiven_keeps_its_contract_with_the_not_charged_text()
         {
            use crate::application::usecases::not_charged::origin_guard::testing::{
                assert_refused_for_not_charged, not_charge,
            };

            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::ToBeFixed);
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            allocate(&kit, &sale, &contract).await;
            not_charge(&kit, &kit.broker_payable(brokerage.id()).unwrap(), 5_000).await;
            let commits = kit.store.commits();

            let result = update(
                &kit,
                UpdateSaleRequest {
                    price_per_sack: Some(13_000),
                    ..request(sale.id())
                },
            )
            .await;

            assert_refused_for_not_charged(result);
            assert_eq!(kit.store.commits(), commits);
            assert_eq!(kit.commissions()[0].status(), CommissionStatus::Earned);
        }

        #[tokio::test]
        async fn a_pending_sale_whose_commission_was_paid_keeps_its_contract() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::ToBeFixed);
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            allocate(&kit, &sale, &contract).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);

            let result = update(
                &kit,
                UpdateSaleRequest {
                    price_per_sack: Some(13_000),
                    ..request(sale.id())
                },
            )
            .await;

            assert!(matches!(
                result,
                Err(UseCaseError::Detailed(detailed)) if detailed.code == "title_has_settlements"
            ));
            assert_eq!(kit.commissions()[0].status(), CommissionStatus::Earned);
        }

        #[tokio::test]
        async fn the_record_of_an_allocation_that_earns_names_the_broker() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            kit.brokerage(&contract, CommissionRate::PerSack(10), None);
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            let action = kit
                .store
                .actions()
                .into_iter()
                .find(|action| action.action == "finance.sale.update")
                .unwrap();
            assert!(action.subject_ids.contains(&kit.broker));
            assert_eq!(
                action.after.as_ref().unwrap()["commissions"][0]["commissions"][0]["value"],
                5_000
            );
        }

        #[tokio::test]
        async fn a_typed_remainder_then_a_whole_contract_leaves_no_money_of_its_own_under_origin_sale()
         {
            use crate::application::usecases::sale::set_allocations::{
                SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
            };
            use crate::enterprise::value_objects::commission_origin::CommissionOrigin;

            let kit = Kit::new();
            let waiting = sale_contract(&kit, Pricing::ToBeFixed);
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let sale = sale_of_grams(&kit, 6_000_000, "2026-03-10T15:00:00Z");
            let typed = SetSaleAllocationsUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.fiscal_notes.clone(),
            )
            .handle(
                &kit.owner(),
                SetSaleAllocationsRequest {
                    id: sale.id(),
                    version: sale.version(),
                    allocations: vec![LineRequest {
                        contract_id: waiting.id(),
                        quantity: sacks(40),
                    }],
                    remainder_price_per_sack: Some(6_000),
                    confirm_over_contract: false,
                    confirm_end_allocations: false,
                    correction: None,
                },
            )
            .await
            .unwrap()
            .data;
            assert!(
                kit.store
                    .live_titles()
                    .iter()
                    .any(|title| title.origin() == TitleOrigin::Sale(sale.id()))
            );

            let whole = allocate(&kit, &typed, &contract).await;

            let allocation_id = whole.whole_allocation().unwrap().id();
            assert!(whole.holds_legacy_money(allocation_id));
            let receivables: Vec<TitleOrigin> = kit
                .store
                .active_titles()
                .iter()
                .filter(|title| title.kind() == TitleKind::Receivable)
                .map(Title::origin)
                .collect();
            assert_eq!(
                receivables,
                vec![TitleOrigin::SaleAllocation(allocation_id)]
            );
            let live: Vec<CommissionOrigin> = kit
                .commissions()
                .iter()
                .filter(|commission| commission.status() != CommissionStatus::Canceled)
                .map(Commission::origin)
                .collect();
            assert_eq!(live, vec![CommissionOrigin::SaleAllocation(allocation_id)]);
        }
    }
}
