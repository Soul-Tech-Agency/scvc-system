use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{CUSTOMER_CREDIT_ACTIVE, check_left, credit_of, require_person, unavailable};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::not_charged::{offset_summary, title_summary};
use crate::application::usecases::reversal::waits_only_for_its_payments;
use crate::application::usecases::title::check_version;
use crate::application::usecases::{Repositories, invalid, period_lock, refuse_hidden_pay, rule};
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::partner_credit::{CreditMoveTarget, PartnerCreditMove};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_kind::TitleKind;

pub struct UseCreditRequest {
    pub credit_id: Uuid,
    pub title_id: Uuid,
    pub version: i64,
    pub amount: i64,
}

/// Pays a bill of the customer with what he left. No money moves: it came in with the payment the
/// credit was kept from.
pub struct UseCreditUseCase {
    repositories: Repositories,
    active: bool,
}

impl UseCreditUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            active: CUSTOMER_CREDIT_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UseCreditRequest,
    ) -> Result<PartnerCreditMove, UseCaseError> {
        let user_id = require_person(actor, "settlement:create")?;
        if !self.active {
            return Err(unavailable());
        }
        if request.amount <= 0 {
            return Err(invalid("amount", "Informe um valor maior que zero."));
        }
        capped_money("amount", request.amount)?;
        let company_id = actor.company_id();
        let line = credit_of(&self.repositories, actor, request.credit_id).await?;
        refuse_hidden_pay(&self.repositories, actor, request.title_id, "title").await?;
        let mut title = self
            .repositories
            .titles
            .find(company_id, request.title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        if title.kind() != TitleKind::Receivable
            || title.partner_id() != Some(line.credit.partner_id)
            || title.origin().is_intercompany()
        {
            return Err(rule(
                "customer_credit_other_partner",
                "O crédito só pode ser usado em uma conta a receber do mesmo cliente.",
            ));
        }
        check_version(&title, Some(request.version))?;
        if waits_only_for_its_payments(&self.repositories, &title).await? {
            return Err(rule(
                "customer_credit_bill_undone",
                "A operação desta conta foi desfeita, então ela não recebe mais pagamentos.",
            ));
        }
        check_left(&line, request.amount)?;

        let planned = Offset::use_credit(&mut title, request.amount, today(), user_id)?;
        let entry = PartnerCreditMove {
            id: Uuid::now_v7(),
            company_id,
            credit_id: line.credit.id,
            target: CreditMoveTarget::Use {
                offset_id: planned.offset.id(),
            },
            amount: request.amount,
            moved_on: planned.offset.settled_on(),
            created_by: user_id,
            created_at: shared_kernel::now(),
            undone: None,
        };
        let action = ActionPerformed::new(
            actor,
            "finance.partner_credit.use",
            "partner_credit",
            line.credit.id,
        )
        .after(json!({
            "move_id": entry.id,
            "title": title_summary(&title),
            "offset": offset_summary(&planned.offset),
            "balance_before": line.balance(),
            "balance_after": line.balance() - entry.amount,
        }))
        .personal_fields(["/title/description"])
        .read_permission("title:read")
        .subject_ids([line.credit.partner_id]);
        let mut changes = Changes::audited(action);
        changes
            .periods
            .push(PeriodTouch::month(company_id, entry.moved_on));
        changes.titles.push(Stored::Changed(title));
        changes.offsets.push(Stored::New(planned.offset));
        changes
            .settlements
            .extend(planned.settlements.into_iter().map(Stored::New));
        changes
            .partner_credit_moves
            .push(Stored::New(entry.clone()));
        period_lock::commit(&self.repositories, changes).await?;
        Ok(entry)
    }
}

#[cfg(test)]
impl UseCreditUseCase {
    /// As a release that has the customer's credit off.
    pub fn without_credit(mut self) -> Self {
        self.active = false;
        self
    }
}
