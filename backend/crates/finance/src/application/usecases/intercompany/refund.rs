use chrono::{NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    Counterparties, OnTheirCard, audit_readers, may_refund, may_refund_now, refund_side_purged,
};
use crate::application::repositories::traits::credit_card_repository::RefundChange;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::{
    bill_touches, bills_of, card_of_entry, credit_not_offered, over_purchase,
};
use crate::application::usecases::sharing::{Sharing, both_companies};
use crate::application::usecases::{
    attempt_of, invalid, record_removed, refuse_hidden_pay, rule, system_category_of,
};
use crate::enterprise::entities::credit_card::{CardEntry, ExpenseRefund, RefundOrigin};
use crate::enterprise::entities::intercompany_payment::PaymentSide;
use crate::enterprise::entities::intercompany_refund::{
    IntercompanyRefund, RefundAccountSide, RefundExpenseSide,
};
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::calendar::check_not_future;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::text::{MAX_LENGTH, shortened};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct RegisterIntercompanyRefundRequest {
    pub payment_id: Uuid,
    pub amount: i64,
    pub refunded_on: NaiveDate,
    pub retry: RequestKey,
}

#[derive(Debug)]
pub struct RegisterIntercompanyRefundResponse {
    pub data: IntercompanyRefund,
    /// The refund an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterIntercompanyRefundUseCase {
    sharing: Sharing,
}

/// A short copy of the expense's description. What may be payroll isn't named.
fn described(start: &str, payroll: bool, description: &str) -> String {
    if payroll {
        return start.to_string();
    }
    shortened(&format!("{start}: {description}"), MAX_LENGTH)
}

impl RegisterIntercompanyRefundUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    /// A refund the bank printed on A's card of what B bought with it (ADR 0053 D10, AC-36b), in
    /// one commit: A's credit on the bill, B's expense lowered on that date, the debt between the
    /// two lowered on both sides and, for what it doesn't cover, A's debt to B. What depends on B
    /// is checked before anything that A's card refuses.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterIntercompanyRefundRequest,
    ) -> Result<RegisterIntercompanyRefundResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        if may_refund(actor, "settlement:create").is_err() {
            actor.require_owner()?;
        }
        if !self.sharing.credit_offered {
            return Err(credit_not_offered());
        }
        let attempt = attempt_of(actor, Some(&request.retry))?;
        let repositories = &self.sharing.repositories;
        refuse_hidden_pay(
            repositories,
            actor,
            request.payment_id,
            "intercompany_payment",
        )
        .await?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| repositories.write_idempotency.find(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(data) => Ok(RegisterIntercompanyRefundResponse {
                data,
                replayed: false,
            }),
            Outcome::Replayed(id) => Ok(RegisterIntercompanyRefundResponse {
                data: repositories
                    .sharing
                    .intercompany_refund(actor.company_id(), id)
                    .await?
                    .filter(|refund| !refund.is_reversed())
                    .ok_or_else(record_removed)?,
                replayed: true,
            }),
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &RegisterIntercompanyRefundRequest,
        attempt: Option<&Attempt>,
    ) -> Result<IntercompanyRefund, UseCaseError> {
        let company_id = actor.company_id();
        let repositories = &self.sharing.repositories;
        let payment = repositories
            .sharing
            .intercompany_payment(company_id, request.payment_id)
            .await?
            .filter(|payment| !payment.is_reversed())
            .ok_or(UseCaseError::NotFound("intercompany_payment"))?;
        let side = payment
            .side_of(company_id)
            .ok_or(UseCaseError::NotFound("intercompany_payment"))?;
        match side {
            PaymentSide::Expense => may_refund(actor, "settlement:create")?,
            PaymentSide::Account => actor.require_owner()?,
        }
        let (Some(expense), Some(account)) = (payment.expense(), payment.account()) else {
            return Err(refund_side_purged());
        };
        let offer_use = may_refund_now(
            &self.sharing,
            actor,
            side,
            expense.company_id,
            account.company_id,
            account.account_id,
        )
        .await?;

        capped_money("amount", request.amount)?;
        let purchase = repositories
            .credit_cards
            .entry_of(account.company_id, account.transaction_id)
            .await?
            .ok_or_else(|| {
                rule(
                    "intercompany_refund_card_only",
                    "Só uma compra no cartão de crédito da outra companhia recebe reembolso.",
                )
            })?;
        if request.refunded_on < payment.settled_on() {
            return Err(invalid(
                "refunded_on",
                "A data do reembolso não pode ser anterior à compra.",
            ));
        }
        check_not_future(request.refunded_on, "refunded_on")?;
        let refunded: i64 = repositories
            .sharing
            .intercompany_refunds_of(company_id, &[payment.id()])
            .await?
            .iter()
            .map(|refund| refund.amount)
            .sum();
        if request.amount > payment.net_amount() - refunded {
            return Err(over_purchase());
        }

        let snapshots = payment.snapshots();
        let counterparties = Counterparties {
            account_company_id: account.company_id,
            account_company_name: &snapshots.account_company_name,
            expense_company_name: &snapshots.expense_company_name,
            card: Some(OnTheirCard::Refund),
            by_account_side: side == PaymentSide::Account,
        };
        let mut changes = Changes {
            offer_uses: offer_use.into_iter().collect(),
            periods: vec![PeriodTouch::month(expense.company_id, request.refunded_on)],
            ..Changes::default()
        };
        counterparties.check_months(repositories, &changes).await?;

        let payable = repositories
            .titles
            .find_any(expense.company_id, expense.payable_title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let receivable = repositories
            .titles
            .find_any(account.company_id, account.receivable_title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let (lock, card) = card_of_entry(repositories, account.company_id, purchase.card_id)
            .await
            .map_err(|refused| counterparties.on_card(refused))?;

        let refund_id = Uuid::now_v7();
        let created_at = Utc::now();
        let payroll = payment.payroll().unwrap_or(true);
        let transaction = Transaction::new(TransactionDraft {
            company_id: account.company_id,
            account_id: account.account_id,
            direction: CashDirection::In,
            amount: request.amount,
            occurred_on: request.refunded_on,
            description: &described(
                &format!("Reembolso da {}", snapshots.expense_company_name),
                payroll,
                &snapshots.description,
            ),
            origin: TransactionOrigin::Intercompany(payment.id()),
        })?;
        let entry = CardEntry::credit(
            &card,
            transaction.id(),
            request.refunded_on,
            transaction.amount(),
        );
        let expense_refund = ExpenseRefund {
            id: Uuid::now_v7(),
            company_id: expense.company_id,
            origin: RefundOrigin::Settlement(expense.settlement_id),
            amount: request.amount,
            refunded_on: request.refunded_on,
            created_at,
        };

        let reduced_amount = request
            .amount
            .min(payable.open_amount())
            .min(receivable.open_amount());
        let mut reductions = [None, None];
        if reduced_amount > 0 {
            for (reduction, mut title) in reductions.iter_mut().zip([payable, receivable]) {
                let planned =
                    Offset::refund(&mut title, reduced_amount, request.refunded_on, user_id)?;
                *reduction = Some(planned.offset.id());
                changes.offsets.push(Stored::New(planned.offset));
                changes
                    .settlements
                    .extend(planned.settlements.into_iter().map(Stored::New));
                changes.titles.push(Stored::Changed(title));
            }
        }

        let owed = request.amount - reduced_amount;
        let mut debts = [None, None];
        if owed > 0 {
            for (debt, (company_id, kind, category, origin)) in debts.iter_mut().zip([
                (
                    expense.company_id,
                    TitleKind::Receivable,
                    SystemCategory::IntercompanyReceivable,
                    TitleOrigin::IntercompanyRefundReceivable(refund_id),
                ),
                (
                    account.company_id,
                    TitleKind::Payable,
                    SystemCategory::IntercompanyPayable,
                    TitleOrigin::IntercompanyRefundPayable(refund_id),
                ),
            ]) {
                let category =
                    system_category_of(repositories, actor, company_id, category).await?;
                let title = Title::new(TitleDraft {
                    company_id,
                    kind,
                    partner_id: None,
                    description: &described("Reembolso", payroll, &snapshots.description),
                    category_id: category.id(),
                    origin,
                    installments: vec![InstallmentDraft {
                        due_on: request.refunded_on,
                        amount: owed,
                    }],
                })?;
                *debt = Some(title.id());
                changes.titles.push(Stored::New(title));
            }
        }

        let [expense_reduction, account_reduction] = reductions;
        let [receivable_id, payable_id] = debts;
        let refund = IntercompanyRefund {
            id: refund_id,
            payment_id: payment.id(),
            amount: request.amount,
            reduced_amount,
            payroll,
            refunded_on: request.refunded_on,
            expense: Some(RefundExpenseSide {
                company_id: expense.company_id,
                refund_id: expense_refund.id,
                reduction_id: expense_reduction,
                receivable_id,
            }),
            account: Some(RefundAccountSide {
                company_id: account.company_id,
                transaction_id: transaction.id(),
                reduction_id: account_reduction,
                payable_id,
            }),
            created_by: user_id,
            created_at,
            reversal: None,
        };

        changes.idempotency = attempt.map(|attempt| (attempt.clone(), refund_id));
        changes.actions = {
            let copy = |own_side: PaymentSide, records: serde_json::Value| {
                ActionPerformed::new(
                    actor,
                    "finance.intercompany_refund.create",
                    "intercompany_refund",
                    refund_id,
                )
                .after(json!({
                    "payment_id": payment.id(),
                    "side": side.as_str(),
                    "other_company_name": payment.other_company_name(own_side),
                    "amount": refund.amount,
                    "reduced_amount": refund.reduced_amount,
                    "refunded_on": refund.refunded_on,
                    "records": records,
                }))
                .personal_fields(["/amount", "/reduced_amount"])
                .read_permission(audit_readers(payment.payroll()))
            };
            let expense_copy = copy(
                PaymentSide::Expense,
                json!({
                    "settlement_id": expense.settlement_id,
                    "expense_refund_id": expense_refund.id,
                    "offset_id": expense_reduction,
                    "receivable_title_id": receivable_id,
                }),
            );
            let account_copy = copy(
                PaymentSide::Account,
                json!({
                    "card_entry_id": entry.id,
                    "transaction_id": transaction.id(),
                    "offset_id": account_reduction,
                    "payable_title_id": payable_id,
                }),
            );
            match side {
                PaymentSide::Expense => {
                    both_companies(actor, account.company_id, expense_copy, account_copy)
                }
                PaymentSide::Account => {
                    both_companies(actor, expense.company_id, account_copy, expense_copy)
                }
            }
        };
        changes.periods.extend(bill_touches(&card, &entry));
        changes.credit.locks.push(lock);
        changes.credit.bills = bills_of(&card, entry.installments.iter().map(|part| part.month));
        changes.credit.entries.push(Stored::New(entry));
        changes.credit.refunds.push(RefundChange::New {
            refund: expense_refund,
            entry_id: None,
        });
        changes.transactions.push(Stored::New(transaction));
        changes
            .intercompany_refunds
            .push(Stored::New(refund.clone()));
        counterparties.check(repositories, &changes).await?;
        counterparties.commit(repositories, changes).await?;
        Ok(refund)
    }
}
