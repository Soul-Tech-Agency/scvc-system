//! The preview of today's card accounts with bills (ADR 0053 D12). It has a router and a state of
//! its own, with nothing in it that writes.
use std::sync::Arc;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use super::card::OpeningDebtBody;
use super::period_close::yyyy_mm;
use crate::application::ports::saved_dashboard_cards::SavedDashboardCards;
use crate::application::repositories::traits::card_account_reader::CardMovement;
use crate::application::usecases::card::preview::{
    CardAccountAnswer, CardAccountPreview, ConversionPreview, CreditAnswer,
    PreviewCardAccountsRequest, PreviewCardAccountsUseCase, of_account,
};
use crate::application::usecases::invalid;
use crate::application::usecases::not_charged::require_owner_on_screen;
use crate::enterprise::entities::card_conversion::{PlannedBill, Reading};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::infra::database::card_account_reader::PgCardAccountReader;

/// The most movements each list of an account answers; `undecided.count` and `payments.count` have them all.
const LISTED: usize = 200;

pub struct CardPreview {
    pool: PgPool,
    dashboards: Arc<dyn SavedDashboardCards>,
}

/// `app` merges this router beside `router`, with the dashboard's port.
pub fn card_preview_router(pool: PgPool, dashboards: Arc<dyn SavedDashboardCards>) -> Router {
    Router::new()
        .route("/card-accounts/preview", post(preview))
        .with_state(Arc::new(CardPreview { pool, dashboards }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CardAccountCreditBody {
    /// The bank account that pays the bills
    bank_account_id: Uuid,
    #[schema(example = "Mastercard")]
    brand: String,
    /// Only the last 4 digits, never the whole number
    #[schema(example = "1234")]
    last_digits: String,
    #[schema(minimum = 1, maximum = 31, example = 25)]
    closing_day: i16,
    #[schema(minimum = 1, maximum = 31, example = 5)]
    due_day: i16,
    /// The starting debt, by bill. It must add up to the account's `starting_debt`
    #[serde(default)]
    opening: Vec<OpeningDebtBody>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CardAccountAnswerBody {
    account_id: Uuid,
    /// `credit` (a credit card, with `credit`), `other_person` (someone else's card: nothing is converted for it) or `keep` (leave it as it is)
    #[schema(example = "credit")]
    kind: String,
    /// Only with `kind: credit`, and then required
    credit: Option<CardAccountCreditBody>,
}

/// What the owner says each account is. Nothing of it is saved
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewCardAccountsBody {
    #[serde(default)]
    cards: Vec<CardAccountAnswerBody>,
}

impl CardAccountAnswerBody {
    fn answer(self) -> Result<(Uuid, CardAccountAnswer), UseCaseError> {
        let account_id = self.account_id;
        self.kind()
            .map(|kind| (account_id, kind))
            .map_err(|error| of_account(account_id, error))
    }

    fn kind(self) -> Result<CardAccountAnswer, UseCaseError> {
        Ok(match (self.kind.as_str(), self.credit) {
            ("credit", Some(credit)) => CardAccountAnswer::Credit(CreditAnswer {
                bank_account_id: credit.bank_account_id,
                brand: credit.brand,
                last_digits: credit.last_digits,
                closing_day: credit.closing_day,
                due_day: credit.due_day,
                opening: credit
                    .opening
                    .into_iter()
                    .map(OpeningDebtBody::debt)
                    .collect::<Result<_, _>>()?,
            }),
            ("credit", None) => {
                return Err(invalid(
                    "credit",
                    "Informe o banco, a bandeira, os 4 últimos dígitos, o fechamento e o vencimento.",
                ));
            }
            ("other_person", None) => CardAccountAnswer::OtherPerson,
            ("keep", None) => CardAccountAnswer::Keep,
            ("other_person" | "keep", Some(_)) => {
                return Err(invalid(
                    "credit",
                    "Estes dados são só do cartão de crédito da companhia.",
                ));
            }
            _ => return Err(invalid("kind", "Informe o que esta conta é.")),
        })
    }
}

#[derive(Debug, Default, Serialize, ToSchema)]
pub struct CardAccountGroupData {
    #[schema(example = 12)]
    count: usize,
    /// Always positive, except in `undecided`: there, what came in less what went out
    #[schema(example = 340_000)]
    amount: i64,
}

impl CardAccountGroupData {
    fn add(&mut self, amount: i64) {
        self.count += 1;
        self.amount += amount;
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardAccountUndecidedData {
    transaction_id: Uuid,
    occurred_on: NaiveDate,
    /// `in` or `out`
    #[schema(example = "in")]
    direction: String,
    #[schema(example = 5_000)]
    amount: i64,
    description: String,
    /// `income` (manual income), `receipt` (what a receivable brought), `transfer_out`, `transfer_from_card` or `other`
    #[schema(example = "income")]
    reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardAccountBillData {
    /// The calendar month the bill closes in, `yyyy-MM`
    #[schema(example = "2026-02")]
    month: String,
    closes_on: NaiveDate,
    due_on: NaiveDate,
    #[schema(example = 100_000)]
    total: i64,
    #[schema(example = 60_000)]
    paid: i64,
    /// The credit left by the bill before
    #[schema(example = 0)]
    credit_in: i64,
    /// What passes this bill and lowers the next one
    #[schema(example = 0)]
    credit_out: i64,
    #[schema(example = 40_000)]
    open_amount: i64,
}

impl From<PlannedBill> for CardAccountBillData {
    fn from(planned: PlannedBill) -> Self {
        Self {
            month: yyyy_mm(planned.bill.month),
            closes_on: planned.bill.closes_on,
            due_on: planned.bill.due_on,
            total: planned.total,
            paid: planned.paid,
            credit_in: planned.credit_in,
            credit_out: planned.credit_out,
            open_amount: planned.open_amount,
        }
    }
}

/// A transfer from a bank or cash account, read as the payment of a bill
#[derive(Debug, Serialize, ToSchema)]
pub struct CardAccountPaymentData {
    transaction_id: Uuid,
    paid_on: NaiveDate,
    #[schema(example = 60_000)]
    amount: i64,
    /// The month of the bill it would pay, the oldest one that owes, `yyyy-MM`
    #[schema(example = "2026-02")]
    bill_month: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardAccountConversionData {
    bills: Vec<CardAccountBillData>,
    /// The first 200, by date; the account's `payments.count` has them all
    payments: Vec<CardAccountPaymentData>,
    /// How many entries the bills would have: the starting debts and the purchases
    #[schema(example = 14)]
    entries: usize,
    /// All that the bills would have open
    #[schema(example = 40_000)]
    open_amount: i64,
    /// A credit after the last bill
    #[schema(example = 0)]
    credit_left: i64,
    /// What the bills say is owed minus what the balance says; it must be zero
    #[schema(example = 0)]
    difference: i64,
    /// Whether nothing stops it. This route converts nothing
    convertible: bool,
    /// `undecided`, `starting_credit`, `credit_left` and `difference`
    blockers: Vec<String>,
    /// "Saldo das contas" if only this account were converted
    #[schema(example = 1_000_000)]
    accounts_balance_after: i64,
    /// "A pagar em aberto" if only this account were converted
    #[schema(example = 540_000)]
    open_payables_after: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardAccountPreviewData {
    account_id: Uuid,
    #[schema(example = "Cartão da fazenda")]
    name: String,
    /// Negative when the card owes
    #[schema(example = -40_000)]
    balance: i64,
    opening_on: NaiveDate,
    /// `yyyy-MM`; `null` when no month was ever closed on the account
    #[schema(required = true, example = "2026-01")]
    last_closed_month: Option<String>,
    /// The day the bills would start: the first one after the last closed month, or the account's opening
    starts_on: NaiveDate,
    /// What was owed before `starts_on`, to be split by bill in `opening`; negative when the account had money in it
    #[schema(example = 15_000)]
    starting_debt: i64,
    /// How many entries the account has from `starts_on` on
    #[schema(example = 15)]
    movements: usize,
    /// `null` with the answer `other_person`, as `payments` and `undecided`: its entries are not read
    #[schema(required = true)]
    purchases: Option<CardAccountGroupData>,
    #[schema(required = true)]
    payments: Option<CardAccountGroupData>,
    #[schema(required = true)]
    undecided: Option<CardAccountGroupData>,
    /// The first 200, by date; empty with the answer `other_person`
    undecided_movements: Vec<CardAccountUndecidedData>,
    /// How many cards saved on the dashboards of the company's members name this account
    #[schema(example = 2)]
    dashboard_cards: i64,
    /// The answer sent: `credit`, `other_person`, `keep`, or `null` without one
    #[schema(required = true, example = "credit")]
    answer: Option<String>,
    /// Only with the answer `credit`
    #[schema(required = true)]
    conversion: Option<CardAccountConversionData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardAccountsPreviewData {
    /// "Saldo das contas" now
    #[schema(example = 960_000)]
    accounts_balance: i64,
    /// "A pagar em aberto" now
    #[schema(example = 500_000)]
    open_payables: i64,
    accounts: Vec<CardAccountPreviewData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardAccountsPreviewBody {
    data: CardAccountsPreviewData,
}

fn conversion_data(
    conversion: ConversionPreview,
    movements: &[CardMovement],
) -> CardAccountConversionData {
    let payments = movements
        .iter()
        .filter(|movement| movement.reading == Reading::Payment)
        .zip(&conversion.plan.paid_months)
        .take(LISTED)
        .map(|(movement, paid_month)| CardAccountPaymentData {
            transaction_id: movement.transaction_id,
            paid_on: movement.occurred_on,
            amount: movement.amount,
            bill_month: yyyy_mm(*paid_month),
        })
        .collect();
    CardAccountConversionData {
        payments,
        entries: conversion.entries,
        open_amount: conversion.plan.open_amount(),
        credit_left: conversion.plan.credit_left(),
        difference: conversion.difference,
        convertible: conversion.blockers.is_empty(),
        blockers: conversion
            .blockers
            .iter()
            .map(|blocker| blocker.as_str().to_string())
            .collect(),
        accounts_balance_after: conversion.accounts_balance_after,
        open_payables_after: conversion.open_payables_after,
        bills: conversion.plan.bills.into_iter().map(Into::into).collect(),
    }
}

impl From<CardAccountPreview> for CardAccountPreviewData {
    fn from(preview: CardAccountPreview) -> Self {
        let account = preview.account;
        let read = preview.answer != Some("other_person");
        let mut purchases = CardAccountGroupData::default();
        let mut payments = CardAccountGroupData::default();
        let mut undecided = CardAccountGroupData::default();
        let mut undecided_movements = Vec::new();
        for movement in account.movements.iter().filter(|_| read) {
            match movement.reading {
                Reading::Purchase => purchases.add(movement.amount),
                Reading::Payment => payments.add(movement.amount),
                Reading::Undecided(reason) => {
                    undecided.add(match movement.direction {
                        CashDirection::In => movement.amount,
                        CashDirection::Out => -movement.amount,
                    });
                    if undecided_movements.len() < LISTED {
                        undecided_movements.push(CardAccountUndecidedData {
                            transaction_id: movement.transaction_id,
                            occurred_on: movement.occurred_on,
                            direction: movement.direction.as_str().to_string(),
                            amount: movement.amount,
                            description: movement.description.clone(),
                            reason: reason.as_str().to_string(),
                        });
                    }
                }
            }
        }
        Self {
            account_id: account.id,
            balance: account.balance,
            opening_on: account.opening_on,
            last_closed_month: account.last_closed_month.map(yyyy_mm),
            starts_on: account.starts_on,
            starting_debt: -account.starting_balance,
            movements: account.movements.len(),
            purchases: read.then_some(purchases),
            payments: read.then_some(payments),
            undecided: read.then_some(undecided),
            undecided_movements,
            dashboard_cards: preview.dashboard_cards,
            answer: preview.answer.map(str::to_string),
            conversion: preview
                .conversion
                .map(|conversion| conversion_data(conversion, &account.movements)),
            name: account.name,
        }
    }
}

#[utoipa::path(
    post,
    path = "/card-accounts/preview",
    operation_id = "finance_card_account_preview",
    tag = "finance",
    description = "What each card account from before the bills would become as a credit card with bills (ADR 0053 D12), by what the owner says it is. It only reads: nothing is saved, and nothing converts an account. An account with no answer comes with its figures alone, and someone else's card without the reading of its entries.",
    security(("session" = [])),
    request_body = PreviewCardAccountsBody,
    responses(
        (status = 200, description = "One block for each card account not removed and with no bills, by name", body = CardAccountsPreviewBody),
        (status = 400, description = "Malformed request, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner in their own session: a member, an integration key or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "An `account_id` that isn't one of these accounts, or a bank account that doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field` as `cards.<account_id>.<field>`): the same account twice (`account_id`), `kind`, `credit`, `bank_account_id` of another kind, `brand`, `last_digits`, `closing_day`, `due_day`, `opening`, or the account's own name with a card number (`name`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn preview(
    State(state): State<Arc<CardPreview>>,
    actor: Actor,
    ApiJson(body): ApiJson<PreviewCardAccountsBody>,
) -> Result<Json<CardAccountsPreviewBody>, UseCaseError> {
    require_owner_on_screen(&actor)?;
    let response = PreviewCardAccountsUseCase::new(
        Arc::new(PgCardAccountReader::new(state.pool.clone())),
        state.dashboards.clone(),
    )
    .handle(
        &actor,
        PreviewCardAccountsRequest {
            answers: body
                .cards
                .into_iter()
                .map(CardAccountAnswerBody::answer)
                .collect::<Result<_, _>>()?,
        },
    )
    .await?;
    Ok(Json(CardAccountsPreviewBody {
        data: CardAccountsPreviewData {
            accounts_balance: response.accounts_balance,
            open_payables: response.open_payables,
            accounts: response.data.into_iter().map(Into::into).collect(),
        },
    }))
}
