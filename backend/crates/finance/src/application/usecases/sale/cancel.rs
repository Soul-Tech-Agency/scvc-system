use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::sale_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::brokerage::{
    self, bill_months, books_json, brokers, write_books,
};
use crate::application::usecases::commercial::{
    fixation_titles, release_fixation_items, sale_title_origins,
};
use crate::application::usecases::company_withdrawal::{
    TypedAnswer, company_withdrawal_json, recipient,
};
use crate::application::usecases::contract_advance::undo_deduction::give_back_deductions;
use crate::application::usecases::not_charged::origin_guard::settled_refusal;
use crate::application::usecases::period_lock::refuse_closed;
use crate::application::usecases::reversal::{asked_by, reversals_json, reverse_title};
use crate::application::usecases::{Ports, Repositories, invalid};
use crate::enterprise::entities::company_withdrawal::{CompanyWithdrawal, WithdrawalAnswer};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::{Title, title_has_settlements};
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;

pub struct CancelSaleRequest {
    pub id: Uuid,
}

pub struct CancelSaleResponse {
    pub data: Sale,
}

pub struct CancelSaleUseCase {
    repositories: Repositories,
    answer: Option<(Ports, TypedAnswer)>,
}

impl CancelSaleUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            answer: None,
        }
    }

    /// The grain left and it was no sale: with why. Without it, the grain waits for the answer.
    pub fn answering(self, ports: Ports, answer: TypedAnswer) -> Self {
        Self {
            answer: Some((ports, answer)),
            ..self
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CancelSaleRequest,
    ) -> Result<CancelSaleResponse, UseCaseError> {
        actor.require("sale:update")?;

        let stored = self
            .repositories
            .sales
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sale"))?;
        let mut sale = stored.clone();
        sale.cancel()?;
        let answer = self.checked_answer(actor, &stored).await?;
        let month = PeriodTouch::month(sale.company_id(), sale.sold_on());
        refuse_closed(&self.repositories, &[month]).await?;
        let cause = asked_by(actor, ReversalReason::SaleCanceled);
        let mut books = brokerage::undo(
            &self.repositories,
            actor.company_id(),
            &brokerage::sale_commission_origins(&stored),
            Some(cause),
        )
        .await?;
        for book in &mut books {
            book.reconcile()?;
        }
        let bills = bill_months(&books);
        refuse_closed(&self.repositories, &bills).await?;

        let mut changes = Changes::default();
        let titles = fixation_titles(&self.repositories, actor.company_id(), &stored).await?;
        if let Err(blocking) = release_fixation_items(
            stored.fixation_items(),
            stored.id(),
            &titles,
            cause,
            &mut changes,
        ) {
            return Err(self.refusal(actor, blocking).await);
        }
        let mut receivables = self
            .repositories
            .titles
            .by_origins(actor.company_id(), &sale_title_origins(&stored))
            .await?;
        receivables.sort_by_key(Title::id);
        for mut receivable in receivables {
            let months = give_back_deductions(
                &self.repositories,
                actor,
                cause.created_by,
                &mut receivable,
                &mut changes,
            )
            .await?;
            refuse_closed(&self.repositories, &months).await?;
            changes.periods.extend(months);
            if receivable.has_settlements() {
                return Err(self.refusal(actor, receivable.id()).await);
            }
            reverse_title(receivable, cause, Some(stored.id()), None, &mut changes)?;
        }
        let withdrawal = self.withdrawal_of(&sale, answer).await?;
        let answered = withdrawal
            .as_ref()
            .map(Stored::entity)
            .filter(|withdrawal| withdrawal.answer.is_some());
        let mut after = sale_json(&sale);
        if let Some(object) = after.as_object_mut() {
            if let Some(withdrawal) = &withdrawal {
                object.insert(
                    "company_withdrawal".to_string(),
                    company_withdrawal_json(withdrawal.entity()),
                );
            }
            if !books.is_empty() {
                object.insert("commissions".to_string(), books_json(&books));
            }
            if !changes.offsets.is_empty() {
                object.insert("reversals".to_string(), reversals_json(&changes));
            }
        }
        changes.actions.push(
            ActionPerformed::new(actor, "finance.sale.cancel", "sale", sale.id())
                .before(sale_json(&stored))
                .after(after)
                .personal_fields(answered.map(|_| "/company_withdrawal/reason"))
                .read_permission("sale:read")
                .subject_ids(
                    sale.buyer_id()
                        .into_iter()
                        .chain(brokers(&books))
                        .chain(answered.and_then(recipient)),
                ),
        );
        let contract_ids: Vec<Uuid> = stored.allocated_contract_ids().collect();
        if !contract_ids.is_empty() {
            changes.touched_contracts.extend(
                self.repositories
                    .contracts
                    .find_many(actor.company_id(), &contract_ids)
                    .await?,
            );
        }
        changes.periods.push(month);
        changes.periods.extend(bills);
        changes.sales.push(Stored::Changed(sale.clone()));
        changes.company_withdrawals.extend(withdrawal);
        write_books(&books, &mut changes);
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(CancelSaleResponse { data: sale })
    }

    async fn checked_answer(
        &self,
        actor: &Actor,
        sale: &Sale,
    ) -> Result<Option<WithdrawalAnswer>, UseCaseError> {
        let Some((ports, answer)) = &self.answer else {
            return Ok(None);
        };
        if sale.movement_kind() != MovementKind::Exit {
            return Err(invalid(
                "purpose",
                "Venda a produtor não vira retirada da companhia.",
            ));
        }
        Ok(Some(answer.check(actor, ports).await?))
    }

    /// What stands of the grain that left: a sale to a producer left nothing, and an exit made a
    /// sale by hand ("Foi venda") already has its row.
    async fn withdrawal_of(
        &self,
        sale: &Sale,
        answer: Option<WithdrawalAnswer>,
    ) -> Result<Option<Stored<CompanyWithdrawal>>, UseCaseError> {
        if sale.movement_kind() != MovementKind::Exit {
            return Ok(None);
        }
        let stored = self
            .repositories
            .company_withdrawals
            .by_movement(sale.company_id(), sale.movement_id())
            .await?;
        Ok(Some(match stored {
            Some(mut withdrawal) => {
                withdrawal.lose_sale(answer);
                Stored::Changed(withdrawal)
            }
            None => Stored::New(CompanyWithdrawal::of_canceled_sale(sale, answer)),
        }))
    }

    async fn refusal(&self, actor: &Actor, title_id: Uuid) -> UseCaseError {
        settled_refusal(
            &self.repositories,
            actor.company_id(),
            &[title_id],
            title_has_settlements(),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{
        Kit, assert_typed_text_is_personal, date, moment, sacks,
    };
    use crate::enterprise::entities::sale::SaleDraft;
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::company_withdrawal_status::CompanyWithdrawalStatus;
    use crate::enterprise::value_objects::withdrawal_purpose::WithdrawalPurpose;

    const WHY: &str = "Festa da comunidade";

    fn donation(recipient_id: Option<Uuid>) -> TypedAnswer {
        TypedAnswer {
            purpose: Some("donation".to_string()),
            reason: Some(WHY.to_string()),
            recipient_id,
        }
    }

    async fn cancel_with(
        kit: &Kit,
        actor: &Actor,
        sale: &Sale,
        answer: Option<TypedAnswer>,
    ) -> Result<Sale, UseCaseError> {
        let mut usecase = CancelSaleUseCase::new(kit.repositories.clone());
        if let Some(answer) = answer {
            usecase = usecase.answering(kit.ports.clone(), answer);
        }
        usecase
            .handle(actor, CancelSaleRequest { id: sale.id() })
            .await
            .map(|response| response.data)
    }

    fn sale_to_a_producer(kit: &Kit) -> Sale {
        let sale = Sale::new(SaleDraft {
            company_id: kit.company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Transfer,
            ticket_id: None,
            buyer_id: Some(kit.producer),
            product_id: kit.soybean.id,
            quantity: sacks(10),
            occurred_at: moment("2026-03-10T15:00:00Z"),
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        kit.store_sale(&sale);
        sale
    }

    #[tokio::test]
    async fn the_grain_of_a_canceled_sale_waits_for_why_it_left_with_no_bill() {
        let kit = Kit::new();
        let sale = kit.sale_without_buyer(100, "2026-03-10T15:00:00Z");

        cancel_with(&kit, &kit.owner(), &sale, None).await.unwrap();

        let rows = kit.store.state().company_withdrawals.clone();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].status, CompanyWithdrawalStatus::Waiting);
        assert_eq!(rows[0].answer, None);
        assert_eq!(rows[0].movement_id, sale.movement_id());
        assert_eq!(
            (rows[0].quantity, rows[0].withdrawn_on),
            (sacks(100), date("2026-03-10"))
        );
        assert!(kit.store.titles().is_empty());
        let action = &kit.store.actions()[0];
        assert_eq!(
            action.after.as_ref().unwrap()["company_withdrawal"]["status"],
            "waiting"
        );
    }

    #[tokio::test]
    async fn a_sale_canceled_with_the_reason_says_why_the_grain_left_in_one_step() {
        let kit = Kit::new();
        let sale = kit.sale_without_buyer(100, "2026-03-10T15:00:00Z");
        let person = kit.member(&["sale:update"]);

        let canceled = cancel_with(&kit, &person, &sale, Some(donation(Some(kit.producer))))
            .await
            .unwrap();

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        let row = kit.store.state().company_withdrawals[0].clone();
        assert_eq!(row.status, CompanyWithdrawalStatus::Answered);
        let answer = row.answer.unwrap();
        assert_eq!(answer.purpose, WithdrawalPurpose::Donation);
        assert_eq!(answer.reason, WHY);
        assert_eq!(answer.recipient_id, Some(kit.producer));
        assert_eq!(answer.answered_by, person.user_id());
        assert!(kit.store.titles().is_empty());
        assert_eq!(kit.store.action_names(), ["finance.sale.cancel"]);
        let action = &kit.store.actions()[0];
        assert_typed_text_is_personal(action, &[WHY]);
        assert_eq!(action.read_permission.as_deref(), Some("sale:read"));
        assert_eq!(action.subject_ids, [kit.producer]);
    }

    #[tokio::test]
    async fn a_sale_to_a_producer_leaves_no_withdrawal_and_takes_no_reason() {
        let kit = Kit::new();
        let sale = sale_to_a_producer(&kit);

        assert!(matches!(
            cancel_with(&kit, &kit.owner(), &sale, Some(donation(None))).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "purpose",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);

        let canceled = cancel_with(&kit, &kit.owner(), &sale, None).await.unwrap();

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        assert!(kit.store.state().company_withdrawals.is_empty());
        let action = &kit.store.actions()[0];
        assert!(
            action
                .after
                .as_ref()
                .unwrap()
                .get("company_withdrawal")
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_refused_reason_cancels_nothing() {
        let kit = Kit::new();
        let sale = kit.sale_without_buyer(100, "2026-03-10T15:00:00Z");
        let typed = |purpose: Option<&str>, reason: Option<&str>| TypedAnswer {
            purpose: purpose.map(str::to_string),
            reason: reason.map(str::to_string),
            recipient_id: None,
        };
        let long = "a".repeat(201);

        for (answer, wrong) in [
            (typed(None, Some(WHY)), "purpose"),
            (typed(Some("gift"), Some(WHY)), "purpose"),
            (typed(None, Some(" ")), "purpose"),
            (typed(Some("donation"), None), "reason"),
            (typed(Some("donation"), Some(" ")), "reason"),
            (typed(Some("donation"), Some(&long)), "reason"),
        ] {
            assert!(
                matches!(
                    cancel_with(&kit, &kit.owner(), &sale, Some(answer.clone())).await,
                    Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) if field == wrong
                ),
                "{answer:?}"
            );
        }
        assert!(matches!(
            cancel_with(
                &kit,
                &kit.owner(),
                &sale,
                Some(donation(Some(Uuid::now_v7())))
            )
            .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        kit.store.close_month(kit.company_id, date("2026-03-01"));
        assert!(matches!(
            cancel_with(&kit, &kit.owner(), &sale, Some(donation(None))).await,
            Err(UseCaseError::PeriodClosed { .. })
        ));

        assert_eq!(kit.store.commits(), 0);
        assert_eq!(kit.store.state().sales, [sale]);
        assert!(kit.store.state().company_withdrawals.is_empty());
    }

    #[tokio::test]
    async fn a_sale_of_a_closed_month_is_not_canceled() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        assert!(matches!(
            CancelSaleUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
        ));
        assert_eq!(kit.store.state().sales, [sale]);
    }

    #[tokio::test]
    async fn a_pending_exit_that_is_not_a_sale_is_canceled() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        let canceled = CancelSaleUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["sale:update"]),
                CancelSaleRequest { id: sale.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        assert_eq!(kit.store.action_names(), ["finance.sale.cancel"]);
    }

    #[tokio::test]
    async fn a_priced_sale_is_not_canceled_by_hand() {
        let kit = Kit::new();
        let mut sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        sale.price_typed(6_500, None).unwrap();
        kit.store_sale(&sale);

        assert!(matches!(
            CancelSaleUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "sale_not_pending",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_sale_update() {
        let kit = Kit::new();

        assert!(matches!(
            CancelSaleUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["sale:read"]),
                    CancelSaleRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("sale:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_buyer_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        CancelSaleUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.buyer]);
    }

    #[tokio::test]
    async fn the_audit_of_a_sale_without_a_buyer_names_nobody() {
        let kit = Kit::new();
        let sale = kit.sale_without_buyer(100, "2026-03-10T15:00:00Z");

        CancelSaleUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
            .await
            .unwrap();

        assert!(kit.store.actions()[0].subject_ids.is_empty());
    }

    #[tokio::test]
    async fn canceling_a_sale_reverses_its_commission_and_takes_it_off_the_payable() {
        use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;

        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
        let sale = kit.sale(kit.buyer, 500, "2026-03-10T15:00:00Z");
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
        assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);

        CancelSaleUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
            .await
            .unwrap();

        assert_eq!(kit.commissions()[0].status(), CommissionStatus::Reversed);
        assert!(kit.broker_payable(brokerage.id()).is_none());
        let action = kit.store.actions().last().unwrap().clone();
        assert_eq!(action.action, "finance.sale.cancel");
        assert!(action.subject_ids.contains(&kit.broker));
    }
}
