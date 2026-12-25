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
use crate::application::usecases::{Repositories, rule};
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
    let payroll = matches!(title.origin(), TitleOrigin::EmployeePayment(_))
        || repositories
            .categories
            .find_many(actor.company_id(), &[title.category_id()])
            .await?
            .iter()
            .any(|category| category.is_payroll());
    match payroll {
        true if !sees_payroll(actor) => Err(UseCaseError::NotFound("title")),
        true => Ok((title, PAYROLL_READ)),
        false => Ok((title, "title:read")),
    }
}
