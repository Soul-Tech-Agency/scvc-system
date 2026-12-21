use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::register_bill_mark::{NamedMark, named_mark};
use super::{MARK_PERSONAL_FIELDS, READ, mark_json, require_mark};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Ports, Repositories};

const MARK_GONE: &str = "finance.shareholder_bill_marks";

pub struct UnmarkShareholderBillMarkRequest {
    pub id: Uuid,
    pub reason: String,
}

pub struct UnmarkShareholderBillMarkResponse {
    pub data: NamedMark,
}

pub struct UnmarkShareholderBillMarkUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UnmarkShareholderBillMarkUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UnmarkShareholderBillMarkRequest,
    ) -> Result<UnmarkShareholderBillMarkResponse, UseCaseError> {
        let user_id = require_mark(actor)?;
        let company_id = actor.company_id();
        let before = self
            .repositories
            .shareholders
            .live_mark(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("shareholder_bill_mark"))?;
        let mut mark = before.clone();
        mark.unmark(user_id, &request.reason)?;
        let description = self
            .repositories
            .titles
            .find_any(company_id, mark.title_id())
            .await?
            .map(|title| title.description().to_string())
            .unwrap_or_default();
        let action = ActionPerformed::new(
            actor,
            "finance.shareholder_bill_mark.unmark",
            "shareholder_bill_mark",
            mark.id(),
        )
        .before(mark_json(&before, &description))
        .after(mark_json(&mark, &description))
        .personal_fields(MARK_PERSONAL_FIELDS)
        .subject_ids([mark.partner_id()])
        .read_permission(READ);
        let mut changes = Changes {
            actions: vec![action],
            ..Changes::default()
        };
        changes
            .shareholder
            .bill_marks
            .push(Stored::Changed(mark.clone()));
        match self.repositories.unit_of_work.commit(changes).await {
            Err(RepositoryError::Conflict(name)) if name == MARK_GONE => {
                return Err(UseCaseError::NotFound("shareholder_bill_mark"));
            }
            result => result?,
        };
        Ok(UnmarkShareholderBillMarkResponse {
            data: named_mark(&self.ports, mark).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::shareholder::fixtures::Shareholders;
    use crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark;

    async fn unmark(
        kit: &Shareholders,
        actor: &Actor,
        id: Uuid,
        reason: &str,
    ) -> Result<NamedMark, UseCaseError> {
        UnmarkShareholderBillMarkUseCase::new(kit.kit.repositories.clone(), kit.kit.ports.clone())
            .handle(
                actor,
                UnmarkShareholderBillMarkRequest {
                    id,
                    reason: reason.to_string(),
                },
            )
            .await
            .map(|response| response.data)
    }

    fn marked(kit: &Shareholders) -> ShareholderBillMark {
        let bill = kit.paid_bill(1_000);
        kit.mark(&bill, kit.marco)
    }

    #[tokio::test]
    async fn unmarks_with_a_reason_and_keeps_the_history() {
        let kit = Shareholders::new();
        let mark = marked(&kit);

        let named = unmark(&kit, &kit.marker(), mark.id(), " Conta era da empresa ")
            .await
            .unwrap();

        assert!(!named.mark.is_live());
        assert_eq!(
            named
                .mark
                .unmarking()
                .map(|unmarking| unmarking.reason.as_str()),
            Some("Conta era da empresa")
        );
        assert_eq!(kit.kit.store.state().shareholder_marks.len(), 1);
        let action = &kit.kit.store.actions()[0];
        assert_eq!(action.action, "finance.shareholder_bill_mark.unmark");
        assert_eq!(
            action.personal_fields,
            ["/partner_id", "/description", "/unmark_reason"]
        );
        assert_eq!(
            action.before.as_ref().unwrap()["unmark_reason"],
            json!(null)
        );
        assert_eq!(
            action.after.as_ref().unwrap()["unmark_reason"],
            json!("Conta era da empresa")
        );
        assert_eq!(action.subject_ids, [kit.marco]);
        assert_eq!(
            action.read_permission.as_deref(),
            Some("shareholder_account:read")
        );
    }

    #[tokio::test]
    async fn a_live_mark_is_unmarked_even_when_its_title_was_removed() {
        let kit = Shareholders::new();
        let mut bill = kit.paid_bill(1_000);
        let mark = kit.mark(&bill, kit.marco);
        bill.remove();
        kit.kit.store_title(&bill);

        let named = unmark(&kit, &kit.kit.owner(), mark.id(), "Conta removida")
            .await
            .unwrap();

        assert!(!named.mark.is_live());
        assert_eq!(
            kit.kit.store.actions()[0].after.as_ref().unwrap()["description"],
            json!("Conta do sócio")
        );
    }

    #[tokio::test]
    async fn needs_a_reason() {
        let kit = Shareholders::new();
        let mark = marked(&kit);

        assert!(matches!(
            unmark(&kit, &kit.marker(), mark.id(), "  ").await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        ));
        assert!(kit.kit.store.state().shareholder_marks[0].is_live());
    }

    #[tokio::test]
    async fn an_unmarked_or_unknown_mark_is_not_found() {
        let kit = Shareholders::new();
        let mark = marked(&kit);
        unmark(&kit, &kit.marker(), mark.id(), "Engano")
            .await
            .unwrap();

        for id in [mark.id(), Uuid::now_v7()] {
            assert!(matches!(
                unmark(&kit, &kit.marker(), id, "De novo").await,
                Err(UseCaseError::NotFound("shareholder_bill_mark"))
            ));
        }
    }

    #[tokio::test]
    async fn another_companys_mark_is_not_found() {
        let kit = Shareholders::new();
        let foreign =
            ShareholderBillMark::new(Uuid::now_v7(), Uuid::now_v7(), kit.marco, kit.clerk);
        kit.kit
            .store
            .seed(|state| state.shareholder_marks.push(foreign.clone()));

        assert!(matches!(
            unmark(&kit, &kit.kit.owner(), foreign.id(), "Engano").await,
            Err(UseCaseError::NotFound("shareholder_bill_mark"))
        ));
    }

    #[tokio::test]
    async fn needs_the_same_permissions_as_marking() {
        let kit = Shareholders::new();
        let mark = marked(&kit);

        assert!(matches!(
            unmark(
                &kit,
                &kit.kit.member(&["shareholder_account:read", "title:read"]),
                mark.id(),
                "Engano"
            )
            .await,
            Err(UseCaseError::Forbidden("shareholder_account:post"))
        ));
        assert!(kit.kit.store.state().shareholder_marks[0].is_live());
    }
}
