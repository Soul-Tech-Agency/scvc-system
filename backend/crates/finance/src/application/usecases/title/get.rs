use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TitleView, label_ids};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};

pub struct GetTitleRequest {
    pub id: Uuid,
}

pub struct GetTitleResponse {
    pub data: TitleView,
    pub labels: Labels,
}

pub struct GetTitleUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetTitleUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTitleRequest,
    ) -> Result<GetTitleResponse, UseCaseError> {
        actor.require("title:read")?;

        let title = self
            .repositories
            .titles
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let settlements = self
            .repositories
            .settlements
            .of_title(actor.company_id(), title.id())
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&title), &settlements),
        )
        .await?;

        Ok(GetTitleResponse {
            data: TitleView { title, settlements },
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    pub fn title(kit: &Kit) -> Title {
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: kit.supplier,
            description: "Energia",
            category_id: kit.expense().id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store.seed(|state| state.titles.push(title.clone()));
        title
    }

    #[tokio::test]
    async fn gets_a_title_with_its_names() {
        let kit = Kit::new();
        let title = title(&kit);

        let response = GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["title:read"]),
                GetTitleRequest { id: title.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data.title, title);
        assert!(response.data.settlements.is_empty());
        assert_eq!(
            response
                .labels
                .category(title.category_id())
                .map(|category| category.name()),
            Some("Energia")
        );
    }

    #[tokio::test]
    async fn another_company_is_not_found_and_reading_needs_permission() {
        let kit = Kit::new();
        let other = title(&Kit::new());
        let usecase = GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), GetTitleRequest { id: other.id() })
                .await,
            Err(UseCaseError::NotFound("title"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetTitleRequest { id: other.id() })
                .await,
            Err(UseCaseError::Forbidden("title:read"))
        ));
    }
}
