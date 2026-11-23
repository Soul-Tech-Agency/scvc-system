pub(crate) mod company_layout;
pub(crate) mod layout;
pub(crate) mod purge;

use std::sync::Arc;

use chrono::{DateTime, SubsecRound, Utc};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, CallerKind, UseCaseError};
use uuid::Uuid;

use crate::application::document;
use crate::application::repositories::{LayoutRepository, Saved};
use crate::enterprise::entities::SavedLayout;
use crate::enterprise::value_objects::{Layout, Scope, Source};

pub(crate) const DASHBOARD_CHANGED: &str = "dashboard_changed";
pub(crate) const DASHBOARD_CHANGED_MESSAGE: &str =
    "Seu painel foi alterado em outra janela. Recarregue para ver a versão atual.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DashboardView {
    pub(crate) source: Source,
    pub(crate) layout: Option<Layout>,
    pub(crate) version: Option<i32>,
    pub(crate) updated_at: Option<DateTime<Utc>>,
}

impl DashboardView {
    pub(crate) fn of(saved: Option<SavedLayout>) -> Self {
        match saved {
            Some(saved) => Self {
                source: saved.scope().into(),
                version: Some(saved.version()),
                updated_at: Some(saved.updated_at()),
                layout: Some(saved.layout().clone()),
            },
            None => Self {
                source: Source::None,
                layout: None,
                version: None,
                updated_at: None,
            },
        }
    }
}

pub(crate) fn require_person(actor: &Actor) -> Result<Uuid, UseCaseError> {
    actor.caller().require_user()
}

pub(crate) fn require_system(actor_kind: &CallerKind) -> Result<(), UseCaseError> {
    match actor_kind {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

fn snapshot(saved: &SavedLayout) -> Value {
    json!({
        "layout": document::to_json(saved.layout()),
        "version": saved.version(),
    })
}

fn names(scope: Scope) -> (&'static str, &'static str, &'static str) {
    match scope {
        Scope::Member(_) => ("dashboard.layout.save", "dashboard.layout.reset", "layout"),
        Scope::Company => (
            "dashboard.company_layout.save",
            "dashboard.company_layout.reset",
            "company_layout",
        ),
    }
}

fn subjects(action: ActionPerformed, scope: Scope) -> ActionPerformed {
    match scope {
        Scope::Member(user_id) => action.subject_ids([user_id]),
        Scope::Company => action,
    }
}

pub(crate) async fn current(
    repository: &Arc<dyn LayoutRepository>,
    actor: &Actor,
    scopes: &[Scope],
) -> Result<DashboardView, UseCaseError> {
    for scope in scopes {
        if let Some(saved) = repository.find(actor.company_id(), *scope).await? {
            return Ok(DashboardView::of(Some(saved)));
        }
    }
    Ok(DashboardView::of(None))
}

pub(crate) async fn save(
    repository: &Arc<dyn LayoutRepository>,
    actor: &Actor,
    scope: Scope,
    layout: &Value,
    version: Option<i32>,
) -> Result<SavedLayout, UseCaseError> {
    let layout = document::parse(layout)?;
    let origin = actor.clone();
    let audit = Box::new(move |previous: Option<&SavedLayout>, saved: &SavedLayout| {
        let (action, _, entity) = names(scope);
        let mut record =
            ActionPerformed::new(&origin, action, entity, saved.id()).after(snapshot(saved));
        if let Some(previous) = previous {
            record = record.before(snapshot(previous));
        }
        subjects(record, scope)
    });
    match repository
        .save(
            actor.company_id(),
            scope,
            layout,
            version,
            Utc::now().trunc_subsecs(6),
            audit,
        )
        .await?
    {
        Saved::Done(saved) => Ok(saved),
        Saved::Changed => Err(UseCaseError::Conflict {
            code: DASHBOARD_CHANGED,
            message: DASHBOARD_CHANGED_MESSAGE.into(),
        }),
    }
}

pub(crate) async fn reset(
    repository: &Arc<dyn LayoutRepository>,
    actor: &Actor,
    scope: Scope,
) -> Result<(), UseCaseError> {
    let origin = actor.clone();
    let audit = Box::new(move |removed: &SavedLayout| {
        let (_, action, entity) = names(scope);
        subjects(
            ActionPerformed::new(&origin, action, entity, removed.id()).before(snapshot(removed)),
            scope,
        )
    });
    repository.reset(actor.company_id(), scope, audit).await?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod support {
    use std::collections::BTreeSet;

    use shared_kernel::{Actor, UseCaseError};
    use uuid::Uuid;

    use crate::application::document::tests::sample;
    use crate::enterprise::entities::SavedLayout;
    use crate::enterprise::value_objects::{Layout, Scope};

    pub(crate) fn member(company_id: Uuid, user_id: Uuid) -> Actor {
        Actor::user(None, user_id, company_id, false, BTreeSet::new())
    }

    pub(crate) fn owner(company_id: Uuid, user_id: Uuid) -> Actor {
        Actor::user(None, user_id, company_id, true, BTreeSet::new())
    }

    pub(crate) fn key(company_id: Uuid) -> Actor {
        Actor::integration(
            None,
            Uuid::now_v7(),
            company_id,
            ["stock_balance:read".to_string()].into_iter().collect(),
        )
    }

    pub(crate) fn layout() -> Layout {
        crate::application::document::parse(&sample()).unwrap()
    }

    pub(crate) fn empty() -> Layout {
        Layout::new(1, vec![]).unwrap()
    }

    pub(crate) fn saved(company_id: Uuid, scope: Scope, layout: Layout) -> SavedLayout {
        SavedLayout::new(company_id, scope, layout, chrono::Utc::now())
    }

    pub(crate) fn is_forbidden<T>(result: &Result<T, UseCaseError>, what: &str) -> bool {
        matches!(result, Err(UseCaseError::Forbidden(w)) if *w == what)
    }

    pub(crate) fn is_changed<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(
            result,
            Err(UseCaseError::Conflict { code: "dashboard_changed", message })
                if message == "Seu painel foi alterado em outra janela. Recarregue para ver a versão atual."
        )
    }
}
