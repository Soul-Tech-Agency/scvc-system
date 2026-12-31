use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    Counterparties, OnTheirCard, account_not_offered, audit_readers, side_purged,
    title_has_settlements,
};
use crate::application::repositories::traits::document_repository::RefundProof;
use crate::application::repositories::traits::unit_of_work::{Changes, HeldRefundProof, Stored};
use crate::application::usecases::card::{bill_touches, purchase_has_refund, purchase_to_undo};
use crate::application::usecases::paid_by_other::installment_marked;
use crate::application::usecases::payment_load::PaidLoad;
use crate::application::usecases::refund_proof::{
    REFUND_PROOF_ACTIVE, asks_proof, reason_of_reversal, refuse_two_statements, require,
};
use crate::application::usecases::refuse_hidden_pay;
use crate::application::usecases::reversal::retire_undone;
use crate::application::usecases::sharing::{SHARED_ACCOUNT_USE, Sharing, both_companies};
use crate::enterprise::entities::intercompany_payment::PaymentSide;
use crate::enterprise::entities::settlement::told_reversal;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub struct RemoveIntercompanyPaymentRequest {
    pub id: Uuid,
    pub reason: String,
}

pub struct RemoveIntercompanyPaymentUseCase {
    sharing: Sharing,
    refund_proof: bool,
    refund_amount_confirmed: bool,
    no_money_moved: bool,
    wrong_data: bool,
}

fn may_reverse_as_expense(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require("settlement:delete")?;
    actor.require(SHARED_ACCOUNT_USE)
}

impl RemoveIntercompanyPaymentUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self {
            sharing,
            refund_proof: REFUND_PROOF_ACTIVE,
            refund_amount_confirmed: false,
            no_money_moved: false,
            wrong_data: false,
        }
    }

    /// The person saw that the proof's amount is not the payment's and reverses anyway.
    pub fn confirming_refund_amount(mut self, confirmed: bool) -> Self {
        self.refund_amount_confirmed = confirmed;
        self
    }

    /// The person states that the payment was typed by mistake: no money left the account, so
    /// there is no proof to ask for.
    pub fn stating_no_money_moved(mut self, stated: bool) -> Self {
        self.no_money_moved = stated;
        self
    }

    /// The payment exists and was typed with something wrong, so there is no return to prove. The
    /// owners are told by the bell, which reads the action's own name.
    pub fn stating_wrong_data(mut self, stated: bool) -> Self {
        self.wrong_data = stated;
        self
    }

    /// The estorno (ADR 0025 Delta 2 D2.2), answered by the active company's side. B: 403
    /// permission, 404, 422 side purged, 422 no shared owner, 422 settled debt. A, an owner only:
    /// 403, 404, 422 side purged, 422 settled debt; no shared-owner check. One commit removes B's
    /// settlement (its installment opens again), A's transaction and both inter-company titles.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveIntercompanyPaymentRequest,
    ) -> Result<(), UseCaseError> {
        let user_id = actor.caller().require_user()?;
        if may_reverse_as_expense(actor).is_err() {
            actor.require_owner()?;
        }
        let stated = self.no_money_moved || self.wrong_data;
        refuse_two_statements(self.no_money_moved, self.wrong_data)?;
        let reason = reason_of_reversal(&request.reason, stated)?;
        let company_id = actor.company_id();
        let repositories = &self.sharing.repositories;
        refuse_hidden_pay(repositories, actor, request.id, "intercompany_payment").await?;
        let mut payment = repositories
            .sharing
            .intercompany_payment(company_id, request.id)
            .await?
            .filter(|payment| !payment.is_reversed())
            .ok_or(UseCaseError::NotFound("intercompany_payment"))?;
        let side = payment
            .side_of(company_id)
            .ok_or(UseCaseError::NotFound("intercompany_payment"))?;
        match side {
            PaymentSide::Expense => may_reverse_as_expense(actor)?,
            PaymentSide::Account => actor.require_owner()?,
        }
        let snapshots = payment.snapshots().clone();
        let settled_on = payment.settled_on();
        let (Some(expense), Some(account)) = (payment.expense(), payment.account()) else {
            return Err(side_purged());
        };
        if side == PaymentSide::Expense
            && !self
                .sharing
                .owners
                .share_an_owner(account.company_id, expense.company_id)
                .await?
        {
            return Err(account_not_offered());
        }

        if !repositories
            .sharing
            .intercompany_refunds_of(company_id, &[payment.id()])
            .await?
            .is_empty()
        {
            return Err(purchase_has_refund());
        }

        let mut settlement = repositories
            .settlements
            .find(expense.company_id, expense.settlement_id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        let mut expense_title = repositories
            .titles
            .find_any(expense.company_id, settlement.title_id())
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let mut payable = repositories
            .titles
            .find_any(expense.company_id, expense.payable_title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let mut receivable = repositories
            .titles
            .find_any(account.company_id, account.receivable_title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        if payable.has_settlements() || receivable.has_settlements() {
            return Err(title_has_settlements());
        }
        let mut transaction = repositories
            .transactions
            .find(account.company_id, account.transaction_id)
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;

        let on_card = repositories
            .credit_cards
            .entry_of(account.company_id, transaction.id())
            .await?
            .is_some();
        let counterparties = Counterparties {
            account_company_id: account.company_id,
            account_company_name: &snapshots.account_company_name,
            expense_company_name: &snapshots.expense_company_name,
            card: on_card.then_some(OnTheirCard::Reversal),
            by_account_side: side == PaymentSide::Account,
        };

        if expense_title
            .owed_after(settlement.installment_number(), settlement.created_at())
            .is_some()
        {
            return Err(installment_marked(match side {
                PaymentSide::Expense => " na sua empresa",
                PaymentSide::Account => " na outra empresa",
            }));
        }
        let proof =
            if self.refund_proof && !stated && asks_proof(expense_title.origin(), &settlement) {
                Some(
                    repositories
                        .documents
                        .refund_proof(expense.company_id, settlement.id())
                        .await?,
                )
            } else {
                None
            };
        let paid = settlement.net();
        expense_title.unsettle(settlement.installment_number(), settlement.amount())?;
        settlement.remove(&reason);
        if self.no_money_moved {
            settlement.state_no_money_moved();
        }
        transaction.reverse(Some(if self.wrong_data {
            format!("O pagamento existe e foi lançado com dado errado: {reason}")
        } else {
            told_reversal(reason.clone(), self.no_money_moved)
        }));
        payable.remove();
        receivable.remove();
        payment.reverse(user_id, Utc::now());

        let other = payment.other_company_id(side).unwrap_or(company_id);
        let copy = |own_side: PaymentSide, ids: serde_json::Value| {
            let mut after = json!({
                "side": side.as_str(),
                "other_company_name": payment.other_company_name(own_side),
                "account_name": payment.snapshots().account_name,
                "description": payment.snapshots().description,
                "net": payment.net_amount(),
                "settled_on": payment.settled_on(),
                "records": ids,
                "reversal_reason": reason,
            });
            if self.no_money_moved {
                after["no_money_moved"] = json!(true);
            }
            if self.wrong_data {
                after["wrong_data"] = json!(true);
            }
            ActionPerformed::new(
                actor,
                if self.wrong_data {
                    "finance.intercompany_payment.remove_wrong_data"
                } else {
                    "finance.intercompany_payment.remove"
                },
                "intercompany_payment",
                payment.id(),
            )
            .after(after)
            .personal_fields(["/description", "/account_name", "/reversal_reason"])
            .read_permission(audit_readers(payment.payroll()))
        };
        let expense_copy = copy(
            PaymentSide::Expense,
            match &proof {
                Some(RefundProof::Attached(files)) => json!({
                    "settlement_id": expense.settlement_id,
                    "title_id": expense_title.id(),
                    "payable_title_id": expense.payable_title_id,
                    "refund_document_ids": files
                        .iter()
                        .map(|file| file.document_id)
                        .collect::<Vec<_>>(),
                }),
                _ => json!({
                    "settlement_id": expense.settlement_id,
                    "title_id": expense_title.id(),
                    "payable_title_id": expense.payable_title_id,
                }),
            },
        )
        .subject_ids(expense_title.partner_id());
        let account_copy = copy(
            PaymentSide::Account,
            json!({
                "account_id": account.account_id,
                "transaction_id": account.transaction_id,
                "receivable_title_id": account.receivable_title_id,
            }),
        );
        let (own, theirs) = match side {
            PaymentSide::Expense => (expense_copy, account_copy),
            PaymentSide::Account => (account_copy, expense_copy),
        };

        let mut periods = vec![PeriodTouch::month(expense.company_id, settled_on)];
        if !on_card {
            periods.push(PeriodTouch::month(account.company_id, settled_on));
        }
        let mut changes = Changes {
            periods,
            actions: both_companies(actor, other, own, theirs),
            intercompany_payments: vec![Stored::Changed(payment)],
            titles: vec![
                Stored::Changed(expense_title),
                Stored::Changed(payable),
                Stored::Changed(receivable),
            ],
            settlements: vec![Stored::Changed(settlement)],
            transactions: vec![Stored::Changed(transaction)],
            ..Changes::default()
        };
        counterparties.check_months(repositories, &changes).await?;
        let purchase = purchase_to_undo(repositories, account.company_id, account.transaction_id)
            .await
            .map_err(|refused| counterparties.on_card(refused))?;
        if let Some((lock, card, mut entry)) = purchase {
            changes.periods.extend(bill_touches(&card, &entry));
            changes.credit.locks.push(lock);
            entry.reverse();
            changes.credit.entries.push(Stored::Changed(entry));
        }
        retire_undone(repositories, actor, PaidLoad::Named(None), &mut changes).await?;
        counterparties.check(repositories, &changes).await?;
        if let Some(proof) = proof {
            let there = match side {
                PaymentSide::Expense => None,
                PaymentSide::Account => Some(snapshots.expense_company_name.as_str()),
            };
            let files = require(proof, there, paid, self.refund_amount_confirmed)?;
            changes.refund_proofs.push(HeldRefundProof {
                company_id: expense.company_id,
                settlement_id: expense.settlement_id,
                files,
            });
        }
        counterparties.commit(repositories, changes).await?;
        Ok(())
    }
}

#[cfg(test)]
impl RemoveIntercompanyPaymentUseCase {
    /// Lets the tests ask for the proof while a release has it off.
    pub fn asking_refund_proof(mut self) -> Self {
        self.refund_proof = true;
        self
    }
}
