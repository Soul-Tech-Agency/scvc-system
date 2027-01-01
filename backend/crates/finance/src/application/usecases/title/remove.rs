use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::title_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::paid_by_other::check_removable;
use crate::application::usecases::period_lock::due_months;
use crate::application::usecases::purchase_request_expense::title_changed;
use crate::application::usecases::{Ports, Repositories, refuse_hidden_pay};
use crate::enterprise::entities::title::Title;

pub struct RemoveTitleRequest {
    pub id: Uuid,
}

pub struct RemoveTitleResponse {
    pub data: Title,
}

pub struct RemoveTitleUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RemoveTitleUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveTitleRequest,
    ) -> Result<RemoveTitleResponse, UseCaseError> {
        actor.require("title:delete")?;
        refuse_hidden_pay(&self.repositories, actor, request.id, "title").await?;

        let stored = self
            .repositories
            .titles
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        check_removable(&self.repositories, &self.ports, actor, &stored).await?;
        let mut title = stored.clone();
        title.remove();

        let action = ActionPerformed::new(actor, "finance.title.remove", "title", title.id())
            .before(title_json(&stored))
            .after(title_json(&title))
            .personal_fields(["/description"])
            .subject_ids(title.partner_id());
        let mut changes = Changes::audited(action);
        changes.periods.extend(due_months(&stored));
        changes.titles.push(Stored::Changed(title.clone()));
        changes.events.extend(title_changed(actor, &title, false));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(RemoveTitleResponse { data: title })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date};
    use crate::enterprise::value_objects::title_kind::TitleKind;

    #[tokio::test]
    async fn a_bill_due_in_a_closed_month_is_not_removed() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        kit.store.close_month(kit.company_id, date("2026-04-01"));

        assert!(matches!(
            RemoveTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), RemoveTitleRequest { id: title.id() })
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-04-01")
        ));
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn removes_a_manual_title_without_settlements() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);

        let removed = RemoveTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["title:delete"]),
                RemoveTitleRequest { id: title.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        assert!(kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn keeps_a_title_with_settlements() {
        let kit = Kit::new();
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        title.settle(1, 1).unwrap();
        kit.store_title(&title);

        assert!(matches!(
            RemoveTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), RemoveTitleRequest { id: title.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_title_delete() {
        let kit = Kit::new();

        assert!(matches!(
            RemoveTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["title:update"]),
                    RemoveTitleRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("title:delete"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_description_before_and_after_and_names_the_partner() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);

        RemoveTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), RemoveTitleRequest { id: title.id() })
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.before.is_some() && action.after.is_some());
        assert_typed_text_is_personal(action, &["Conta manual"]);
        assert_eq!(action.subject_ids, [kit.buyer]);
    }
}
