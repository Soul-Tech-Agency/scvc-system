use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{
    PERSONAL_FIELDS, bank_account, bills_json, card_json, credit_json, credit_lock, refused,
};
use crate::application::repositories::traits::card_repository::CardView;
use crate::application::repositories::traits::credit_card_repository::TermsChange;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::account::NAME_IN_USE;
use crate::application::usecases::{Repositories, conflict, invalid};
use crate::enterprise::entities::credit_card::{BillDays, CardBill, CreditCard};
use crate::enterprise::value_objects::calendar::today;

pub struct UpdateCardRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub name: Option<String>,
    pub brand: Option<String>,
    pub last_digits: Option<String>,
    pub bank_account_id: Option<Uuid>,
    pub closing_day: Option<i16>,
    pub due_day: Option<i16>,
    /// `Some(None)` clears the limit.
    pub limit: Option<Option<i64>>,
}

pub struct UpdateCardResponse {
    pub data: CardView,
}

pub struct UpdateCardUseCase {
    repositories: Repositories,
}

impl UpdateCardUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCardRequest,
    ) -> Result<UpdateCardResponse, UseCaseError> {
        actor.require("account:update")?;

        let stored = self
            .repositories
            .cards
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("card"))?;
        if request
            .version
            .is_some_and(|version| version != stored.card.version())
        {
            return Err(UseCaseError::Repository(RepositoryError::Conflict(
                "finance.cards".to_string(),
            )));
        }

        let mut card = stored.card.clone();
        if let Some(name) = &request.name {
            card.rename(name)?;
        }
        if let Some(brand) = &request.brand {
            card.change_brand(brand)?;
        }
        if let Some(last_digits) = &request.last_digits {
            card.change_last_digits(last_digits)?;
        }
        if let Some(account_id) = request.bank_account_id
            && account_id != card.bank_account_id()
        {
            bank_account(&self.repositories, actor.company_id(), account_id).await?;
            card.debit_from(account_id);
        }
        let saved = stored.credit.as_ref().map(|credit| &credit.card);
        let mut credit = saved.cloned();
        let mut terms = None;
        match credit.as_mut() {
            Some(credit) => {
                if let Some(limit) = request.limit {
                    credit.change_limit(limit)?;
                }
                terms = self.new_days(actor, credit, &request).await?;
            }
            None => {
                for (field, sent) in [
                    ("closing_day", request.closing_day.is_some()),
                    ("due_day", request.due_day.is_some()),
                    ("limit", request.limit.is_some()),
                ] {
                    if sent {
                        return Err(invalid(
                            field,
                            "Fechamento, vencimento e limite são só do cartão de crédito.",
                        ));
                    }
                }
            }
        }
        let named = saved.map_or(card.id(), CreditCard::account_id);
        if card.name() != stored.card.name()
            && self
                .repositories
                .accounts
                .name_taken(actor.company_id(), card.name(), Some(named))
                .await?
        {
            return Err(conflict("account_name_in_use", NAME_IN_USE));
        }
        if card == stored.card && credit.as_ref() == saved {
            return Ok(UpdateCardResponse { data: stored });
        }

        let mut before = card_json(&stored.card);
        let mut after = card_json(&card);
        if let (Some(saved), Some(credit)) = (saved, &credit) {
            before["credit"] = credit_json(saved);
            after["credit"] = credit_json(credit);
        }
        if let Some((change, bills)) = &terms {
            before["bills"] = bills_json(bills.iter());
            after["bills"] = bills_json(change.bills.iter());
            after["days_from"] = json!(change.term.from_month);
        }
        let action = ActionPerformed::new(actor, "finance.card.update", "card", card.id())
            .before(before)
            .after(after)
            .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        if let (Some(saved), Some(credit)) = (saved, credit) {
            changes.credit.locks.push(credit_lock(&stored));
            if card.name() != stored.card.name() {
                let mut account = self
                    .repositories
                    .accounts
                    .find(actor.company_id(), saved.account_id())
                    .await?
                    .ok_or(UseCaseError::NotFound("card"))?;
                account.rename(card.name())?;
                changes.accounts.push(Stored::Changed(account));
            }
            if credit.limit() != saved.limit() {
                changes.credit.limits.push(credit);
            }
            changes.credit.terms.extend(terms.map(|(change, _)| change));
        }
        changes.cards.push(Stored::Changed(card));
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(|error| refused(error.into()))?;

        let data = self
            .repositories
            .cards
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("card"))?;
        Ok(UpdateCardResponse { data })
    }

    /// New days, with the later bills they re-date and those bills as they were.
    async fn new_days(
        &self,
        actor: &Actor,
        credit: &mut CreditCard,
        request: &UpdateCardRequest,
    ) -> Result<Option<(TermsChange, Vec<CardBill>)>, UseCaseError> {
        let days = BillDays::new(
            request.closing_day.unwrap_or(credit.days().closing()),
            request.due_day.unwrap_or(credit.days().due()),
        )?;
        let today = today();
        let current_closes_on = credit.bill(credit.month_of(today)).closes_on;
        let Some(term) = credit.change_days(days, today) else {
            return Ok(None);
        };
        let saved: Vec<CardBill> = self
            .repositories
            .credit_cards
            .figures(actor.company_id(), credit.card_id())
            .await?
            .into_iter()
            .map(|figures| figures.bill)
            .filter(|bill| bill.month >= term.from_month)
            .collect();
        let bills = saved
            .iter()
            .map(|bill| CardBill {
                id: bill.id,
                ..credit.bill(bill.month)
            })
            .collect();
        let change = TermsChange {
            card_id: credit.card_id(),
            company_id: credit.company_id(),
            term,
            current_closes_on,
            bills,
        };
        Ok(Some((change, saved)))
    }
}
