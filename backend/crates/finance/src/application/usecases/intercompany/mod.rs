//! The payment that writes in two companies (ADR 0025 S1-B: Decision 3, Delta 1 D1.1/D1.4/D1.5/
//! D1.6, Delta 2 D2.2/D2.3, Delta 3b, Delta 4). B, the expense's company, pays its payable with an
//! account A offered to it; one commit writes B's settlement and payable, and A's `Out` and
//! receivable. Only names cross the companies.
pub mod both_sides;
pub mod list;
pub mod not_charged;
pub mod refund;
pub mod register;
pub mod remove;
pub mod remove_refund;
pub mod reverse_both_sides;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use shared_kernel::value_objects::PAYROLL_READ;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::credit_card_repository::REFUND_OVER_PURCHASE;
use crate::application::repositories::traits::sharing_repository::{
    OfferState, PaymentView, SharingRepository,
};
use crate::application::repositories::traits::unit_of_work::{
    Changes, INTERCOMPANY_REFUND_GONE, INTERCOMPANY_SETTLEMENT_GONE, OFFER_GONE, OfferUse,
    PAYMENT_GONE, PAYMENT_REFUNDED, PAYMENT_SETTLED, closed_period_of,
};
use crate::application::usecases::card::{check_bills, over_purchase, purchase_has_refund};
use crate::application::usecases::document::{PAYROLL_LINE, sees_payroll};
use crate::application::usecases::period_lock::{
    check_undone_accounts, closed_months, first_closed, intercompany_closed, saved_transactions,
};
use crate::application::usecases::sharing::{SHARED_ACCOUNT_USE, Sharing};
use crate::application::usecases::{hidden_pay, invalid, rule};
use crate::enterprise::entities::intercompany_payment::PaymentSide;
use crate::enterprise::value_objects::period_touch::ClosedPeriod;

/// Who reads the description, the account and the reason of a payment in both companies' audits:
/// a payment that is, or may be, of payroll takes the payroll permission.
fn audit_readers(payroll: Option<bool>) -> &'static str {
    match payroll {
        Some(false) => "title:read",
        _ => PAYROLL_READ,
    }
}

pub const ACCOUNT_NOT_OFFERED: &str = "Esta conta não está disponível para esta companhia.";
pub const PAYABLE_ONLY: &str = "Só contas a pagar podem ser pagas com a conta de outra companhia.";
pub const TITLE_OWN_ACCOUNT: &str =
    "Dê baixa no acerto entre as companhias com uma conta da própria companhia.";
pub const BEFORE_OPENING: &str = "A data é anterior à abertura desta conta.";
pub const TITLE_HAS_SETTLEMENTS: &str =
    "O acerto entre as companhias já tem baixas. Estorne-as antes.";
pub const SIDE_PURGED: &str =
    "A outra companhia foi excluída; este pagamento não pode mais ser estornado.";
pub const REFUND_SIDE_PURGED: &str =
    "A outra companhia foi excluída; este reembolso não pode mais ser lançado nem estornado.";
pub const TRANSACTION_FROM_PAYMENT: &str =
    "Este lançamento é de um pagamento para outra companhia: estorne pelo pagamento.";

/// The one answer for an offer withdrawn, a link removed, a removed account or company, and two
/// companies that no longer share an owner (D1.1, D1.4: no new oracle).
pub fn account_not_offered() -> UseCaseError {
    rule("account_not_offered", ACCOUNT_NOT_OFFERED)
}

fn payable_only() -> UseCaseError {
    rule("intercompany_payable_only", PAYABLE_ONLY)
}

fn title_own_account() -> UseCaseError {
    rule("intercompany_title_own_account", TITLE_OWN_ACCOUNT)
}

/// D1.4: without A's opening date.
fn before_opening() -> UseCaseError {
    invalid("settled_on", BEFORE_OPENING)
}

/// What A's credit card refuses, in one text per operation: never the reason, a month or a bill
/// (ADR 0053 D10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OnTheirCard {
    Payment,
    Reversal,
    Refund,
    RefundReversal,
}

impl OnTheirCard {
    fn refusal(self, account_company_name: &str) -> UseCaseError {
        let refused = match self {
            OnTheirCard::Payment => "Este cartão não pode ser usado agora",
            OnTheirCard::Reversal => "Este pagamento não pode ser estornado agora",
            OnTheirCard::Refund => "Este reembolso não pode ser lançado agora",
            OnTheirCard::RefundReversal => "Este reembolso não pode ser estornado agora",
        };
        rule(
            "card_unavailable_in_other_company",
            &format!("{refused}. Fale com um dono da {account_company_name}."),
        )
    }
}

fn title_has_settlements() -> UseCaseError {
    rule("intercompany_title_has_settlements", TITLE_HAS_SETTLEMENTS)
}

fn side_purged() -> UseCaseError {
    rule("intercompany_payment_side_purged", SIDE_PURGED)
}

fn refund_side_purged() -> UseCaseError {
    rule("intercompany_payment_side_purged", REFUND_SIDE_PURGED)
}

/// What a refund, or its reversal with `settlement:delete`, asks of a member of B.
fn may_refund(actor: &Actor, permission: &'static str) -> Result<(), UseCaseError> {
    actor.require(permission)?;
    actor.require(SHARED_ACCOUNT_USE)
}

/// B refunds while the two companies share an owner, and once the offer is gone only by its
/// owner; an owner of A always may (ADR 0053 D10). Answers the live offer B uses.
async fn may_refund_now(
    sharing: &Sharing,
    actor: &Actor,
    side: PaymentSide,
    expense_company_id: Uuid,
    account_company_id: Uuid,
    account_id: Uuid,
) -> Result<Option<OfferUse>, UseCaseError> {
    if side == PaymentSide::Account {
        return Ok(None);
    }
    let offer_use = match sharing
        .repositories
        .sharing
        .offer_state(expense_company_id, account_id)
        .await?
    {
        OfferState::Live(offer) => Some(OfferUse {
            link_id: offer.link_id,
            offer_id: offer.offer_id,
            offered_to_company_id: expense_company_id,
        }),
        OfferState::Gone | OfferState::Never => {
            actor.require_owner()?;
            None
        }
    };
    if !sharing
        .owners
        .share_an_owner(account_company_id, expense_company_id)
        .await?
    {
        return Err(account_not_offered());
    }
    Ok(offer_use)
}

/// Of these bills, movements and payments, the ones whose description reads `PAYROLL_LINE` to this
/// caller: of a payroll payment between companies, or of its refund. None to who sees the payroll.
pub(crate) async fn hidden_payroll(
    sharing: &dyn SharingRepository,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<HashSet<Uuid>, UseCaseError> {
    if ids.is_empty() || sees_payroll(actor) {
        return Ok(HashSet::new());
    }
    Ok(sharing
        .intercompany_payroll(actor.company_id(), ids)
        .await?)
}

/// The payments as this caller reads them, with their live refunds.
async fn shown(
    sharing: &Sharing,
    actor: &Actor,
    mut views: Vec<PaymentView>,
) -> Result<Vec<PaymentView>, UseCaseError> {
    let company_id = actor.company_id();
    let ids: Vec<Uuid> = views.iter().map(|view| view.id).collect();
    let hidden = hidden_payroll(sharing.repositories.sharing.as_ref(), actor, &ids).await?;
    let pay = hidden_pay(sharing.repositories.titles.as_ref(), actor, &ids).await?;
    for view in &mut views {
        if pay.contains(&view.id) {
            view.payroll_hidden = true;
            view.expense = None;
            view.account = None;
        }
        if view.payroll_hidden || hidden.contains(&view.id) {
            view.description = PAYROLL_LINE.to_string();
        }
    }
    for refund in sharing
        .repositories
        .sharing
        .intercompany_refunds_of(company_id, &ids)
        .await?
    {
        if let Some(view) = views.iter_mut().find(|view| view.id == refund.payment_id) {
            view.refunds.push(refund);
        }
    }
    Ok(views)
}

/// What a refund took off the debt leaves only with the refund.
pub fn settlement_of_refund() -> UseCaseError {
    rule(
        "settlement_of_intercompany_refund",
        "Esta baixa é de um reembolso entre companhias: estorne o reembolso.",
    )
}

pub fn transaction_from_payment() -> UseCaseError {
    rule(
        "transaction_from_intercompany_payment",
        TRANSACTION_FROM_PAYMENT,
    )
}

fn is_conflict(error: &RepositoryError, name: &str) -> bool {
    matches!(error, RepositoryError::Conflict(found) if found == name)
}

/// The two companies of a payment as the flow resolved them, for the period refusal (R8.4): only
/// these names are ever shown, never one looked up from the refused account.
pub(crate) struct Counterparties<'a> {
    pub account_company_id: uuid::Uuid,
    pub account_company_name: &'a str,
    pub expense_company_name: &'a str,
    /// Set when the account is a credit card of A.
    pub card: Option<OnTheirCard>,
    /// A itself writes, and reads what its card refuses.
    pub by_account_side: bool,
}

impl Counterparties<'_> {
    fn unexplained(&self) -> Option<OnTheirCard> {
        self.card.filter(|_| !self.by_account_side)
    }

    fn refusal(&self, closed: ClosedPeriod) -> UseCaseError {
        match self.unexplained() {
            Some(card) => card.refusal(self.account_company_name),
            None => intercompany_closed(self.account_company_name, closed.month()),
        }
    }

    /// What A's card refused, without its reason to B.
    pub(crate) fn on_card(&self, refused: UseCaseError) -> UseCaseError {
        match (refused, self.unexplained()) {
            (UseCaseError::Domain(_), Some(card)) => card.refusal(self.account_company_name),
            (refused, _) => refused,
        }
    }

    /// The closed month of either company, the paying one first (AC-36), before anything that A's
    /// card refuses. With a card the flow touches only the paying company's month.
    pub(crate) async fn check_months(
        &self,
        repositories: &crate::application::usecases::Repositories,
        changes: &crate::application::repositories::traits::unit_of_work::Changes,
    ) -> Result<(), UseCaseError> {
        for touch in &changes.periods {
            if touch.account_id.is_some() {
                continue;
            }
            if let Some(month) = closed_months(repositories, touch.company_id, &[touch.month])
                .await?
                .first()
            {
                let name = if touch.company_id == self.account_company_id {
                    self.account_company_name
                } else {
                    self.expense_company_name
                };
                return Err(intercompany_closed(name, *month));
            }
        }
        Ok(())
    }

    /// The pre-check, last of every check of the flow (R8.4 b).
    pub(crate) async fn check(
        &self,
        repositories: &crate::application::usecases::Repositories,
        changes: &crate::application::repositories::traits::unit_of_work::Changes,
    ) -> Result<(), UseCaseError> {
        if let Err(refused) = check_bills(
            repositories,
            changes,
            &saved_transactions(repositories, changes).await?,
        )
        .await
        {
            return Err(self.on_card(refused));
        }
        match first_closed(repositories, changes).await? {
            Some((company_id, closed)) if company_id == self.account_company_id => {
                Err(self.refusal(closed))
            }
            Some((_, closed)) => Err(intercompany_closed(
                self.expense_company_name,
                closed.month(),
            )),
            None => match check_undone_accounts(repositories, changes).await {
                Err(UseCaseError::Domain(_)) if !self.by_account_side => Err(invalid(
                    "account_id",
                    &format!(
                        "A conta usada neste pagamento, da companhia {0}, foi removida. Para desfazer, a {0} precisa restaurar a conta antes.",
                        self.account_company_name
                    ),
                )),
                checked => checked,
            },
        }
    }

    /// Saves the flow's changes. A month closed since the check is named with its own company; what
    /// A's card refuses meanwhile stays unexplained to B.
    pub(crate) async fn commit(
        &self,
        repositories: &crate::application::usecases::Repositories,
        changes: Changes,
    ) -> Result<(), UseCaseError> {
        let touched = Changes {
            periods: changes.periods.clone(),
            ..Changes::default()
        };
        let Err(error) = repositories.unit_of_work.commit(changes).await else {
            return Ok(());
        };
        let Some(closed) = closed_period_of(&error) else {
            return Err(commit_error(error));
        };
        if matches!(closed, ClosedPeriod::Month { .. }) {
            self.check_months(repositories, &touched).await?;
        }
        Err(self.refusal(closed))
    }
}

fn commit_error(error: RepositoryError) -> UseCaseError {
    if is_conflict(&error, OFFER_GONE) {
        account_not_offered()
    } else if is_conflict(&error, PAYMENT_GONE) {
        UseCaseError::NotFound("intercompany_payment")
    } else if is_conflict(&error, PAYMENT_SETTLED) {
        title_has_settlements()
    } else if is_conflict(&error, PAYMENT_REFUNDED) {
        purchase_has_refund()
    } else if is_conflict(&error, REFUND_OVER_PURCHASE) {
        over_purchase()
    } else if is_conflict(&error, INTERCOMPANY_REFUND_GONE) {
        UseCaseError::NotFound("intercompany_refund")
    } else if is_conflict(&error, INTERCOMPANY_SETTLEMENT_GONE) {
        UseCaseError::NotFound("intercompany_settlement")
    } else {
        error.into()
    }
}
