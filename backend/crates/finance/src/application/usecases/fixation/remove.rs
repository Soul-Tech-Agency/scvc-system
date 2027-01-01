use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::fixation_json;
use crate::application::ports::fiscal_note_directory::FiscalNoteDirectory;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::brokerage::{
    Book, bill_months, books_json, contract_sale_delivery, move_deliveries, settle_books,
    write_books,
};
use crate::application::usecases::commercial::title_of;
use crate::application::usecases::not_charged::origin_guard::settled_refusal;
use crate::application::usecases::period_lock::refuse_closed;
use crate::application::usecases::reversal::{asked_by, reverse_title};
use crate::application::usecases::sale::invoiced::refuse_release;
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::commission::{Commission, Delivery};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::{Title, title_has_settlements};
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::reopen_reason::ReopenReason;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct RemoveFixationRequest {
    pub id: Uuid,
    /// Why, 10 to 5,000 characters; the screen always sends it.
    pub reason: Option<String>,
}

pub struct RemoveFixationResponse {
    pub data: Fixation,
}

pub struct RemoveFixationUseCase {
    repositories: Repositories,
    ports: Ports,
    fiscal_notes: Arc<dyn FiscalNoteDirectory>,
}

impl RemoveFixationUseCase {
    pub fn new(
        repositories: Repositories,
        ports: Ports,
        fiscal_notes: Arc<dyn FiscalNoteDirectory>,
    ) -> Self {
        Self {
            repositories,
            ports,
            fiscal_notes,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveFixationRequest,
    ) -> Result<RemoveFixationResponse, UseCaseError> {
        actor.require("fixation:delete")?;
        let reason = request
            .reason
            .as_deref()
            .map(ReopenReason::parse)
            .transpose()?;

        let fixation = self
            .repositories
            .fixations
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("fixation"))?;
        let used = self
            .repositories
            .fixations
            .used(actor.company_id(), &[fixation.id()])
            .await?
            .get(&fixation.id())
            .copied()
            .unwrap_or(0);
        let title = title_of(
            &self.repositories,
            actor.company_id(),
            TitleOrigin::Fixation(fixation.id()),
        )
        .await?;
        let mut months = vec![PeriodTouch::month(actor.company_id(), fixation.fixed_on())];
        refuse_closed(&self.repositories, &months).await?;
        let contract = self
            .repositories
            .contracts
            .find(actor.company_id(), fixation.contract_id())
            .await?;
        let (sales, books) = match &contract {
            Some(contract) if used > 0 => self.release_loads(actor, contract, &fixation).await?,
            _ => (Vec::new(), Vec::new()),
        };
        let sale_ids: Vec<Uuid> = sales.iter().map(Sale::id).collect();
        let title_ids: Vec<Uuid> = title.iter().map(|title| title.id()).collect();
        let reversed: i64 = self
            .repositories
            .settlements
            .not_charged_shares(actor.company_id(), &title_ids)
            .await?
            .iter()
            .map(|share| share.reversed)
            .sum();
        let settled = title.as_ref().filter(|title| title.settled() > reversed);
        let paid = match settled {
            Some(title) => Some(
                settled_refusal(
                    &self.repositories,
                    actor.company_id(),
                    &[title.id()],
                    title_has_settlements(),
                )
                .await,
            ),
            None => None,
        };
        refuse_release(self.fiscal_notes.as_ref(), actor, &sale_ids, paid.as_ref()).await?;
        if let Some(paid) = paid {
            return Err(paid);
        }
        let history = match &title {
            Some(title) => {
                self.repositories
                    .settlements
                    .has_offset_history(actor.company_id(), title.id())
                    .await?
            }
            None => false,
        };
        let open = title.as_ref().map_or(0, Title::open_amount);
        let keeps_title = used > 0 || history;
        months.extend(load_months(&sales));
        months.extend(bill_months(&books));
        let mut after = json!({ "reason": reason.as_ref().map(ReopenReason::as_str) });
        if let Some(object) = after.as_object_mut() {
            if !sale_ids.is_empty() {
                object.insert("released_sale_ids".to_string(), json!(sale_ids));
            }
            if !books.is_empty() {
                object.insert("commissions".to_string(), books_json(&books));
            }
        }

        let people = self
            .repositories
            .contracts
            .people(actor.company_id(), &[fixation.contract_id()])
            .await?;
        let mut changes = Changes::audited(
            ActionPerformed::new(actor, "finance.fixation.remove", "fixation", fixation.id())
                .before(json!({
                    "fixation": fixation_json(&fixation),
                    "title_id": title.as_ref().map(|title| title.id()),
                }))
                .after(after)
                .personal_fields(["/reason"])
                .read_permission("fixation:read")
                .subject_ids(people),
        );
        if keeps_title {
            if let Some(title) = title.filter(|_| open > 0) {
                let cause = asked_by(actor, ReversalReason::FixationReleased);
                let part = Some((open, fixation.fixed_on()));
                let sale_id = sales.first().map(Sale::id);
                reverse_title(title, cause, sale_id, part, &mut changes)?;
            }
        } else if let Some(title) = title {
            crate::application::usecases::title::purge::audit_purged_links(
                &self.repositories,
                actor,
                &title,
                &mut changes,
            )
            .await?;
            crate::application::usecases::shareholder::audit_purged_marks(
                &self.repositories,
                actor,
                &title,
                &mut changes,
            )
            .await?;
            changes.purged_titles.push(title);
        }
        changes.periods.extend(months);
        write_books(&books, &mut changes);
        changes.sales.extend(sales.into_iter().map(Stored::Changed));
        changes.deleted_fixations.push(fixation.clone());
        changes.touched_contracts.extend(contract);
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(crate::application::usecases::shareholder::purge_refusal)?;

        Ok(RemoveFixationResponse { data: fixation })
    }

    /// The loads the fixation priced, sent back to waiting for a price, and the percentage
    /// commissions on them, reversed and waiting again: what was paid of one stays paid and is
    /// proposed as a debit of its broker. One of a broker who left with a choice stays as it is.
    async fn release_loads(
        &self,
        actor: &Actor,
        contract: &Contract,
        fixation: &Fixation,
    ) -> Result<(Vec<Sale>, Vec<Book>), UseCaseError> {
        let company_id = actor.company_id();
        let mut released = Vec::new();
        let mut deliveries = Vec::new();
        for mut sale in self
            .repositories
            .sales
            .of_contract(company_id, contract.id())
            .await?
        {
            let priced = sale.items().iter().any(|item| {
                item.fixation_id() == Some(fixation.id()) && sale.stands(item.allocation_id())
            });
            if !priced {
                continue;
            }
            sale.release_fixation(fixation.id());
            deliveries.push(contract_sale_delivery(&sale, contract.id()));
            released.push(sale);
        }
        refuse_closed(&self.repositories, &load_months(&released)).await?;
        let decided: Vec<Uuid> = self
            .repositories
            .brokerages
            .of_contract(company_id, contract.id())
            .await?
            .iter()
            .filter(|brokerage| brokerage.leftover().is_some())
            .map(Brokerage::id)
            .collect();
        let of = |delivery: &Delivery| std::iter::once(delivery.origin).chain(delivery.alternate);
        let origins: Vec<CommissionOrigin> = self
            .repositories
            .commissions
            .of_deliveries(
                company_id,
                &deliveries.iter().flat_map(of).collect::<Vec<_>>(),
            )
            .await?
            .iter()
            .filter(|commission| {
                commission.status().is_active()
                    && matches!(commission.rate(), CommissionRate::Percentage(_))
                    && !decided.contains(&commission.brokerage_id())
            })
            .map(Commission::origin)
            .collect();
        if origins.is_empty() {
            return Ok((released, Vec::new()));
        }
        let earned: Vec<(Contract, Delivery)> = deliveries
            .into_iter()
            .filter(|delivery| of(delivery).any(|origin| origins.contains(&origin)))
            .map(|delivery| (contract.clone(), delivery))
            .collect();
        let cause = asked_by(actor, ReversalReason::FixationReleased);
        let mut books = move_deliveries(
            &self.repositories,
            company_id,
            &origins,
            Some(cause),
            &earned,
        )
        .await?;
        settle_books(&mut books, &self.repositories, &self.ports, actor).await?;
        refuse_closed(&self.repositories, &bill_months(&books)).await?;
        Ok((released, books))
    }
}

/// Sending a load back to waiting for its price changes the month it was sold in.
fn load_months(sales: &[Sale]) -> Vec<PeriodTouch> {
    sales
        .iter()
        .map(|sale| PeriodTouch::month(sale.company_id(), sale.sold_on()))
        .collect()
}

#[cfg(test)]
mod tests {
    use shared_kernel::{DomainError, PathMessage};

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn contract(kit: &Kit) -> crate::enterprise::entities::contract::Contract {
        kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        )
    }

    #[tokio::test]
    async fn a_fixation_of_a_closed_month_is_not_deleted() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        assert!(matches!(
            RemoveFixationUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.fiscal_notes.clone()
            )
            .handle(
                &kit.owner(),
                RemoveFixationRequest {
                    id: fixation.id(),
                    reason: None,
                },
            )
            .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
        ));
        assert_eq!(kit.store.state().fixations.len(), 1);
    }

    #[tokio::test]
    async fn deletes_a_fixation_that_priced_nothing() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");

        RemoveFixationUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.fiscal_notes.clone(),
        )
        .handle(
            &kit.member(&["fixation:delete"]),
            RemoveFixationRequest {
                id: fixation.id(),
                reason: None,
            },
        )
        .await
        .unwrap();

        assert!(kit.store.state().fixations.is_empty());
    }

    #[tokio::test]
    async fn a_removal_names_the_buyer_and_the_broker_in_the_history() {
        let kit = Kit::new();
        let contract = contract(&kit);
        kit.brokerage(&contract, CommissionRate::PerSack(10), None);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");

        RemoveFixationUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.fiscal_notes.clone(),
        )
        .handle(
            &kit.owner(),
            RemoveFixationRequest {
                id: fixation.id(),
                reason: None,
            },
        )
        .await
        .unwrap();

        let actions = kit.store.actions();
        let removal = actions
            .iter()
            .find(|action| action.action == "finance.fixation.remove")
            .unwrap();
        assert_eq!(removal.subject_ids, [kit.buyer, kit.broker]);
    }

    #[tokio::test]
    async fn removing_a_fixation_sends_its_load_back_to_waiting_for_a_price() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
        let sale = kit.sale(kit.buyer, 50, "2026-03-11T15:00:00Z");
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

        RemoveFixationUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.fiscal_notes.clone(),
        )
        .handle(
            &kit.owner(),
            RemoveFixationRequest {
                id: fixation.id(),
                reason: None,
            },
        )
        .await
        .unwrap();

        let state = kit.store.state();
        assert!(state.fixations.is_empty());
        assert_eq!(state.sales[0].status(), CommercialStatus::Pending);
        assert_eq!(state.sales[0].unpriced_quantity(), sacks(50));
        assert!(state.titles.iter().all(|title| title.open_amount() == 0));
    }

    #[tokio::test]
    async fn a_fixation_with_money_received_is_not_deleted() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
        let sale = kit.sale(kit.buyer, 50, "2026-03-11T15:00:00Z");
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
        kit.pay(&kit.store.live_titles()[0], 1);
        let commits = kit.store.commits();

        let refused = RemoveFixationUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.fiscal_notes.clone(),
        )
        .handle(
            &kit.owner(),
            RemoveFixationRequest {
                id: fixation.id(),
                reason: None,
            },
        )
        .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), commits);
    }

    #[tokio::test]
    async fn a_fixation_that_priced_loads_with_an_nfe_is_not_deleted() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
        let mut loads = Vec::new();
        for _ in 0..2 {
            let sale = kit.sale(kit.buyer, 50, "2026-03-11T15:00:00Z");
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
            loads.push(sale.id());
        }
        kit.pay(&kit.store.live_titles()[0], 1);
        let issued = kit.fiscal_notes.issue_for_sale(kit.company_id, loads[0]);
        let sent = kit.fiscal_notes.send_for_sale(kit.company_id, loads[1]);
        let commits = kit.store.commits();

        for (actor, text, notes) in [
            (
                kit.member(&["fixation:delete", "invoice:read"]),
                "Esta fixação deu o preço de vendas com nota fiscal autorizada ou em processamento na SEFAZ: 1203, 1204. Cancele as notas antes de remover a fixação. A conta já tem baixas. Estorne as baixas antes.",
                vec![&issued, &sent],
            ),
            (
                kit.member(&["fixation:delete"]),
                "Esta fixação deu o preço de vendas com nota fiscal autorizada ou em processamento na SEFAZ. Peça a quem cuida das notas para cancelar as notas antes de remover a fixação. A conta já tem baixas. Estorne as baixas antes.",
                Vec::new(),
            ),
        ] {
            let refused = RemoveFixationUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.fiscal_notes.clone(),
            )
            .handle(
                &actor,
                RemoveFixationRequest {
                    id: fixation.id(),
                    reason: None,
                },
            )
            .await;
            let Err(UseCaseError::Detailed(refusal)) = refused else {
                panic!("the removal was not refused");
            };
            assert_eq!(refusal.code, "sale_invoiced");
            assert_eq!(refusal.message, text);
            let named: Vec<PathMessage> = notes
                .into_iter()
                .flat_map(|note| {
                    [
                        PathMessage::new("invoice_id", note.invoice_id.to_string()),
                        PathMessage::new("invoice_number", note.number.as_str()),
                    ]
                })
                .collect();
            assert_eq!(refusal.details, named);
        }
        assert_eq!(kit.store.commits(), commits);
    }

    #[tokio::test]
    async fn a_fixation_that_priced_a_load_of_a_closed_month_is_not_deleted() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
        let sale = kit.sale(kit.buyer, 50, "2026-02-11T15:00:00Z");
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
        kit.store.close_month(kit.company_id, date("2026-02-01"));

        let refused = RemoveFixationUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.fiscal_notes.clone(),
        )
        .handle(
            &kit.owner(),
            RemoveFixationRequest {
                id: fixation.id(),
                reason: None,
            },
        )
        .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-02-01")
        ));
        assert_eq!(kit.store.state().fixations.len(), 1);
    }

    #[tokio::test]
    async fn a_removal_keeps_why_as_personal_data() {
        let kit = Kit::new();
        let contract = contract(&kit);
        let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");

        RemoveFixationUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.fiscal_notes.clone(),
        )
        .handle(
            &kit.owner(),
            RemoveFixationRequest {
                id: fixation.id(),
                reason: Some("Preço digitado errado.".to_string()),
            },
        )
        .await
        .unwrap();

        let actions = kit.store.actions();
        let removal = actions
            .iter()
            .find(|action| action.action == "finance.fixation.remove")
            .unwrap();
        assert_eq!(
            removal.after,
            Some(serde_json::json!({ "reason": "Preço digitado errado." }))
        );
        assert_eq!(removal.personal_fields, ["/reason"]);
        assert_eq!(removal.read_permission.as_deref(), Some("fixation:read"));
    }

    #[tokio::test]
    async fn requires_fixation_delete() {
        let kit = Kit::new();

        assert!(matches!(
            RemoveFixationUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.fiscal_notes.clone()
            )
            .handle(
                &kit.member(&["fixation:create"]),
                RemoveFixationRequest {
                    id: Uuid::now_v7(),
                    reason: None,
                }
            )
            .await,
            Err(UseCaseError::Forbidden("fixation:delete"))
        ));
    }
}
