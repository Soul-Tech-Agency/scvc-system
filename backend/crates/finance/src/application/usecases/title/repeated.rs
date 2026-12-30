use chrono::NaiveDate;
use shared_kernel::{
    Actor, Detailed, DetailedStatus, ErrorDuplicateTitle, PageRequest, UseCaseError,
};
use uuid::Uuid;

use crate::application::repositories::traits::title_repository::TitleFilter;
use crate::application::usecases::Repositories;
use crate::application::usecases::document::sees_payroll;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOriginKind;

/// The most titles compared, one page of the list: past it a repeated one may go unnoticed.
const COMPARED: u32 = 100;

/// What makes two titles look the same (FIN-P4).
pub struct NewTitle {
    pub kind: TitleKind,
    pub partner_id: Option<Uuid>,
    pub amount: i64,
    pub first_due_on: Option<NaiveDate>,
}

impl NewTitle {
    pub fn of(title: &Title) -> Self {
        Self {
            kind: title.kind(),
            partner_id: title.partner_id(),
            amount: title.amount(),
            first_due_on: first_due_on(title),
        }
    }
}

fn first_due_on(title: &Title) -> Option<NaiveDate> {
    title
        .installments()
        .iter()
        .map(|installment| installment.due_on())
        .min()
}

/// The 409 `possible_duplicate_title` with the live titles of any origin that look like this one;
/// `None` without one or without a partner. The caller saves anyway once the person confirms.
pub async fn repeated(
    repositories: &Repositories,
    actor: &Actor,
    new: &NewTitle,
) -> Result<Option<UseCaseError>, UseCaseError> {
    let (Some(partner_id), Some(due_on)) = (new.partner_id, new.first_due_on) else {
        return Ok(None);
    };
    let company_id = actor.company_id();
    let filter = TitleFilter {
        kind: Some(new.kind),
        partner_id: Some(partner_id),
        due: DatePeriod::new(Some(due_on), Some(due_on))?,
        ..TitleFilter::default()
    };
    let page = PageRequest::new(Some(1), Some(COMPARED))?;
    let found = repositories
        .titles
        .list(company_id, &filter, today(), &page)
        .await?;
    let mut duplicates = Vec::new();
    for title in found.items {
        if title.is_reversed()
            || title.amount() != new.amount
            || first_due_on(&title) != Some(due_on)
        {
            continue;
        }
        let shown = visible(repositories, actor, &title).await?;
        duplicates.push(ErrorDuplicateTitle {
            id: shown.then(|| title.id()),
            description: shown.then(|| title.description().to_string()),
            amount: title.amount(),
            due_on,
        });
    }
    if duplicates.is_empty() {
        return Ok(None);
    }
    let mut refusal = Detailed::new(
        DetailedStatus::Conflict,
        "possible_duplicate_title",
        "Já existe uma conta igual a esta: mesmo parceiro, mesmo valor e mesmo vencimento. Confira antes de salvar.",
    );
    refusal.duplicates = duplicates;
    Ok(Some(refusal.into()))
}

async fn visible(
    repositories: &Repositories,
    actor: &Actor,
    title: &Title,
) -> Result<bool, UseCaseError> {
    if !actor.has("title:read") {
        return Ok(false);
    }
    if sees_payroll(actor) {
        return Ok(true);
    }
    if title.origin().kind() == TitleOriginKind::EmployeePayment {
        return Ok(false);
    }
    Ok(repositories
        .categories
        .find(actor.company_id(), title.category_id())
        .await?
        .is_some_and(|category| !category.is_payroll()))
}
