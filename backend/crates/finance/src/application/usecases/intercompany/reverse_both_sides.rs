//! Undoing a balance paid in two companies at once (SOC-22): both settlements and both
//! transactions leave, and both titles open again, in one commit or not at all.
use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::PAYROLL_READ;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::both_sides::{require_there, save_both};
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::paid_by_other::{installment_marked, may_be_payroll};
use crate::application::usecases::period_lock::check_undone_accounts;
use crate::application::usecases::settlement::settlement_json;
use crate::application::usecases::sharing::both_companies;
use crate::application::usecases::title::check_version;
use crate::application::usecases::{Repositories, refuse_hidden_pay, rule};
use crate::enterprise::entities::intercompany_settlement::{
    IntercompanySettlement, PairKind, PairReversal,
};
use crate::enterprise::entities::settlement::{Settlement, reversal_reason};
use crate::enterprise::entities::title::Title;
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

const SIDE_PURGED: &str =
    "A outra companhia foi excluída. Estorne esta baixa pela conta, só nesta companhia.";
const NOT_ALLOWED_THERE: &str =
    "Para estornar o acerto nas duas companhias, você precisa poder estornar baixas nas duas.";

pub struct ReverseBothSidesRequest {
    pub id: Uuid,
    pub reason: String,
    /// The active company's title's.
    pub version: i64,
}

pub struct ReverseBothSidesUseCase {
    repositories: Repositories,
    owners: Arc<dyn OwnerDirectory>,
}

/// One company's rows of the pair, as read.
struct Half {
    title: Title,
    settlement: Settlement,
    transaction: Option<Transaction>,
}

impl ReverseBothSidesUseCase {
    pub fn new(repositories: Repositories, owners: Arc<dyn OwnerDirectory>) -> Self {
        Self {
            repositories,
            owners,
        }
    }

    /// From either company, by who may undo settlements in both.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReverseBothSidesRequest,
    ) -> Result<IntercompanySettlement, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        actor.require("settlement:delete")?;
        let reason = reversal_reason(&request.reason)?;
        let company_id = actor.company_id();
        let not_found = || UseCaseError::NotFound("intercompany_settlement");
        let mut pair = self
            .repositories
            .sharing
            .intercompany_settlement(company_id, request.id, PairKind::Payment)
            .await?
            .filter(|pair| !pair.is_reversed())
            .ok_or_else(not_found)?;
        let own_settlement = pair.record_of(company_id).ok_or_else(not_found)?;
        refuse_hidden_pay(
            &self.repositories,
            actor,
            own_settlement,
            "intercompany_settlement",
        )
        .await?;
        let there = pair
            .other_side(company_id)
            .cloned()
            .ok_or_else(|| rule("intercompany_settlement_side_purged", SIDE_PURGED))?;
        require_there(
            self.owners.as_ref(),
            there.company_id,
            user_id,
            "settlement:delete",
            NOT_ALLOWED_THERE,
        )
        .await?;

        let own = self.half(company_id, own_settlement).await?;
        check_version(&own.title, Some(request.version))?;
        let other = self.half(there.company_id, there.record_id).await?;
        pair.reverse(PairReversal {
            reversed_by: user_id,
            reversed_at: Utc::now(),
            reason: reason.clone(),
        });

        let own_name = pair.other_company_name(there.company_id);
        let other_name = pair.other_company_name(company_id);
        let companies = [(company_id, own_name), (there.company_id, other_name)];
        let readers = if may_be_payroll(&self.repositories, actor, &own.title).await? {
            PAYROLL_READ
        } else {
            "title:read"
        };
        let mut changes = Changes {
            periods: companies
                .iter()
                .map(|(company_id, _)| PeriodTouch::month(*company_id, pair.settled_on))
                .collect(),
            intercompany_settlements: vec![Stored::Changed(pair.clone())],
            ..Changes::default()
        };
        let own_copy = undo(
            actor,
            own,
            &reason,
            &pair,
            other_name,
            readers,
            &mut changes,
        )?;
        let other_copy = undo(
            actor,
            other,
            &reason,
            &pair,
            own_name,
            readers,
            &mut changes,
        )?;
        changes.actions = both_companies(actor, there.company_id, own_copy, other_copy);
        check_undone_accounts(&self.repositories, &changes).await?;
        save_both(&self.repositories, companies, pair.settled_on, changes).await?;
        Ok(pair)
    }

    async fn half(&self, company_id: Uuid, settlement_id: Uuid) -> Result<Half, UseCaseError> {
        let settlement = self
            .repositories
            .settlements
            .find(company_id, settlement_id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        let title = self
            .repositories
            .titles
            .find_any(company_id, settlement.title_id())
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        if title
            .owed_after(settlement.installment_number(), settlement.created_at())
            .is_some()
        {
            return Err(installment_marked(""));
        }
        let transaction = self
            .repositories
            .transactions
            .of_settlement(company_id, settlement_id)
            .await?;
        Ok(Half {
            title,
            settlement,
            transaction,
        })
    }
}

/// Adds one company's undone rows to the commit and answers its audit copy, with its own ids and
/// the other company's name only.
fn undo(
    actor: &Actor,
    half: Half,
    reason: &str,
    pair: &IntercompanySettlement,
    other_company_name: &str,
    readers: &str,
    changes: &mut Changes,
) -> Result<ActionPerformed, UseCaseError> {
    let Half {
        mut title,
        mut settlement,
        transaction,
    } = half;
    let before = settlement_json(&settlement);
    title.unsettle(settlement.installment_number(), settlement.amount())?;
    settlement.remove(reason);
    let copy = ActionPerformed::new(
        actor,
        "finance.settlement.remove",
        "settlement",
        settlement.id(),
    )
    .before(before)
    .after(json!({
        "settlement": settlement_json(&settlement),
        "transaction_id": transaction.as_ref().map(Transaction::id),
        "reversal_reason": reason,
        "intercompany_settlement_id": pair.id,
        "other_company_name": other_company_name,
    }))
    .personal_fields(["/reversal_reason"])
    .read_permission(readers);
    changes.titles.push(Stored::Changed(title));
    changes.settlements.push(Stored::Changed(settlement));
    if let Some(mut transaction) = transaction {
        transaction.remove();
        changes.transactions.push(Stored::Changed(transaction));
    }
    Ok(copy)
}
