use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::title_json;
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::document::link_json as document_link_json;
use crate::application::usecases::paid_by_other::check_removable;
use crate::application::usecases::period_lock::due_months;
use crate::application::usecases::purchase_request_expense::title_changed;
use crate::application::usecases::{Ports, Repositories, rule, shareholder};
use crate::enterprise::entities::title::Title;

/// Audits the document links a hard title purge deletes, its settlements' included (M2), and
/// names them in `changes` so the transaction deletes exactly those (DBA L-4).
pub async fn audit_purged_links(
    repositories: &Repositories,
    actor: &Actor,
    title: &Title,
    changes: &mut Changes,
) -> Result<(), UseCaseError> {
    let links = repositories
        .documents
        .links_of_title_tree(actor.company_id(), title.id())
        .await?;
    if links.is_empty() {
        return Ok(());
    }
    let payroll = repositories
        .documents
        .title_documents(actor.company_id(), &[title.id()], &[], true)
        .await?
        .get(&title.id())
        .is_some_and(|summary| summary.payroll);
    for link in links {
        changes.purged_title_links.push(link.id);
        changes.actions.push(
            ActionPerformed::new(actor, "finance.document.unlink", "document_link", link.id)
                .before(document_link_json(&link))
                .subject_ids(title.partner_id())
                .read_permission(if payroll {
                    shared_kernel::value_objects::PAYROLL_READ
                } else {
                    "title:read"
                }),
        );
    }
    Ok(())
}

pub const OFFSET_HISTORY_MESSAGE: &str =
    "Esta conta tem compensações no histórico e não pode ser excluída definitivamente.";

pub fn title_has_offset_history() -> UseCaseError {
    rule("title_has_offset_history", OFFSET_HISTORY_MESSAGE)
}

pub fn title_has_card_history() -> UseCaseError {
    rule(
        "title_has_card_history",
        "Esta conta de folha foi paga com cartão de crédito e não pode ser excluída definitivamente.",
    )
}

pub struct PurgeTitleRequest {
    pub id: Uuid,
}

pub struct PurgeTitleResponse {
    pub data: Title,
}

pub struct PurgeTitleUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl PurgeTitleUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeTitleRequest,
    ) -> Result<PurgeTitleResponse, UseCaseError> {
        actor.require_owner()?;

        let title = self
            .repositories
            .titles
            .find_any(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        check_removable(&self.repositories, &self.ports, actor, &title).await?;
        if self
            .repositories
            .settlements
            .has_offset_history(actor.company_id(), title.id())
            .await?
        {
            return Err(title_has_offset_history());
        }

        let action = ActionPerformed::new(actor, "finance.title.purge", "title", title.id())
            .before(title_json(&title))
            .personal_fields(["/description"])
            .subject_ids(title.partner_id());
        let mut changes = Changes::audited(action);
        audit_purged_links(&self.repositories, actor, &title, &mut changes).await?;
        shareholder::audit_purged_marks(&self.repositories, actor, &title, &mut changes).await?;
        changes.purged_titles.push(title.clone());
        if !title.is_removed() {
            changes.periods.extend(due_months(&title));
            changes.events.extend(title_changed(actor, &title, false));
        }
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(shareholder::purge_refusal)?;

        Ok(PurgeTitleResponse { data: title })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date};
    use crate::enterprise::value_objects::title_kind::TitleKind;

    #[tokio::test]
    async fn only_a_bill_already_removed_is_purged_in_a_closed_month() {
        let kit = Kit::new();
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        kit.store.close_month(kit.company_id, date("2026-04-01"));
        let usecase = PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), PurgeTitleRequest { id: title.id() })
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-04-01")
        ));

        title.remove();
        kit.store_title(&title);
        usecase
            .handle(&kit.owner(), PurgeTitleRequest { id: title.id() })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn the_owner_purges_a_manual_title_even_removed() {
        let kit = Kit::new();
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        title.remove();
        kit.store_title(&title);

        PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), PurgeTitleRequest { id: title.id() })
            .await
            .unwrap();

        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn a_live_shareholder_mark_refuses_the_purge_and_nothing_is_written() {
        let kit = Kit::new();
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        title.remove();
        kit.store_title(&title);
        let mark = crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark::new(
            kit.company_id,
            title.id(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        kit.store.seed(|state| state.shareholder_marks.push(mark));

        let result = PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), PurgeTitleRequest { id: title.id() })
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_shareholder_mark",
                ..
            }))
        ));
        assert_eq!(kit.store.titles().len(), 1);
        assert_eq!(kit.store.state().shareholder_marks.len(), 1);
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn an_unmarked_shareholder_mark_goes_with_the_title_and_is_audited() {
        let kit = Kit::new();
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        title.remove();
        kit.store_title(&title);
        let partner = Uuid::now_v7();
        let mut mark = crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark::new(
            kit.company_id,
            title.id(),
            partner,
            Uuid::now_v7(),
        );
        mark.unmark(Uuid::now_v7(), "Engano").unwrap();
        kit.store
            .seed(|state| state.shareholder_marks.push(mark.clone()));

        PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), PurgeTitleRequest { id: title.id() })
            .await
            .unwrap();

        assert!(kit.store.titles().is_empty());
        assert!(kit.store.state().shareholder_marks.is_empty());
        let actions = kit.store.actions();
        let purged = actions
            .iter()
            .find(|action| action.action == "finance.shareholder_bill_mark.purge")
            .unwrap();
        assert_eq!(purged.entity_id, mark.id());
        let before = purged.before.as_ref().unwrap();
        assert_eq!(before["title_id"], serde_json::json!(title.id()));
        assert_eq!(before["unmark_reason"], serde_json::json!("Engano"));
        assert_eq!(
            purged.personal_fields,
            ["/partner_id", "/description", "/unmark_reason"]
        );
        assert_eq!(purged.subject_ids, [partner]);
        assert_eq!(
            purged.read_permission.as_deref(),
            Some("shareholder_account:read")
        );
    }

    #[tokio::test]
    async fn same_rules_as_remove_and_only_the_owner() {
        let kit = Kit::new();
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        title.settle(1, 1).unwrap();
        kit.store_title(&title);
        let usecase = PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), PurgeTitleRequest { id: title.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["title:delete"]),
                    PurgeTitleRequest { id: title.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_description_of_what_was_purged_and_names_the_partner() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);

        PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), PurgeTitleRequest { id: title.id() })
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.before.is_some() && action.after.is_none());
        assert_typed_text_is_personal(action, &["Conta manual"]);
        assert_eq!(action.subject_ids, [kit.supplier]);
    }
}
