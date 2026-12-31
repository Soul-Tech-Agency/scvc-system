use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{InstallmentInput, TitleView, capped_installments, drafts, label_ids, title_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::purchase_request_expense::{
    has_expense_refusal, refuse_payroll, require_bought, title_changed,
};
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, load_labels, record_removed, require_partner,
    require_planting,
};
use crate::enterprise::entities::title::{Title, TitleDraft};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct RegisterTitleRequest {
    pub kind: String,
    pub partner_id: Option<Uuid>,
    pub description: String,
    pub category_id: Uuid,
    pub installments: Vec<InstallmentInput>,
    pub planting_id: Option<Uuid>,
    pub retry: Option<RequestKey>,
    pub purchase_request_id: Option<Uuid>,
    pub purchase_request_version: Option<i64>,
}

pub struct RegisterTitleResponse {
    pub data: TitleView,
    pub labels: Labels,
    /// The title an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterTitleUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterTitleUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTitleRequest,
    ) -> Result<RegisterTitleResponse, UseCaseError> {
        actor.require("title:create")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let title = self
                    .repositories
                    .titles
                    .find(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                self.respond(actor, title, true).await
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterTitleRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterTitleResponse, UseCaseError> {
        capped_installments(&request.installments)?;

        let kind = request.kind.parse::<TitleKind>()?;
        let mut title = Title::new(TitleDraft {
            company_id: actor.company_id(),
            kind,
            partner_id: request.partner_id,
            description: &request.description,
            category_id: request.category_id,
            origin: TitleOrigin::Manual,
            installments: drafts(&request.installments),
        })?;
        title.plant(request.planting_id)?;
        title.name_purchase_request(request.purchase_request_id)?;
        if let Some(partner_id) = request.partner_id {
            require_partner(&self.ports, actor.company_id(), partner_id).await?;
        }
        let category = self
            .repositories
            .categories
            .find(actor.company_id(), request.category_id)
            .await?
            .ok_or(UseCaseError::NotFound("category"))?;
        kind.check_category(category.kind())?;
        refuse_payroll(
            "purchase_request_id",
            request.purchase_request_id,
            &category,
        )?;
        require_planting(&self.ports, actor.company_id(), request.planting_id).await?;
        let purchase_request = require_bought(
            &self.ports,
            actor.company_id(),
            request.purchase_request_id,
            request.purchase_request_version,
        )
        .await?;

        let action = ActionPerformed::new(actor, "finance.title.register", "title", title.id())
            .after(title_json(&title))
            .personal_fields(["/description"])
            .subject_ids(title.partner_id());
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), title.id()));
        changes.titles.push(Stored::New(title.clone()));
        changes.events.extend(title_changed(actor, &title, true));
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(|error| has_expense_refusal(purchase_request.as_ref(), error.into()))?;

        self.respond(actor, title, false).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        title: Title,
        replayed: bool,
    ) -> Result<RegisterTitleResponse, UseCaseError> {
        let hides_settlements = replayed && !actor.has("title:read");
        let title = if hides_settlements {
            title.without_settlements()
        } else {
            title
        };
        let mut ids = label_ids(std::iter::once(&title), &[]);
        if hides_settlements {
            ids.not_charged_amounts.clear();
        }
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;
        Ok(RegisterTitleResponse {
            data: TitleView {
                title,
                settlements: Vec::new(),
            },
            labels,
            replayed,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, personal_values};

    fn request(kind: &str, partner_id: Uuid, category_id: Uuid) -> RegisterTitleRequest {
        RegisterTitleRequest {
            kind: kind.to_string(),
            partner_id: Some(partner_id),
            description: "Energia de março".to_string(),
            category_id,
            installments: vec![
                InstallmentInput {
                    due_on: date("2026-05-10"),
                    amount: 30_000,
                },
                InstallmentInput {
                    due_on: date("2026-04-10"),
                    amount: 20_000,
                },
            ],
            planting_id: None,
            retry: None,
            purchase_request_id: None,
            purchase_request_version: None,
        }
    }

    fn keyed(kit: &Kit, key: Uuid, body: char) -> RegisterTitleRequest {
        RegisterTitleRequest {
            retry: Some(RequestKey {
                key,
                request_hash: body.to_string().repeat(64),
            }),
            ..request("payable", kit.supplier, kit.expense().id())
        }
    }

    fn code(result: Result<RegisterTitleResponse, UseCaseError>) -> &'static str {
        match result.err().unwrap() {
            UseCaseError::Domain(DomainError::Rule { code, .. }) => code,
            other => panic!("expected a rule: {other:?}"),
        }
    }

    #[tokio::test]
    async fn the_same_key_answers_the_first_title_with_one_audit() {
        let kit = Kit::new();
        let usecase = RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let (owner, key) = (kit.owner(), Uuid::now_v7());

        let first = usecase.handle(&owner, keyed(&kit, key, 'a')).await.unwrap();
        let again = usecase.handle(&owner, keyed(&kit, key, 'a')).await.unwrap();

        assert!(!first.replayed && again.replayed);
        assert_eq!(first.data.title.id(), again.data.title.id());
        assert_eq!(kit.store.live_titles().len(), 1);
        assert_eq!(kit.store.action_names(), ["finance.title.register"]);
    }

    #[tokio::test]
    async fn the_same_key_with_another_body_is_refused() {
        let kit = Kit::new();
        let usecase = RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let (owner, key) = (kit.owner(), Uuid::now_v7());
        usecase.handle(&owner, keyed(&kit, key, 'a')).await.unwrap();

        let refused = usecase.handle(&owner, keyed(&kit, key, 'b')).await;

        assert_eq!(code(refused), "idempotency_key_reused");
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn a_claimed_key_is_a_conflict_that_saves_nothing() {
        let kit = Kit::new();
        let usecase = RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let (owner, key) = (kit.owner(), Uuid::now_v7());
        let request = keyed(&kit, key, 'a');
        let attempt = Attempt::new(&owner, request.retry.clone().unwrap()).unwrap();
        usecase.handle(&owner, keyed(&kit, key, 'a')).await.unwrap();

        let error = usecase
            .save(&owner, &request, Some(&attempt))
            .await
            .err()
            .unwrap();

        assert!(matches!(
            error,
            UseCaseError::Repository(shared_kernel::RepositoryError::Conflict(name))
                if name == shared_kernel::idempotency::CLAIMED
        ));
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn registers_a_manual_payable_with_its_installments() {
        let kit = Kit::new();

        let response = RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["title:create"]),
                request("payable", kit.supplier, kit.expense().id()),
            )
            .await
            .unwrap();

        let title = &response.data.title;
        assert_eq!(title.amount(), 50_000);
        assert_eq!(title.installments()[0].due_on(), date("2026-04-10"));
        assert_eq!(response.labels.partner(kit.supplier), Some("Posto Estrada"));
        assert_eq!(kit.store.action_names(), ["finance.title.register"]);
    }

    #[tokio::test]
    async fn a_receivable_needs_an_income_category() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    request("receivable", kit.buyer, kit.expense().id())
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "category_kind_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_partner_and_the_category_belong_to_the_company() {
        let kit = Kit::new();
        let usecase = RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    request("payable", Uuid::now_v7(), kit.expense().id())
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    request("payable", kit.supplier, Kit::new().expense().id())
                )
                .await,
            Err(UseCaseError::NotFound("category"))
        ));
    }

    #[tokio::test]
    async fn a_manual_payable_is_saved_without_a_payee() {
        let kit = Kit::new();

        let response = RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterTitleRequest {
                    partner_id: None,
                    ..request("payable", kit.supplier, kit.expense().id())
                },
            )
            .await
            .unwrap();

        let title = &response.data.title;
        assert_eq!(title.partner_id(), None);
        assert_eq!(title.amount(), 50_000);
        assert_eq!(kit.store.live_titles().len(), 1);
        assert_eq!(kit.store.live_titles()[0].partner_id(), None);
    }

    #[tokio::test]
    async fn a_receivable_without_a_partner_is_refused() {
        let kit = Kit::new();

        let error = RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterTitleRequest {
                    partner_id: None,
                    ..request("receivable", kit.buyer, kit.income().id())
                },
            )
            .await
            .err()
            .unwrap();

        assert!(matches!(
            error,
            UseCaseError::Domain(DomainError::Invalid {
                field: "partner_id",
                ..
            })
        ));
        assert!(kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn the_audit_of_a_payee_less_title_records_the_partner_as_null_and_no_subject() {
        let kit = Kit::new();

        RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterTitleRequest {
                    partner_id: None,
                    ..request("payable", kit.supplier, kit.expense().id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(
            action.after.as_ref().unwrap()["partner_id"],
            serde_json::Value::Null
        );
        assert!(action.subject_ids.is_empty());
        assert_eq!(action.personal_fields, ["/description"]);
    }

    #[tokio::test]
    async fn requires_title_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["title:read"]),
                    request("payable", kit.supplier, Uuid::now_v7())
                )
                .await,
            Err(UseCaseError::Forbidden("title:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_description_as_personal_and_names_the_partner() {
        let kit = Kit::new();

        RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                request("payable", kit.supplier, kit.expense().id()),
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.personal_fields, ["/description"]);
        assert_eq!(personal_values(action), ["Energia de março"]);
        assert_eq!(action.subject_ids, [kit.supplier]);
    }

    #[tokio::test]
    async fn a_manual_payable_names_a_planting_shown_with_its_harvest() {
        let kit = Kit::new();
        let planting = kit.planting("Talhão A", false);

        let response = RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterTitleRequest {
                    planting_id: Some(planting),
                    ..request("payable", kit.supplier, kit.expense().id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.title.planting_id(), Some(planting));
        assert_eq!(
            response.labels.planting(planting).as_deref(),
            Some("Talhão A · Soja 2025/26")
        );
        assert_eq!(
            kit.store.actions()[0].after.as_ref().unwrap()["planting_id"],
            serde_json::json!(planting)
        );
    }

    #[tokio::test]
    async fn only_a_manual_payable_takes_a_planting() {
        let kit = Kit::new();
        let planting = kit.planting("Talhão A", false);

        let error = RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterTitleRequest {
                    planting_id: Some(planting),
                    ..request("receivable", kit.buyer, kit.income().id())
                },
            )
            .await
            .err()
            .unwrap();

        assert!(matches!(
            error,
            UseCaseError::Domain(DomainError::Invalid { field: "planting_id", ref message })
                if message == "Só contas a pagar e saídas lançadas à mão podem ser de um talhão."
        ));
        assert!(kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn an_unknown_removed_or_foreign_planting_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let usecase = RegisterTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for planting in [
            Uuid::now_v7(),
            kit.planting("Talhão B", true),
            other.planting("Talhão C", false),
        ] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        RegisterTitleRequest {
                            planting_id: Some(planting),
                            ..request("payable", kit.supplier, kit.expense().id())
                        },
                    )
                    .await,
                Err(UseCaseError::NotFound("planting"))
            ));
        }
        assert!(kit.store.live_titles().is_empty());
    }
}
