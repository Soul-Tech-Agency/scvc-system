use chrono::{NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    Counterparties, OnTheirCard, account_not_offered, audit_readers, before_opening, payable_only,
    shown, title_own_account,
};
use crate::application::repositories::traits::sharing_repository::{OfferState, PaymentView};
use crate::application::repositories::traits::unit_of_work::{Changes, OfferUse, Stored};
use crate::application::usecases::card::{bill_touches, bills_of, credit_lock, credit_not_offered};
use crate::application::usecases::reversal::{BILL_UNDONE, owes_nothing_more};
use crate::application::usecases::settlement::settlement_json;
use crate::application::usecases::sharing::{SHARED_ACCOUNT_USE, Sharing, both_companies};
use crate::application::usecases::system_category_of;
use crate::application::usecases::title::check_version;
use crate::application::usecases::{attempt_of, invalid, record_removed, refuse_hidden_pay, rule};
use crate::enterprise::entities::credit_card::CardEntry;
use crate::enterprise::entities::intercompany_payment::{
    AccountSide, ExpenseSide, IntercompanyPayment, IntercompanyPaymentData, PaymentSnapshots,
};
use crate::enterprise::entities::settlement::{IntercompanySettlementDraft, Settlement};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::calendar::check_not_future;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct RegisterIntercompanyPaymentRequest {
    pub title_id: Uuid,
    pub installment_number: i16,
    pub account_id: Uuid,
    /// On a credit card only: how many bills the payment falls in, one when absent.
    pub installments: Option<i16>,
    pub amount: i64,
    pub interest: i64,
    pub discount: i64,
    pub settled_on: NaiveDate,
    pub version: Option<i64>,
    pub retry: Option<RequestKey>,
}

#[derive(Debug)]
pub struct RegisterIntercompanyPaymentResponse {
    pub data: PaymentView,
    /// The payment an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterIntercompanyPaymentUseCase {
    sharing: Sharing,
}

impl RegisterIntercompanyPaymentUseCase {
    pub fn new(sharing: Sharing) -> Self {
        Self { sharing }
    }

    /// In the expense's company B, the active one (ADR 0025 Decision 3). The checks run in the
    /// order ADR 0025 Delta 10 binds: permission 403, title 404, title kind/origin 422, account
    /// resolution 404/422, shared owner 422, version 409, amounts and installment 422, and the
    /// opening date 422 last, before any write: passing it always means a real, audited payment.
    /// No refusal names A's data (D1.4).
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterIntercompanyPaymentRequest,
    ) -> Result<RegisterIntercompanyPaymentResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        actor.require("settlement:create")?;
        actor.require(SHARED_ACCOUNT_USE)?;
        let repositories = &self.sharing.repositories;
        refuse_hidden_pay(repositories, actor, request.title_id, "title").await?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| repositories.write_idempotency.find(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        let (data, replayed) = match outcome {
            Outcome::Saved(view) => (view, false),
            Outcome::Replayed(id) => {
                let view = repositories
                    .sharing
                    .intercompany_view(actor.company_id(), id)
                    .await?
                    .filter(|view| !view.reversed)
                    .into_iter()
                    .collect();
                let mut view = shown(&self.sharing, actor, view)
                    .await?
                    .pop()
                    .ok_or_else(record_removed)?;
                view.other_company_purged &= actor.has("settlement:read");
                (view, true)
            }
        };
        Ok(RegisterIntercompanyPaymentResponse { data, replayed })
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &RegisterIntercompanyPaymentRequest,
        attempt: Option<&Attempt>,
    ) -> Result<PaymentView, UseCaseError> {
        let expense_company = actor.company_id();
        let repositories = &self.sharing.repositories;

        let mut title = repositories
            .titles
            .find(expense_company, request.title_id)
            .await?
            .filter(|title| !title.is_removed())
            .ok_or(UseCaseError::NotFound("title"))?;
        if title.kind() != TitleKind::Payable {
            return Err(payable_only());
        }
        if title.origin().is_intercompany() {
            return Err(title_own_account());
        }

        let offer = match repositories
            .sharing
            .offer_state(expense_company, request.account_id)
            .await?
        {
            OfferState::Never => return Err(UseCaseError::NotFound("account")),
            OfferState::Gone => return Err(account_not_offered()),
            OfferState::Live(offer) => offer,
        };
        let account_company = offer.account_company_id;
        let names = self
            .sharing
            .owners
            .company_names(&[account_company, expense_company])
            .await?;
        let Some(account_company_name) = names.get(&account_company).cloned() else {
            return Err(account_not_offered());
        };
        let Some(expense_company_name) = names.get(&expense_company).cloned() else {
            return Err(shared_kernel::RepositoryError::Unexpected(
                "the paying company has no name in the owner directory".into(),
            )
            .into());
        };
        let account = repositories
            .accounts
            .find(account_company, request.account_id)
            .await?
            .filter(|account| !account.is_removed())
            .ok_or_else(account_not_offered)?;
        if !self
            .sharing
            .owners
            .share_an_owner(account_company, expense_company)
            .await?
        {
            return Err(account_not_offered());
        }
        let card = repositories
            .credit_cards
            .of_accounts(account_company, &[account.id()])
            .await?
            .pop();
        if card.is_some() && !self.sharing.credit_offered {
            return Err(credit_not_offered());
        }
        let lock = match &card {
            Some(card) => Some(
                repositories
                    .cards
                    .find(account_company, card.card_id())
                    .await?
                    .map(|view| credit_lock(&view))
                    .ok_or_else(account_not_offered)?,
            ),
            None => None,
        };
        check_version(&title, request.version)?;
        if owes_nothing_more(repositories, &title).await? {
            return Err(rule("settlement_exceeds_installment", BILL_UNDONE));
        }
        if card.is_none() && request.installments.is_some() {
            return Err(invalid(
                "installments",
                "As parcelas são só do cartão de crédito.",
            ));
        }
        capped_money("amount", request.amount)?;
        capped_money("interest", request.interest)?;
        capped_money("discount", request.discount)?;
        let payment_id = Uuid::now_v7();
        let settlement = Settlement::intercompany(IntercompanySettlementDraft {
            company_id: expense_company,
            payment_id,
            title_id: title.id(),
            installment_number: request.installment_number,
            amount: request.amount,
            interest: request.interest,
            discount: request.discount,
            settled_on: request.settled_on,
        })?;
        title.settle(request.installment_number, request.amount)?;
        check_not_future(request.settled_on, "settled_on")?;
        if card.is_none() && request.settled_on < account.opening_on() {
            return Err(before_opening());
        }
        let net = settlement.net();

        let transaction = Transaction::new(TransactionDraft {
            company_id: account_company,
            account_id: account.id(),
            direction: CashDirection::Out,
            amount: net,
            occurred_on: request.settled_on,
            description: title.description(),
            origin: TransactionOrigin::Intercompany(payment_id),
        })?;
        let entry = match &card {
            Some(card) => Some(CardEntry::purchase(
                card,
                transaction.id(),
                request.settled_on,
                net,
                request.installments.unwrap_or(1),
            )?),
            None => None,
        };
        let payroll = match title.origin() {
            TitleOrigin::EmployeePayment(_) => Some(true),
            _ => repositories
                .categories
                .find_many(expense_company, &[title.category_id()])
                .await?
                .first()
                .map(|category| category.is_payroll()),
        };
        let receivable_category = system_category_of(
            repositories,
            actor,
            account_company,
            SystemCategory::IntercompanyReceivable,
        )
        .await?;
        let payable_category = system_category_of(
            repositories,
            actor,
            expense_company,
            SystemCategory::IntercompanyPayable,
        )
        .await?;

        let debt = |company_id, kind, category_id, origin| {
            Title::new(TitleDraft {
                company_id,
                kind,
                partner_id: None,
                description: title.description(),
                category_id,
                origin,
                installments: vec![InstallmentDraft {
                    due_on: request.settled_on,
                    amount: net,
                }],
            })
        };
        let receivable = debt(
            account_company,
            TitleKind::Receivable,
            receivable_category.id(),
            TitleOrigin::IntercompanyReceivable(payment_id),
        )?;
        let payable = debt(
            expense_company,
            TitleKind::Payable,
            payable_category.id(),
            TitleOrigin::IntercompanyPayable(payment_id),
        )?;
        let payment = IntercompanyPayment::new(IntercompanyPaymentData {
            id: payment_id,
            link_id: Some(offer.link_id),
            expense: Some(ExpenseSide {
                company_id: expense_company,
                settlement_id: settlement.id(),
                payable_title_id: payable.id(),
            }),
            account: Some(AccountSide {
                company_id: account_company,
                account_id: account.id(),
                transaction_id: transaction.id(),
                receivable_title_id: receivable.id(),
            }),
            snapshots: PaymentSnapshots {
                expense_company_name: expense_company_name.clone(),
                account_company_name: account_company_name.clone(),
                account_name: account.name().to_string(),
                description: title.description().to_string(),
            },
            net_amount: net,
            settled_on: request.settled_on,
            payroll,
            created_by: user_id,
            created_at: Utc::now(),
            reversal: None,
        });

        let readers = audit_readers(payroll);
        let expense_copy = ActionPerformed::new(
            actor,
            "finance.intercompany_payment.create",
            "intercompany_payment",
            payment_id,
        )
        .after(json!({
            "side": "expense",
            "other_company_name": account_company_name,
            "account_name": account.name(),
            "description": title.description(),
            "net": net,
            "settled_on": request.settled_on,
            "settlement": settlement_json(&settlement),
            "payable_title_id": payable.id(),
            "installments": entry.as_ref().map(|entry| entry.installments.len()),
        }))
        .personal_fields(["/description", "/account_name"])
        .read_permission(readers)
        .subject_ids(title.partner_id());
        let account_copy = ActionPerformed::new(
            actor,
            "finance.intercompany_payment.create",
            "intercompany_payment",
            payment_id,
        )
        .after(json!({
            "side": "account",
            "other_company_name": expense_company_name,
            "account_id": account.id(),
            "account_name": account.name(),
            "description": title.description(),
            "net": net,
            "settled_on": request.settled_on,
            "transaction_id": transaction.id(),
            "receivable_title_id": receivable.id(),
            "card_id": entry.as_ref().map(|entry| entry.card_id),
            "bills": entry.as_ref().map(|entry| {
                entry
                    .installments
                    .iter()
                    .map(|part| json!({ "month": part.month, "amount": part.amount }))
                    .collect::<Vec<_>>()
            }),
        }))
        .personal_fields(["/description", "/account_name"])
        .read_permission(readers);

        let mut periods = vec![PeriodTouch::month(expense_company, request.settled_on)];
        if card.is_none() {
            periods.push(PeriodTouch::month(account_company, request.settled_on));
        }
        let mut changes = Changes {
            idempotency: attempt.map(|attempt| (attempt.clone(), payment_id)),
            periods,
            actions: both_companies(actor, account_company, expense_copy, account_copy),
            offer_uses: vec![OfferUse {
                link_id: offer.link_id,
                offer_id: offer.offer_id,
                offered_to_company_id: expense_company,
            }],
            intercompany_payments: vec![Stored::New(payment)],
            titles: vec![
                Stored::Changed(title),
                Stored::New(receivable),
                Stored::New(payable),
            ],
            settlements: vec![Stored::New(settlement)],
            transactions: vec![Stored::New(transaction)],
            ..Changes::default()
        };
        if let (Some(card), Some(lock), Some(entry)) = (&card, lock, entry) {
            changes.periods.extend(bill_touches(card, &entry));
            changes.credit.locks.push(lock);
            changes.credit.bills = bills_of(card, entry.installments.iter().map(|part| part.month));
            changes.credit.entries.push(Stored::New(entry));
        }
        let counterparties = Counterparties {
            account_company_id: account_company,
            account_company_name: &account_company_name,
            expense_company_name: &expense_company_name,
            card: card.is_some().then_some(OnTheirCard::Payment),
            by_account_side: false,
        };
        counterparties.check_months(repositories, &changes).await?;
        counterparties.check(repositories, &changes).await?;
        counterparties.commit(repositories, changes).await?;

        let view = repositories
            .sharing
            .intercompany_view(expense_company, payment_id)
            .await?;
        shown(&self.sharing, actor, view.into_iter().collect())
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("intercompany_payment"))
    }
}
