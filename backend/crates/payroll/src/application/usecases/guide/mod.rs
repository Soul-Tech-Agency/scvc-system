pub mod payables;
pub mod record;
pub mod remove;
pub mod update;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use serde_json::{Value, json};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use self::payables::{GuidePayables, reads_bills};
use crate::application::repositories::traits::guide_repository::TITLE_LINKED;
use crate::application::repositories::traits::revenue_code_repository::RevenueCodeRepository;
use crate::application::usecases::{
    PAYROLL_GUIDE_MANAGE, TITLE_READ, conflict, map_conflict, require_any,
};
use crate::enterprise::entities::guide::{Guide, LineInput, TitleInput};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::TitleRole;
use shared_kernel::RepositoryError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleRequest {
    pub title_id: Uuid,
    pub role: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRequest {
    pub revenue_code_id: Uuid,
    pub amount: i64,
}

pub fn parse_titles(titles: &[TitleRequest]) -> Result<Vec<TitleInput>, DomainError> {
    titles
        .iter()
        .map(|title| {
            Ok(TitleInput {
                title_id: title.title_id,
                role: title.role.parse()?,
            })
        })
        .collect()
}

pub fn parse_lines(lines: &[LineRequest]) -> Vec<LineInput> {
    lines
        .iter()
        .map(|line| LineInput {
            revenue_code_id: line.revenue_code_id,
            amount: line.amount,
        })
        .collect()
}

/// The amounts typed on the lines, for the audit.
const PERSONAL_FIELDS: [&str; 1] = ["/lines"];

/// `kept`: the titles already on the guide. Without `reads_bills` he links only the ones the
/// list offers him; any other id answers as one that doesn't exist.
pub async fn check_titles(
    actor: &Actor,
    titles: &[TitleInput],
    competence: Competence,
    kept: &[Uuid],
    payables: &GuidePayables,
) -> Result<(), UseCaseError> {
    if titles.is_empty() {
        return Ok(());
    }
    if !(actor.has(TITLE_READ) || actor.has(PAYROLL_GUIDE_MANAGE)) {
        return require_any(actor, &[TITLE_READ]);
    }
    if !reads_bills(actor) {
        let offered = payables.offered(actor, competence).await?;
        let known = |id: Uuid| kept.contains(&id) || offered.iter().any(|title| title.id == id);
        if !titles.iter().all(|title| known(title.title_id)) {
            return Err(UseCaseError::NotFound("title"));
        }
    }
    let company_id = actor.company_id();
    let ids: Vec<Uuid> = titles.iter().map(|title| title.title_id).collect();
    let found: HashMap<Uuid, bool> = payables
        .finance
        .titles_by_ids(company_id, &ids)
        .await?
        .into_iter()
        .filter(|title| !title.removed)
        .map(|title| (title.id, title.category_is_payroll))
        .collect();
    for title in titles {
        let payroll = *found
            .get(&title.title_id)
            .ok_or(UseCaseError::NotFound("title"))?;
        match (title.role, payroll) {
            (TitleRole::Personnel, false) => {
                return Err(DomainError::Rule {
                    code: "guide_category_not_payroll",
                    message: "A guia precisa estar numa categoria de folha.".to_string(),
                }
                .into());
            }
            (TitleRole::Personnel, true) => {}
            (_, true) => {
                return Err(DomainError::Rule {
                    code: "guide_category_payroll",
                    message: "O Funrural não é custo de pessoal: use uma categoria de imposto sobre a venda."
                        .to_string(),
                }
                .into());
            }
            (_, false) => {}
        }
    }
    Ok(())
}

pub async fn check_codes(
    company_id: Uuid,
    lines: &[LineInput],
    codes: &dyn RevenueCodeRepository,
) -> Result<(), UseCaseError> {
    let ids: Vec<Uuid> = lines.iter().map(|line| line.revenue_code_id).collect();
    let live = codes
        .find_many(company_id, &ids)
        .await?
        .into_iter()
        .filter(|code| code.deleted_at().is_none())
        .count();
    if live != ids.len() {
        return Err(UseCaseError::NotFound("revenue_code"));
    }
    Ok(())
}

pub fn linked_elsewhere(error: RepositoryError) -> UseCaseError {
    map_conflict(error, TITLE_LINKED, || {
        conflict("title_linked", "Esta conta já está vinculada a outra guia.")
    })
}

pub fn guide_json(guide: &Guide) -> Value {
    json!({
        "id": guide.id(),
        "competence": guide.competence().first_day(),
        "guide_kind": guide.kind().as_str(),
        "titles": guide.titles().iter().map(|title| json!({
            "title_id": title.title_id,
            "role": title.role.as_str(),
        })).collect::<Vec<_>>(),
        "lines": guide.lines().iter().map(|line| json!({
            "revenue_code_id": line.revenue_code_id,
            "amount": line.amount,
        })).collect::<Vec<_>>(),
        "removed": guide.removed().is_some(),
    })
}
