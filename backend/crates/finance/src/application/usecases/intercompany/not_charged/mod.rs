//! "Não cobrar" on a balance between two companies of the same owner (#140 N2, ADR 0042 D5 and
//! amendment A3, A11.6): both companies' inter-company titles close together or not at all, by an
//! owner of both. The other company is found through the payment, never named by the client, and
//! only its name, its title's kind and whether the amount fits are ever answered.
pub mod preview;
pub mod register;
pub mod reverse;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{PAYROLL_READ, capped_money};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::commit_error;
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::repositories::traits::unit_of_work::{Changes, closed_period_of};
use crate::application::usecases::not_charged::token::{
    PreviewClaims, SESSION_CHANNEL, TitleBinding,
};
use crate::application::usecases::not_charged::{
    BEFORE_ISSUE, NotChargedInput, READ_PERMISSION, issued_on, offset_summary, owner_only,
    require_owner_on_screen, title_summary,
};
use crate::application::usecases::paid_by_other::may_be_payroll;
use crate::application::usecases::period_lock::{closed_months, intercompany_closed};
use crate::application::usecases::title::check_version;
use crate::application::usecases::{Repositories, invalid, rule};
use crate::enterprise::entities::intercompany_payment::{IntercompanyPayment, PaymentSide};
use crate::enterprise::entities::offset::{NotChargedDraft, Offset, PlannedOffset};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::{AFTER_TODAY, first_of_month, today};
use crate::enterprise::value_objects::not_charged_reason::NotChargedReason;

pub const KIND: &str = "not_charged";
pub const NOT_INTERCOMPANY: &str = "Escolha contas de acerto entre companhias.";
pub const EXCEEDS_HERE: &str = "O valor passa do que está em aberto nesta companhia.";
pub const EXCEEDS_THERE: &str = "O valor passa do que está em aberto na outra companhia.";
pub const SIDE_PURGED: &str =
    "A outra companhia foi excluída; este acerto não pode mais deixar de ser cobrado.";
pub const REVERSAL_SIDE_PURGED: &str =
    "A outra companhia foi excluída; este Não cobrado não pode mais ser estornado.";

/// One company of the pair: its title as read and as it stays.
pub struct CheckedSide {
    pub company_id: Uuid,
    pub company_name: String,
    pub title: Title,
    pub after: Title,
    pub planned: PlannedOffset,
}

pub struct CheckedPair {
    pub id: Uuid,
    pub payment_id: Uuid,
    pub link_id: Option<Uuid>,
    pub reason: NotChargedReason,
    pub own: CheckedSide,
    pub other: CheckedSide,
}

/// What a payment's row says of one company of the pair.
pub(super) struct PaidSide {
    pub company_id: Uuid,
    pub company_name: String,
    pub title_id: Uuid,
}

/// The payment's two sides, the active company's first; `None` once either company is purged.
pub(super) fn sides_of(
    payment: &IntercompanyPayment,
    company_id: Uuid,
) -> Option<(PaidSide, PaidSide)> {
    let expense = payment.expense().map(|side| PaidSide {
        company_id: side.company_id,
        company_name: payment.snapshots().expense_company_name.clone(),
        title_id: side.payable_title_id,
    })?;
    let account = payment.account().map(|side| PaidSide {
        company_id: side.company_id,
        company_name: payment.snapshots().account_company_name.clone(),
        title_id: side.receivable_title_id,
    })?;
    match payment.side_of(company_id)? {
        PaymentSide::Expense => Some((expense, account)),
        PaymentSide::Account => Some((account, expense)),
    }
}

/// A3.1: an owner of the other company too, read live; the same answer as a non-owner's here.
async fn require_owner_there(
    owners: &dyn OwnerDirectory,
    other_company_id: Uuid,
    user_id: Uuid,
) -> Result<(), UseCaseError> {
    if owners.is_owner(other_company_id, user_id).await? {
        Ok(())
    } else {
        Err(owner_only())
    }
}

/// Whether the actor may "Não cobrar" this inter-company title now: the screen hides the action
/// otherwise; the register still checks everything.
pub async fn can_not_charge_pair(
    repositories: &Repositories,
    owners: &dyn OwnerDirectory,
    actor: &Actor,
    title: &Title,
) -> Result<bool, UseCaseError> {
    let (Ok(user_id), Some(payment_id)) = (
        require_owner_on_screen(actor),
        title.origin().intercompany_payment_id(),
    ) else {
        return Ok(false);
    };
    if title.open_amount() <= 0 {
        return Ok(false);
    }
    let Some((_, other)) = repositories
        .sharing
        .intercompany_payment(actor.company_id(), payment_id)
        .await?
        .filter(|payment| !payment.is_reversed())
        .and_then(|payment| sides_of(&payment, actor.company_id()))
    else {
        return Ok(false);
    };
    owners.is_owner(other.company_id, user_id).await
}

/// ADR 0042 D5.3's checks in order, every one before any write; plans both offsets on copies of
/// the titles.
async fn check(
    repositories: &Repositories,
    owners: &dyn OwnerDirectory,
    actor: &Actor,
    user_id: Uuid,
    input: &NotChargedInput,
) -> Result<CheckedPair, UseCaseError> {
    let company_id = actor.company_id();
    let reason = NotChargedReason::parse(&input.reason)?;
    if input.settled_on > today() {
        return Err(invalid("settled_on", AFTER_TODAY));
    }
    if input.amount <= 0 {
        return Err(invalid("amount", "Informe um valor maior que zero."));
    }
    capped_money("amount", input.amount)?;

    let title = repositories
        .titles
        .find(company_id, input.title_id)
        .await?
        .ok_or(UseCaseError::NotFound("title"))?;
    let payment_id = title
        .origin()
        .intercompany_payment_id()
        .ok_or_else(|| rule("intercompany_settlement_titles", NOT_INTERCOMPANY))?;
    let payment = repositories
        .sharing
        .intercompany_payment(company_id, payment_id)
        .await?
        .filter(|payment| !payment.is_reversed())
        .ok_or(UseCaseError::NotFound("title"))?;
    let (own, other) = sides_of(&payment, company_id)
        .ok_or_else(|| rule("intercompany_payment_side_purged", SIDE_PURGED))?;
    require_owner_there(owners, other.company_id, user_id).await?;
    check_version(&title, Some(input.version))?;
    let mirror = repositories
        .titles
        .find(other.company_id, other.title_id)
        .await?
        .ok_or(UseCaseError::NotFound("title"))?;
    if input.settled_on < issued_on(&title) || input.settled_on < issued_on(&mirror) {
        return Err(invalid("settled_on", BEFORE_ISSUE));
    }
    for (title, exceeds) in [(&title, EXCEEDS_HERE), (&mirror, EXCEEDS_THERE)] {
        if input.amount > title.open_amount() {
            return Err(rule("settlement_exceeds_installment", exceeds));
        }
    }

    let id = Uuid::now_v7();
    let plan = |side: PaidSide, title: Title| -> Result<CheckedSide, UseCaseError> {
        let mut after = title.clone();
        let planned = Offset::not_charge_between(
            NotChargedDraft {
                company_id: side.company_id,
                amount: input.amount,
                settled_on: input.settled_on,
                reason: reason.clone(),
                created_by: user_id,
            },
            id,
            &mut after,
        )?;
        Ok(CheckedSide {
            company_id: side.company_id,
            company_name: side.company_name,
            title,
            after,
            planned,
        })
    };
    let own = plan(own, title)?;
    let other = plan(other, mirror)?;
    check_months(
        repositories,
        [
            (own.company_id, own.company_name.as_str()),
            (other.company_id, other.company_name.as_str()),
        ],
        input.settled_on,
    )
    .await?;
    Ok(CheckedPair {
        id,
        payment_id: payment.id(),
        link_id: payment.link_id(),
        reason,
        own,
        other,
    })
}

fn claims(
    actor: &Actor,
    user_id: Uuid,
    checked: &CheckedPair,
    input: &NotChargedInput,
) -> PreviewClaims {
    PreviewClaims {
        company_id: actor.company_id(),
        actor_id: user_id,
        channel: SESSION_CHANNEL,
        titles: [&checked.own.title, &checked.other.title]
            .map(|title| TitleBinding {
                id: title.id(),
                version: title.version(),
                open_amount: title.open_amount(),
            })
            .into(),
        amount: input.amount,
        settled_on: input.settled_on,
        reason: checked.reason.as_str().to_string(),
        reverse_commission: false,
        commissions: Vec::new(),
        broker_payables: Vec::new(),
        charged_brokers: Vec::new(),
    }
}

/// A closed month in either company refuses the pair, naming the company it is closed in.
pub(super) async fn check_months(
    repositories: &Repositories,
    companies: [(Uuid, &str); 2],
    date: NaiveDate,
) -> Result<(), UseCaseError> {
    for (company_id, name) in companies {
        if let Some(month) = closed_months(repositories, company_id, &[first_of_month(date)])
            .await?
            .first()
        {
            return Err(intercompany_closed(name, *month));
        }
    }
    Ok(())
}

/// Saves both companies' rows; a month closed since the check answers the same refusal.
pub(super) async fn commit(
    repositories: &Repositories,
    companies: [(Uuid, &str); 2],
    date: NaiveDate,
    changes: Changes,
) -> Result<(), UseCaseError> {
    let Err(error) = repositories.unit_of_work.commit(changes).await else {
        return Ok(());
    };
    let Some(closed) = closed_period_of(&error) else {
        return Err(commit_error(error));
    };
    check_months(repositories, companies, date).await?;
    Err(intercompany_closed(companies[0].1, closed.month()))
}

/// Who reads the texts of a pair in both companies' audits: of a payroll payment, only who sees
/// the payroll.
async fn readers_of(
    repositories: &Repositories,
    actor: &Actor,
    title: &Title,
) -> Result<&'static str, UseCaseError> {
    Ok(if may_be_payroll(repositories, actor, title).await? {
        PAYROLL_READ
    } else {
        READ_PERMISSION
    })
}

/// One company's audit copy: its own title and offset, and the other company's name only.
struct AuditedSide<'a> {
    before: &'a Title,
    after: &'a Title,
    offset: &'a Offset,
    settlement_ids: Vec<Uuid>,
    other_company_name: &'a str,
}

fn audited(
    actor: &Actor,
    readers: &str,
    action: &'static str,
    pair_id: Uuid,
    side: AuditedSide<'_>,
) -> ActionPerformed {
    ActionPerformed::new(actor, action, "intercompany_settlement", pair_id)
        .after(json!({
            "kind": KIND,
            "other_company_name": side.other_company_name,
            "title": title_summary(side.after),
            "offset": offset_summary(side.offset),
            "reason": side.offset.reason(),
            "reversal_reason": side.offset.reversal_reason(),
            "reversed_by": side.offset.reversed_by(),
            "reversed_at": side.offset.deleted_at(),
            "open_before": side.before.open_amount(),
            "open_after": side.after.open_amount(),
            "settlement_ids": side.settlement_ids,
        }))
        .personal_fields(["/reason", "/reversal_reason", "/title/description"])
        .read_permission(readers)
        .subject_ids(side.after.partner_id())
}
