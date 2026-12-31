//! An installment someone else paid with their own card (ADR 0053 D9). Not paid back: a settlement
//! with no account, under a label. Paid back: the installment stays open, owed to that person.
pub mod register;
#[cfg(test)]
mod tests;
pub mod undo;

use shared_kernel::value_objects::PAYROLL_READ;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::document::sees_payroll;
use crate::application::usecases::intercompany::both_sides::settled_on_both_sides;
use crate::application::usecases::not_charged::origin_guard;
use crate::application::usecases::{Ports, Repositories, rule};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub fn settlement_paid_by_other() -> UseCaseError {
    rule(
        "settlement_paid_by_other",
        "Esta parcela foi paga com o cartão de outra pessoa. Desfaça pela conta.",
    )
}

/// The live title, and who may read its audit. A payroll title answers 404 to who has no Folha,
/// before any answer that could tell its amount.
async fn title_of(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
) -> Result<(Title, &'static str), UseCaseError> {
    let title = repositories
        .titles
        .find(actor.company_id(), id)
        .await?
        .ok_or(UseCaseError::NotFound("title"))?;
    match is_payroll(repositories, actor, &title).await? {
        true if !sees_payroll(actor) => Err(UseCaseError::NotFound("title")),
        true => Ok((title, PAYROLL_READ)),
        false => Ok((title, "title:read")),
    }
}

pub(crate) async fn is_payroll(
    repositories: &Repositories,
    actor: &Actor,
    title: &Title,
) -> Result<bool, UseCaseError> {
    Ok(matches!(title.origin(), TitleOrigin::EmployeePayment(_))
        || repositories
            .categories
            .find_many(actor.company_id(), &[title.category_id()])
            .await?
            .iter()
            .any(|category| category.is_payroll()))
}

/// A bill between companies, or its refund, is as payroll as the payment it came from; one that
/// may be of payroll counts as such.
pub(crate) async fn may_be_payroll(
    repositories: &Repositories,
    actor: &Actor,
    title: &Title,
) -> Result<bool, UseCaseError> {
    if is_payroll(repositories, actor, title).await? {
        return Ok(true);
    }
    let company_id = actor.company_id();
    Ok(match title.origin() {
        TitleOrigin::IntercompanyPayable(id) | TitleOrigin::IntercompanyReceivable(id) => {
            repositories
                .sharing
                .intercompany_payment(company_id, id)
                .await?
                .and_then(|payment| payment.payroll())
                != Some(false)
        }
        TitleOrigin::IntercompanyRefundPayable(id)
        | TitleOrigin::IntercompanyRefundReceivable(id) => repositories
            .sharing
            .intercompany_refund(company_id, id)
            .await?
            .is_none_or(|refund| refund.payroll),
        _ => false,
    })
}

/// " a {name}" of who is owed, only for who may read partners and that title; else nothing.
async fn owed_to(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    title: &Title,
    partner_id: Uuid,
) -> Result<String, UseCaseError> {
    if !actor.has("partner:read")
        || !actor.has("title:read")
        || (!sees_payroll(actor) && is_payroll(repositories, actor, title).await?)
    {
        return Ok(String::new());
    }
    let names = ports
        .partners
        .names(actor.company_id(), &[partner_id])
        .await?;
    Ok(names
        .get(&partner_id)
        .map(|name| format!(" a {name}"))
        .unwrap_or_default())
}

pub fn installment_marked(to: &str) -> UseCaseError {
    rule(
        "installment_marked_for_reimbursement",
        &format!(
            "Esta parcela está marcada para reembolso{to}. Desfaça a marca antes de estornar."
        ),
    )
}

/// While an installment is owed to who paid it, what was settled before the mark stays as it is. A
/// balance paid in two companies at once is never undone in one of them.
pub async fn check_reversal(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    title: &Title,
    settlement: &Settlement,
) -> Result<(), UseCaseError> {
    if title.origin().intercompany_payment_id().is_some()
        && !repositories
            .sharing
            .paid_on_both_sides(actor.company_id(), &[settlement.id()])
            .await?
            .is_empty()
    {
        return Err(settled_on_both_sides());
    }
    match title.owed_after(settlement.installment_number(), settlement.created_at()) {
        Some(partner_id) => Err(installment_marked(
            &owed_to(repositories, ports, actor, title, partner_id).await?,
        )),
        None => Ok(()),
    }
}

/// What keeps a title from being removed or erased; one with nothing paid and an installment
/// owed to a person says to whom.
pub async fn check_removable(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    title: &Title,
) -> Result<(), UseCaseError> {
    let owed = title
        .installments()
        .iter()
        .find_map(|installment| installment.reimbursement())
        .filter(|_| !title.is_generated() && title.settled() == 0);
    if let Some(owed) = owed {
        let to = owed_to(repositories, ports, actor, title, owed.partner_id).await?;
        return Err(rule(
            "title_marked_for_reimbursement",
            &format!(
                "Esta conta está marcada para reembolso{to}. Desfaça a marca antes de apagar."
            ),
        ));
    }
    origin_guard::checked(
        repositories,
        actor.company_id(),
        &[title.id()],
        title.check_removable(),
    )
    .await
}
