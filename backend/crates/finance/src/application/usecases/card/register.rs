use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, key_reused, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    CREDIT_CARDS_OFFERED, PERSONAL_FIELDS, bank_account, bills_of, card_json, credit_json, refused,
};
use crate::application::repositories::traits::card_repository::CardView;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::account::NAME_IN_USE;
use crate::application::usecases::period_close::months::checked_month_of;
use crate::application::usecases::{
    Repositories, attempt_of, conflict, invalid, period_lock, record_removed,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::card::Card;
use crate::enterprise::entities::credit_card::{BillDays, CardEntry, CreditCard, MAX_INSTALLMENTS};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::card_kind::CardKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

/// What was already owed on the bill that closes in `month` when the card started.
pub struct OpeningDebt {
    pub month: NaiveDate,
    pub amount: i64,
}

pub struct RegisterCredit {
    pub closing_day: i16,
    pub due_day: i16,
    pub controlled_from: NaiveDate,
    pub limit: Option<i64>,
    pub opening: Vec<OpeningDebt>,
}

pub struct RegisterCardRequest {
    pub kind: String,
    pub name: String,
    pub brand: String,
    pub last_digits: String,
    pub bank_account_id: Uuid,
    pub credit: Option<RegisterCredit>,
    pub retry: Option<RequestKey>,
}

pub struct RegisterCardResponse {
    pub data: CardView,
    /// The card an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterCardUseCase {
    repositories: Repositories,
    credit_offered: bool,
}

impl RegisterCardUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            credit_offered: CREDIT_CARDS_OFFERED,
        }
    }

    #[cfg(test)]
    pub fn offering_credit(mut self) -> Self {
        self.credit_offered = true;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterCardRequest,
    ) -> Result<RegisterCardResponse, UseCaseError> {
        actor.require("account:create")?;

        let kind = request.kind.parse::<CardKind>()?;
        if kind == CardKind::Credit && !self.credit_offered {
            return Err(invalid("kind", "Tipo de cartão inválido."));
        }
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, kind, &request, attempt.as_ref()),
        )
        .await?;
        let (id, replayed) = match outcome {
            Outcome::Saved(id) => (id, false),
            Outcome::Replayed(id) => (id, true),
        };
        let data = self
            .repositories
            .cards
            .find(actor.company_id(), id)
            .await?
            .ok_or_else(|| {
                if replayed {
                    record_removed()
                } else {
                    UseCaseError::NotFound("card")
                }
            })?;
        if replayed && !actor.has("account:read") && !as_registered(&data, &request) {
            return Err(key_reused());
        }
        Ok(RegisterCardResponse { data, replayed })
    }

    async fn save(
        &self,
        actor: &Actor,
        kind: CardKind,
        request: &RegisterCardRequest,
        attempt: Option<&Attempt>,
    ) -> Result<Uuid, UseCaseError> {
        let card = Card::new(
            kind,
            actor.company_id(),
            &request.name,
            &request.brand,
            &request.last_digits,
            request.bank_account_id,
        )?;
        let credit = match (kind, &request.credit) {
            (CardKind::Debit, None) => None,
            (CardKind::Credit, Some(credit)) => Some(credit_parts(&card, credit)?),
            (CardKind::Debit, Some(_)) => {
                return Err(invalid(
                    "credit",
                    "Fechamento, vencimento e limite são só do cartão de crédito.",
                ));
            }
            (CardKind::Credit, None) => {
                return Err(invalid(
                    "credit",
                    "Informe o fechamento, o vencimento e desde quando controlar o cartão.",
                ));
            }
        };
        bank_account(
            &self.repositories,
            actor.company_id(),
            card.bank_account_id(),
        )
        .await?;
        if self
            .repositories
            .accounts
            .name_taken(actor.company_id(), card.name(), None)
            .await?
        {
            return Err(conflict("account_name_in_use", NAME_IN_USE));
        }

        let mut after = card_json(&card);
        if let Some((_, credit, opening)) = &credit {
            after["credit"] = credit_json(credit);
            after["credit"]["opening"] = opening
                .iter()
                .flat_map(|entry| &entry.installments)
                .map(|part| json!({ "month": part.month, "amount": part.amount }))
                .collect();
        }
        let action = ActionPerformed::new(actor, "finance.card.register", "card", card.id())
            .after(after)
            .personal_fields(PERSONAL_FIELDS);
        let id = card.id();
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), id));
        changes.cards.push(Stored::New(card));
        let written: Result<bool, UseCaseError> = match credit {
            None => self
                .repositories
                .unit_of_work
                .commit(changes)
                .await
                .map_err(Into::into),
            Some((account, credit, opening)) => {
                let months = || {
                    opening
                        .iter()
                        .flat_map(|entry| &entry.installments)
                        .map(|part| part.month)
                };
                changes.periods.extend(
                    months()
                        .map(|month| PeriodTouch::bill(actor.company_id(), account.id(), month)),
                );
                changes.credit.bills = bills_of(&credit, months());
                changes
                    .credit
                    .entries
                    .extend(opening.iter().cloned().map(Stored::New));
                changes.credit.cards.push(credit);
                let opening_on = account.opening_on();
                changes.accounts.push(Stored::New(account));
                period_lock::commit_opening(
                    &self.repositories,
                    actor.company_id(),
                    None,
                    opening_on,
                    changes,
                )
                .await
            }
        };
        written.map_err(refused)?;
        Ok(id)
    }
}

/// Nothing changed since the register: the card was never edited and owes only its starting debt.
fn as_registered(view: &CardView, request: &RegisterCardRequest) -> bool {
    let opening = request.credit.iter().flat_map(|credit| &credit.opening);
    let owed: i64 = opening.map(|debt| debt.amount).sum();
    view.card.version() == 0
        && view
            .credit
            .as_ref()
            .is_none_or(|credit| credit.balance == -owed)
}

/// The card's own account, which opens owing the starting debt, its days and one entry for each
/// bill already owed.
pub(super) fn credit_parts(
    card: &Card,
    request: &RegisterCredit,
) -> Result<(Account, CreditCard, Vec<CardEntry>), UseCaseError> {
    let days = BillDays::new(request.closing_day, request.due_day)?;
    if request.opening.len() > usize::from(MAX_INSTALLMENTS.unsigned_abs()) {
        return Err(invalid(
            "opening",
            &format!("Informe até {MAX_INSTALLMENTS} faturas já devidas."),
        ));
    }
    let mut months = Vec::new();
    for debt in &request.opening {
        let month = checked_month_of("opening", debt.month)?;
        if months.contains(&month) {
            return Err(invalid("opening", "Informe cada fatura uma vez só."));
        }
        months.push(month);
    }
    checked_month_of("controlled_from", request.controlled_from)?;
    let owed = request.opening.iter().map(|debt| debt.amount);
    let owed = owed.fold(0_i64, i64::saturating_add);
    capped_money("opening", owed)?;
    let account = Account::new(
        card.company_id(),
        card.name(),
        AccountKind::Card,
        None,
        -owed,
        request.controlled_from,
    )?;
    let credit = CreditCard::new(
        card.id(),
        card.company_id(),
        account.id(),
        request.controlled_from,
        request.limit,
        days,
        months.into_iter(),
    )?;
    let opening = request
        .opening
        .iter()
        .map(|debt| CardEntry::opening(&credit, debt.month, debt.amount))
        .collect::<Result<_, _>>()?;
    Ok((account, credit, opening))
}
