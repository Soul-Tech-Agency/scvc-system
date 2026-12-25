pub mod catalog;
pub mod delete_of_member;
pub mod get;
pub mod preview;
pub mod preview_chart;
pub mod product_rules;
pub mod purge_of_company;
pub mod purge_of_user;
pub mod reference_rules;
pub mod reset;
pub mod suggest;
pub mod update;
pub mod values;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, CallerKind, DomainError, RepositoryError, UseCaseError};
use tokio::time::Instant;
use uuid::Uuid;

use crate::application::evaluation::card_value::Failure;
use crate::application::evaluation::reader::SourceReader;
use crate::application::layout_state::{layout_state, personal_fields};
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;
use crate::enterprise::entities::card::Layout;
use crate::enterprise::entities::dashboard::Dashboard;
use crate::enterprise::value_objects::brasilia::brasilia_date;
use crate::enterprise::value_objects::formula::invalid;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredLayout {
    pub version: i32,
    pub layout: Layout,
}

impl From<&Dashboard> for StoredLayout {
    fn from(dashboard: &Dashboard) -> Self {
        Self {
            version: dashboard.version(),
            layout: dashboard.layout().clone(),
        }
    }
}

fn member(actor: &Actor) -> Result<Uuid, UseCaseError> {
    actor.caller().require_user()
}

fn require_system(caller: &Caller) -> Result<(), UseCaseError> {
    if *caller.kind() == CallerKind::System {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("system"))
    }
}

/// A chart sent to the preview of a number, or a number to the preview of a chart.
pub fn wrong_kind(field: &'static str) -> DomainError {
    invalid(field, "Este tipo de card não é calculado aqui.")
}

fn stale() -> UseCaseError {
    UseCaseError::Conflict {
        code: "conflict",
        message: "O painel foi alterado em outra tela. Recarregue para ver a versão atual."
            .to_string(),
    }
}

fn unreadable(failure: Failure) -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Unexpected(
        format!("a dashboard source could not be read: {failure:?}").into(),
    ))
}

async fn open_reader(
    sources: &Arc<dyn EvaluationSources>,
    actor: &Actor,
    at: DateTime<Utc>,
) -> Result<SourceReader, UseCaseError> {
    let started = Instant::now();
    Ok(SourceReader::new(
        sources.open(at).await?,
        actor.company_id(),
        brasilia_date(at),
        started,
    ))
}

async fn read_version(
    repository: &Arc<dyn DashboardRepository>,
    actor: &Actor,
    user_id: Uuid,
    version: i32,
) -> Result<Option<Dashboard>, UseCaseError> {
    let stored = repository.find(actor.company_id(), user_id).await?;
    if stored.as_ref().map_or(0, Dashboard::version) != version {
        return Err(stale());
    }
    Ok(stored)
}

async fn write(
    repository: &Arc<dyn DashboardRepository>,
    actor: &Actor,
    user_id: Uuid,
    stored: Option<&Dashboard>,
    layout: Layout,
    action: &str,
) -> Result<StoredLayout, UseCaseError> {
    let dashboard = match stored {
        Some(stored) => stored.replaced(layout),
        None => Dashboard::new(actor.company_id(), user_id, layout),
    };
    let empty = Layout::default();
    let before = stored.map_or(&empty, Dashboard::layout);
    let after = dashboard.layout();
    let mut personal = personal_fields(before);
    for field in personal_fields(after) {
        if !personal.contains(&field) {
            personal.push(field);
        }
    }
    let action = ActionPerformed::new(actor, action, "dashboard", dashboard.id())
        .before(layout_state(before))
        .after(layout_state(after))
        .personal_fields(personal)
        .subject_ids([dashboard.id(), user_id]);
    let written = match stored {
        Some(stored) => {
            repository
                .update(&dashboard, stored.version(), &action)
                .await
        }
        None => repository.insert(&dashboard, &action).await,
    };
    match written {
        Ok(()) => Ok(StoredLayout::from(&dashboard)),
        Err(RepositoryError::Conflict(_)) => Err(stale()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::NaiveDate;

    use super::*;
    use crate::application::ports::fakes::{FakeSources, OpenTitle};

    #[tokio::test]
    async fn the_sources_and_today_share_one_moment_at_midnight_in_brasilia() {
        let company_id = Uuid::now_v7();
        let sources = FakeSources::default();
        sources.change(|figures| {
            figures.company_id = company_id;
            figures.titles.push(OpenTitle {
                receivable: true,
                amount: 100,
                due_on: NaiveDate::from_ymd_opt(2026, 12, 24).unwrap(),
            });
        });
        let actor = Actor::user(None, Uuid::now_v7(), company_id, true, BTreeSet::new());
        let ports: Arc<dyn EvaluationSources> = Arc::new(sources.clone());

        for (at, overdue) in [("2026-12-25T02:59:59Z", 0), ("2026-12-25T03:00:00Z", 100)] {
            let at = DateTime::parse_from_rfc3339(at).unwrap().to_utc();
            let mut reader = open_reader(&ports, &actor, at).await.unwrap();

            assert_eq!(sources.read(|figures| figures.opened_at), Some(at));
            assert_eq!(
                reader.titles(None).await.unwrap().receivable_overdue,
                overdue
            );
        }
    }
}
