use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{InstallmentFields, plan};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::{CategoryRepository, TitleChange, TitleRepository};
use crate::application::usecases::{accepted, checked_category, snapshot};
use crate::enterprise::entities::{Title, TitleDraft};
use crate::enterprise::value_objects::{TitleKind, TitleOrigin};

pub(crate) struct RegisterTitleRequest {
    pub(crate) kind: String,
    pub(crate) partner_id: Uuid,
    pub(crate) description: String,
    pub(crate) category_id: Uuid,
    pub(crate) installments: Vec<InstallmentFields>,
}

pub(crate) struct RegisterTitleResponse {
    pub(crate) data: Title,
}

pub(crate) struct RegisterTitleUseCase {
    title_repository: Arc<dyn TitleRepository>,
    category_repository: Arc<dyn CategoryRepository>,
    partners: Arc<dyn PartnerDirectory>,
}

impl RegisterTitleUseCase {
    pub(crate) fn new(
        title_repository: Arc<dyn TitleRepository>,
        category_repository: Arc<dyn CategoryRepository>,
        partners: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            title_repository,
            category_repository,
            partners,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTitleRequest,
    ) -> Result<RegisterTitleResponse, UseCaseError> {
        actor.require("title:create")?;

        let kind = TitleKind::parse(&request.kind)?;
        let title = Title::new(
            actor.company_id(),
            TitleDraft {
                kind,
                partner_id: request.partner_id,
                description: request.description,
                category_id: request.category_id,
                origin: TitleOrigin::Manual,
                installments: plan(request.installments),
            },
            Utc::now(),
        )?;
        if !self
            .partners
            .exists(actor.company_id(), request.partner_id)
            .await?
        {
            return Err(UseCaseError::NotFound("partner"));
        }
        checked_category(
            self.category_repository.as_ref(),
            actor,
            request.category_id,
            kind.category_kind(),
        )
        .await?;

        let action = ActionPerformed::new(actor, "finance.title.register", "title", title.id())
            .after(snapshot::title(&title))
            .personal_fields(["/description"])
            .subject_ids([title.partner_id()]);
        accepted(
            self.title_repository
                .save(&TitleChange::Insert(title.clone()), &action)
                .await?,
        )?;

        Ok(RegisterTitleResponse { data: title })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{invalid_field, is_not_found, owner, rule_code};
    use crate::application::usecases::system_category;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::value_objects::SystemCategory;

    fn request(
        kind: &str,
        partner_id: Uuid,
        category_id: Uuid,
        installments: &[(&str, i64)],
    ) -> RegisterTitleRequest {
        RegisterTitleRequest {
            kind: kind.into(),
            partner_id,
            description: "Manutenção do secador".into(),
            category_id,
            installments: installments
                .iter()
                .map(|(d, a)| InstallmentFields {
                    due_on: date(d),
                    amount: *a,
                })
                .collect(),
        }
    }

    #[tokio::test]
    async fn registers_a_manual_title_with_its_installments() {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let partner = ports.add_partner(company_id);
        let freight = system_category(
            fake.as_ref(),
            &shared_kernel::Actor::system(None, company_id),
            SystemCategory::Freight,
        )
        .await
        .unwrap();
        let income = system_category(
            fake.as_ref(),
            &shared_kernel::Actor::system(None, company_id),
            SystemCategory::GrainSale,
        )
        .await
        .unwrap();
        let usecase = RegisterTitleUseCase::new(fake.clone(), fake.clone(), ports.clone());

        let title = usecase
            .handle(
                &owner(company_id),
                request(
                    "payable",
                    partner,
                    freight,
                    &[("2026-03-01", 200), ("2026-02-01", 100)],
                ),
            )
            .await
            .unwrap()
            .data;
        let mismatch = usecase
            .handle(
                &owner(company_id),
                request("payable", partner, income, &[("2026-03-01", 200)]),
            )
            .await;
        let partner_missing = usecase
            .handle(
                &owner(company_id),
                request("payable", Uuid::now_v7(), freight, &[("2026-03-01", 200)]),
            )
            .await;
        let empty = usecase
            .handle(
                &owner(company_id),
                request("payable", partner, freight, &[]),
            )
            .await;

        assert_eq!(title.amount(), 300);
        let action = fake
            .actions()
            .into_iter()
            .find(|a| a.action == "finance.title.register")
            .unwrap();
        assert_eq!(action.personal_fields, vec!["/description".to_string()]);
        assert_eq!(action.subject_ids, vec![partner]);
        assert!(fake.title(title.id()).is_some());
        assert_eq!(rule_code(&mismatch), Some("category_kind_mismatch"));
        assert!(is_not_found(&partner_missing));
        assert_eq!(invalid_field(&empty), Some("installments"));
    }
}
