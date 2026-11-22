pub(crate) mod account;
pub(crate) mod board_price;
pub(crate) mod category;
pub(crate) mod freight;
pub(crate) mod input_purchase;
pub(crate) mod movement;
pub(crate) mod operations;
pub(crate) mod purchase;
pub(crate) mod sale;
pub(crate) mod settings;
pub(crate) mod settlement;
pub(crate) mod snapshot;
pub(crate) mod title;
pub(crate) mod transaction;
pub(crate) mod withdrawal;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, CallerKind, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::product_catalog::{CatalogProduct, ProductCatalog};
use crate::application::repositories::{CategoryRepository, Outcome, Refusal, SeedAction};
use crate::enterprise::entities::{Category, Settings, Title, TitleDraft};
use crate::enterprise::value_objects::rules;
use crate::enterprise::value_objects::{SystemCategory, TitleKind, TitleOrigin};

pub(crate) const GRAIN: &str = "grain";

pub(crate) fn accepted<T>(outcome: Outcome<T>) -> Result<T, UseCaseError> {
    let refusal = match outcome {
        Outcome::Done(value) => return Ok(value),
        Outcome::Refused(refusal) => refusal,
    };
    Err(match refusal {
        Refusal::AccountNotFound => UseCaseError::NotFound("account"),
        Refusal::CategoryNotFound => UseCaseError::NotFound("category"),
        Refusal::BoardPriceNotFound => UseCaseError::NotFound("board_price"),
        Refusal::BeforeOpening => rules::transaction_before_opening().into(),
        Refusal::AccountHasBalance => rules::account_has_balance().into(),
        Refusal::AccountHasTransactions => rules::account_has_transactions().into(),
        Refusal::AccountLockedByTransactions => rules::account_locked_by_transactions().into(),
        Refusal::AccountNameInUse => rules::account_name_in_use().into(),
        Refusal::CategoryNameInUse => rules::category_name_in_use().into(),
        Refusal::CategoryInUse => rules::category_in_use().into(),
        Refusal::BoardPriceInUse => rules::board_price_in_use().into(),
    })
}

pub(crate) fn installments_total(plan: &[(NaiveDate, i64)]) -> Result<i64, DomainError> {
    crate::enterprise::value_objects::money::sum(plan.iter().map(|(_, amount)| *amount))
        .ok_or_else(|| DomainError::invalid("installments", "Valor grande demais."))
}

pub(crate) fn require_system(actor: &Actor) -> Result<(), UseCaseError> {
    match actor.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

pub(crate) async fn ensure_categories(
    categories: &dyn CategoryRepository,
    actor: &Actor,
) -> Result<(), RepositoryError> {
    let company_id = actor.company_id();
    let base = ActionPerformed::new(actor, "finance.category.seed", "category", company_id);
    let action: SeedAction = Box::new(move |inserted: &[Category]| {
        base.after(json!({
            "count": inserted.len(),
            "categories": inserted.iter().map(|c| json!({
                "name": c.name(),
                "kind": c.kind().as_str(),
                "system_key": c.system_key().map(|k| k.as_str()),
            })).collect::<Vec<_>>(),
        }))
    });
    categories
        .ensure_defaults(
            company_id,
            &Category::defaults(company_id, Utc::now()),
            action,
        )
        .await
}

pub(crate) fn settings_seed(actor: &Actor) -> ActionPerformed {
    let company_id = actor.company_id();
    ActionPerformed::new(actor, "finance.settings.seed", "settings", company_id)
        .after(snapshot::settings(&Settings::default_for(company_id)))
}

pub(crate) async fn system_category(
    categories: &dyn CategoryRepository,
    actor: &Actor,
    key: SystemCategory,
) -> Result<Uuid, UseCaseError> {
    let company_id = actor.company_id();
    ensure_categories(categories, actor).await?;
    categories
        .find_system(company_id, key)
        .await?
        .map(|category| category.id())
        .ok_or(UseCaseError::NotFound("category"))
}

pub(crate) async fn checked_category(
    categories: &dyn CategoryRepository,
    actor: &Actor,
    id: Uuid,
    kind: crate::enterprise::value_objects::CategoryKind,
) -> Result<Category, UseCaseError> {
    ensure_categories(categories, actor).await?;
    let category = categories
        .find(actor.company_id(), id)
        .await?
        .ok_or(UseCaseError::NotFound("category"))?;
    if category.kind() != kind {
        return Err(rules::category_kind_mismatch().into());
    }
    Ok(category)
}

pub(crate) async fn product(
    products: &dyn ProductCatalog,
    company_id: Uuid,
    id: Uuid,
) -> Result<CatalogProduct, UseCaseError> {
    products
        .find(company_id, &[id])
        .await?
        .into_iter()
        .find(|p| p.id == id && !p.removed)
        .ok_or(UseCaseError::NotFound("product"))
}

pub(crate) fn subjects<const N: usize>(ids: [Option<Uuid>; N]) -> Vec<Uuid> {
    let mut subjects: Vec<Uuid> = Vec::new();
    for id in ids.into_iter().flatten() {
        if !subjects.contains(&id) {
            subjects.push(id);
        }
    }
    subjects
}

pub(crate) async fn product_name(
    products: &dyn ProductCatalog,
    company_id: Uuid,
    id: Uuid,
) -> Result<String, UseCaseError> {
    let mut names = product_names(products, company_id, vec![id]).await?;
    Ok(names.remove(&id).unwrap_or_else(|| "grão".to_string()))
}

pub(crate) async fn product_names(
    products: &dyn ProductCatalog,
    company_id: Uuid,
    mut ids: Vec<Uuid>,
) -> Result<std::collections::HashMap<Uuid, String>, UseCaseError> {
    ids.sort();
    ids.dedup();
    Ok(products
        .find(company_id, &ids)
        .await?
        .into_iter()
        .filter(|p| ids.contains(&p.id))
        .map(|p| (p.id, p.name))
        .collect())
}

pub(crate) fn grain(product: &CatalogProduct) -> Result<(), DomainError> {
    if product.category != GRAIN {
        return Err(rules::product_not_grain());
    }
    Ok(())
}

pub(crate) struct Generated {
    pub(crate) company_id: Uuid,
    pub(crate) kind: TitleKind,
    pub(crate) partner_id: Uuid,
    pub(crate) description: String,
    pub(crate) category_id: Uuid,
    pub(crate) origin: TitleOrigin,
    pub(crate) installments: Vec<(NaiveDate, i64)>,
}

pub(crate) fn generated_title(spec: Generated, now: DateTime<Utc>) -> Result<Title, DomainError> {
    Title::new(
        spec.company_id,
        TitleDraft {
            kind: spec.kind,
            partner_id: spec.partner_id,
            description: spec.description,
            category_id: spec.category_id,
            origin: spec.origin,
            installments: spec.installments,
        },
        now,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_become_rules_or_not_found() {
        let code = |refusal| match accepted::<()>(Outcome::Refused(refusal)) {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => Some(code),
            _ => None,
        };
        assert_eq!(code(Refusal::AccountNameInUse), Some("name_in_use"));
        assert_eq!(code(Refusal::CategoryNameInUse), Some("name_in_use"));
        assert_eq!(
            code(Refusal::BeforeOpening),
            Some("transaction_before_opening")
        );
        assert_eq!(
            code(Refusal::AccountHasBalance),
            Some("account_has_balance")
        );
        assert_eq!(
            code(Refusal::AccountHasTransactions),
            Some("account_has_transactions")
        );
        assert_eq!(
            code(Refusal::AccountLockedByTransactions),
            Some("account_has_transactions")
        );
        assert_eq!(code(Refusal::CategoryInUse), Some("category_in_use"));
        assert_eq!(code(Refusal::BoardPriceInUse), Some("board_price_in_use"));
        assert!(matches!(
            accepted::<()>(Outcome::Refused(Refusal::AccountNotFound)),
            Err(UseCaseError::NotFound("account"))
        ));
        assert!(matches!(
            accepted::<()>(Outcome::Refused(Refusal::CategoryNotFound)),
            Err(UseCaseError::NotFound("category"))
        ));
        assert!(matches!(
            accepted::<()>(Outcome::Refused(Refusal::BoardPriceNotFound)),
            Err(UseCaseError::NotFound("board_price"))
        ));
        assert_eq!(accepted(Outcome::Done(3)).ok(), Some(3));
    }
}

#[cfg(test)]
pub(crate) mod support {
    use std::collections::BTreeSet;

    use shared_kernel::{Actor, DomainError, UseCaseError};
    use uuid::Uuid;

    pub(crate) fn owner(company_id: Uuid) -> Actor {
        Actor::user(None, Uuid::now_v7(), company_id, true, BTreeSet::new())
    }

    pub(crate) fn restricted(company_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::user(
            None,
            Uuid::now_v7(),
            company_id,
            false,
            permissions.iter().map(|p| p.to_string()).collect(),
        )
    }

    pub(crate) fn is_forbidden<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::Forbidden(_)))
    }

    pub(crate) fn is_not_found<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::NotFound(_)))
    }

    pub(crate) fn rule_code<T>(result: &Result<T, UseCaseError>) -> Option<&'static str> {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => Some(code),
            _ => None,
        }
    }

    pub(crate) fn invalid_field<T>(result: &Result<T, UseCaseError>) -> Option<&'static str> {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => Some(field),
            _ => None,
        }
    }
}
