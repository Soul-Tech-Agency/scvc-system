//! What today's card accounts would become with bills (ADR 0053 D12, AC-37). It only reads:
//! converting waits for the user's own word, and nothing here does any part of it.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use shared_kernel::{Actor, Detailed, DetailedStatus, DomainError, UseCaseError};
use uuid::Uuid;

use super::not_a_bank;
use super::register::{OpeningDebt, RegisterCredit, credit_parts};
use crate::application::ports::saved_dashboard_cards::SavedDashboardCards;
use crate::application::repositories::traits::card_account_reader::{
    CardAccount, CardAccountReader, CardAccounts,
};
use crate::application::usecases::invalid;
use crate::application::usecases::not_charged::require_owner_on_screen;
use crate::enterprise::entities::card::Card;
use crate::enterprise::entities::card_conversion::{ConversionPlan, Reading};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::card_kind::CardKind;

/// What the owner says a card account is.
pub enum CardAccountAnswer {
    Credit(CreditAnswer),
    /// Someone else's card: nothing is converted for it.
    OtherPerson,
    Keep,
}

pub struct CreditAnswer {
    pub bank_account_id: Uuid,
    pub brand: String,
    pub last_digits: String,
    pub closing_day: i16,
    pub due_day: i16,
    /// What was owed before the account's start, by bill.
    pub opening: Vec<OpeningDebt>,
}

pub struct PreviewCardAccountsRequest {
    pub answers: Vec<(Uuid, CardAccountAnswer)>,
}

pub struct PreviewCardAccountsResponse {
    pub accounts_balance: i64,
    pub open_payables: i64,
    pub data: Vec<CardAccountPreview>,
}

pub struct CardAccountPreview {
    pub account: CardAccount,
    pub dashboard_cards: i64,
    pub answer: Option<&'static str>,
    pub conversion: Option<ConversionPreview>,
}

/// Why the account can't be converted as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    /// A movement from the start on that the system can't read.
    Undecided,
    /// The account started with money in it.
    StartingCredit,
    /// A credit after the last bill.
    CreditLeft,
    /// The bills don't add up to today's balance.
    Difference,
}

impl Blocker {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Undecided => "undecided",
            Self::StartingCredit => "starting_credit",
            Self::CreditLeft => "credit_left",
            Self::Difference => "difference",
        }
    }
}

pub struct ConversionPreview {
    pub plan: ConversionPlan,
    /// The starting debts and the purchases.
    pub entries: usize,
    /// What the bills say is owed, less any credit left, minus what the balance says.
    pub difference: i64,
    pub blockers: Vec<Blocker>,
    /// The company's two figures if only this account were converted.
    pub accounts_balance_after: i64,
    pub open_payables_after: i64,
}

/// Names the account in `field`, as `cards.<account_id>.<field>`: one request answers many.
pub fn of_account(account_id: Uuid, error: UseCaseError) -> UseCaseError {
    match error {
        UseCaseError::Domain(DomainError::Invalid { field, message }) => {
            Detailed::new(DetailedStatus::UnprocessableEntity, "invalid", message)
                .with_field(format!("cards.{account_id}.{field}"))
                .into()
        }
        error => error,
    }
}

pub struct PreviewCardAccountsUseCase {
    reader: Arc<dyn CardAccountReader>,
    dashboards: Arc<dyn SavedDashboardCards>,
}

impl PreviewCardAccountsUseCase {
    pub fn new(
        reader: Arc<dyn CardAccountReader>,
        dashboards: Arc<dyn SavedDashboardCards>,
    ) -> Self {
        Self { reader, dashboards }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewCardAccountsRequest,
    ) -> Result<PreviewCardAccountsResponse, UseCaseError> {
        require_owner_on_screen(actor)?;
        let company_id = actor.company_id();
        let mut found = self.reader.read(company_id, today()).await?;
        let cards = std::mem::take(&mut found.cards);
        let ids: Vec<Uuid> = cards.iter().map(|card| card.id).collect();
        let known: HashSet<Uuid> = ids.iter().copied().collect();
        let mut answers = HashMap::new();
        for (account_id, answer) in request.answers {
            if !known.contains(&account_id) {
                return Err(UseCaseError::NotFound("account"));
            }
            if answers.insert(account_id, answer).is_some() {
                return Err(of_account(
                    account_id,
                    invalid("account_id", "Informe cada conta uma vez só."),
                ));
            }
        }
        let named = self.dashboards.naming(company_id, &ids).await?;
        let data = cards
            .into_iter()
            .map(|account| {
                let (answer, conversion) = match answers.remove(&account.id) {
                    Some(CardAccountAnswer::Credit(credit)) => (
                        Some("credit"),
                        Some(
                            convert(company_id, &found, &account, credit)
                                .map_err(|error| of_account(account.id, error))?,
                        ),
                    ),
                    Some(CardAccountAnswer::OtherPerson) => (Some("other_person"), None),
                    Some(CardAccountAnswer::Keep) => (Some("keep"), None),
                    None => (None, None),
                };
                Ok(CardAccountPreview {
                    dashboard_cards: named.get(&account.id).copied().unwrap_or_default(),
                    account,
                    answer,
                    conversion,
                })
            })
            .collect::<Result<_, UseCaseError>>()?;
        Ok(PreviewCardAccountsResponse {
            accounts_balance: found.accounts_balance,
            open_payables: found.open_payables,
            data,
        })
    }
}

fn convert(
    company_id: Uuid,
    company: &CardAccounts,
    account: &CardAccount,
    answer: CreditAnswer,
) -> Result<ConversionPreview, UseCaseError> {
    match company.kinds.get(&answer.bank_account_id) {
        Some(AccountKind::Bank) => {}
        Some(_) => return Err(not_a_bank()),
        None => return Err(UseCaseError::NotFound("account")),
    }
    let card = Card::new(
        CardKind::Credit,
        company_id,
        &account.name,
        &answer.brand,
        &answer.last_digits,
        answer.bank_account_id,
    )?;
    let (_, card, opening) = credit_parts(
        &card,
        &RegisterCredit {
            closing_day: answer.closing_day,
            due_day: answer.due_day,
            controlled_from: account.starts_on,
            limit: None,
            opening: answer.opening,
        },
    )?;
    let purchases: Vec<_> = account
        .movements
        .iter()
        .filter(|movement| movement.reading == Reading::Purchase)
        .map(|movement| (card.month_of(movement.occurred_on), movement.amount))
        .collect();
    let payments: Vec<_> = account
        .movements
        .iter()
        .filter(|movement| movement.reading == Reading::Payment)
        .map(|movement| (movement.occurred_on, movement.amount))
        .collect();
    let entries = opening.len() + purchases.len();
    let owed = opening
        .iter()
        .flat_map(|entry| &entry.installments)
        .map(|part| (part.month, part.amount))
        .chain(purchases);
    let plan = ConversionPlan::new(&card, owed, &payments);
    let (open, credit) = (plan.open_amount(), plan.credit_left());
    let difference = open - credit + account.balance;
    let undecided = account
        .movements
        .iter()
        .any(|movement| matches!(movement.reading, Reading::Undecided(_)));
    let blockers = [
        (undecided, Blocker::Undecided),
        (account.starting_balance > 0, Blocker::StartingCredit),
        (credit > 0, Blocker::CreditLeft),
        (difference != 0, Blocker::Difference),
    ]
    .into_iter()
    .filter_map(|(blocks, blocker)| blocks.then_some(blocker))
    .collect();
    Ok(ConversionPreview {
        plan,
        entries,
        difference,
        blockers,
        accounts_balance_after: company.accounts_balance - account.balance,
        open_payables_after: company.open_payables + open,
    })
}
