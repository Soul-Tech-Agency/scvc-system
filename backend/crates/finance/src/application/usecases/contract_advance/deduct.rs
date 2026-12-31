use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{CONTRACT_ADVANCE_ACTIVE, require_person, unavailable};
use crate::application::repositories::traits::contract_repository::ContractAdvanceLine;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::not_charged::{offset_summary, title_summary};
use crate::application::usecases::reversal::waits_only_for_its_payments;
use crate::application::usecases::title::check_version;
use crate::application::usecases::{
    Repositories, attempt_of, invalid, period_lock, refuse_hidden_pay, rule,
};
use crate::enterprise::entities::contract_advance::{AdvanceMoveTarget, ContractAdvanceMove};
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::title::{Title, title_has_reimbursement, title_reversed};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct DeductAdvanceRequest {
    pub title_id: Uuid,
    pub version: i64,
    pub amount: i64,
    pub retry: Option<RequestKey>,
}

pub struct DeductAdvanceResponse {
    pub title_id: Uuid,
    /// What the bill still owes.
    pub open_amount: i64,
    /// What the contract still has in advance.
    pub balance: i64,
    /// An earlier request with the same key deducted it; this one saved nothing.
    pub replayed: bool,
}

/// Pays a bill of a contract's load with what was advanced on that contract, the oldest money
/// first. No account moves: it moved when the advance was made.
pub struct DeductAdvanceUseCase {
    repositories: Repositories,
    active: bool,
}

/// The contract whose load the bill is of; `None` for any other bill, a fixation's too.
async fn contract_of(
    repositories: &Repositories,
    title: &Title,
) -> Result<Option<Uuid>, UseCaseError> {
    let company_id = title.company_id();
    Ok(match title.origin() {
        TitleOrigin::Purchase(id) => repositories
            .purchases
            .find(company_id, id)
            .await?
            .and_then(|purchase| purchase.contract_id()),
        TitleOrigin::Sale(id) => repositories
            .sales
            .find(company_id, id)
            .await?
            .and_then(|sale| sale.contract_id()),
        TitleOrigin::SaleAllocation(id) => {
            let sales = repositories
                .sales
                .sales_of_allocations(company_id, &[id])
                .await?;
            let sale = match sales.get(&id) {
                Some(sale_id) => repositories.sales.find(company_id, *sale_id).await?,
                None => None,
            };
            sale.and_then(|sale| {
                sale.allocations()
                    .active()
                    .iter()
                    .find(|allocation| allocation.id() == id)
                    .map(|allocation| allocation.target_id())
            })
        }
        _ => None,
    })
}

fn balance(lines: &[ContractAdvanceLine]) -> i64 {
    lines.iter().map(ContractAdvanceLine::balance).sum()
}

impl DeductAdvanceUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            active: CONTRACT_ADVANCE_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DeductAdvanceRequest,
    ) -> Result<DeductAdvanceResponse, UseCaseError> {
        let user_id = require_person(actor, "settlement:create")?;
        if !self.active {
            return Err(unavailable());
        }
        let attempt = attempt_of(actor, request.retry.as_ref())?;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        let replayed = matches!(outcome, Outcome::Replayed(_));
        let title = self.title(actor, request.title_id).await?;
        let lines = match contract_of(&self.repositories, &title).await? {
            Some(contract_id) => {
                self.repositories
                    .contracts
                    .advances(actor.company_id(), &[contract_id])
                    .await?
            }
            None => Vec::new(),
        };
        Ok(DeductAdvanceResponse {
            title_id: title.id(),
            open_amount: title.open_amount(),
            balance: balance(&lines),
            replayed,
        })
    }

    async fn title(&self, actor: &Actor, id: Uuid) -> Result<Title, UseCaseError> {
        refuse_hidden_pay(&self.repositories, actor, id, "title").await?;
        self.repositories
            .titles
            .find(actor.company_id(), id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &DeductAdvanceRequest,
        attempt: Option<&Attempt>,
    ) -> Result<(), UseCaseError> {
        if request.amount <= 0 {
            return Err(invalid("amount", "Informe um valor maior que zero."));
        }
        capped_money("amount", request.amount)?;
        let company_id = actor.company_id();
        let mut title = self.title(actor, request.title_id).await?;
        check_version(&title, Some(request.version))?;
        if title.is_reversed() {
            return Err(title_reversed().into());
        }
        if title.is_reimbursed() {
            return Err(title_has_reimbursement().into());
        }
        if waits_only_for_its_payments(&self.repositories, &title).await? {
            return Err(rule(
                "contract_advance_bill_undone",
                "A operação desta conta foi desfeita, então ela não recebe mais pagamentos.",
            ));
        }
        let Some(contract_id) = contract_of(&self.repositories, &title).await? else {
            return Err(rule(
                "contract_advance_other_bill",
                "O adiantamento só pode ser abatido da conta de uma carga do mesmo contrato.",
            ));
        };
        let lines = self
            .repositories
            .contracts
            .advances(company_id, &[contract_id])
            .await?;
        let balance_before = balance(&lines);
        if request.amount > balance_before {
            return Err(invalid("amount", "O valor passa do saldo do adiantamento."));
        }
        if request.amount > title.open_amount() {
            return Err(invalid("amount", "O valor passa do que falta nesta conta."));
        }

        let deducted_on = today();
        let mut changes = Changes::default();
        let mut offsets = Vec::new();
        let mut missing = request.amount;
        for line in &lines {
            let part = line.balance().min(missing);
            if part <= 0 {
                continue;
            }
            missing -= part;
            let planned = Offset::deduct_advance(&mut title, part, deducted_on, user_id)?;
            offsets.push(json!({
                "advance_id": line.advance.id,
                "offset": offset_summary(&planned.offset),
            }));
            changes
                .contract_advance_moves
                .push(Stored::New(ContractAdvanceMove {
                    id: Uuid::now_v7(),
                    company_id,
                    advance_id: line.advance.id,
                    target: AdvanceMoveTarget::Deduction {
                        offset_id: planned.offset.id(),
                    },
                    amount: part,
                    moved_on: deducted_on,
                    created_by: user_id,
                    created_at: shared_kernel::now(),
                    reversed: None,
                }));
            changes.offsets.push(Stored::New(planned.offset));
            changes
                .settlements
                .extend(planned.settlements.into_iter().map(Stored::New));
        }

        let mut people = self
            .repositories
            .contracts
            .people(company_id, &[contract_id])
            .await?;
        people.extend(title.partner_id());
        people.sort_unstable();
        people.dedup();
        let action = ActionPerformed::new(
            actor,
            "finance.contract_advance.deduct",
            "contract",
            contract_id,
        )
        .after(json!({
            "title": title_summary(&title),
            "amount": request.amount,
            "advance_deductions": offsets,
            "balance_before": balance_before,
            "balance_after": balance_before - request.amount,
        }))
        .personal_fields(["/title/description"])
        .read_permission("title:read")
        .subject_ids(people);
        changes.actions.push(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), title.id()));
        changes
            .periods
            .push(PeriodTouch::month(company_id, deducted_on));
        changes.titles.push(Stored::Changed(title));
        period_lock::commit(&self.repositories, changes).await?;
        Ok(())
    }
}

#[cfg(test)]
impl DeductAdvanceUseCase {
    /// Lets the tests deduct while a release has the advances off.
    pub fn allowing_advances(mut self) -> Self {
        self.active = true;
        self
    }
}
