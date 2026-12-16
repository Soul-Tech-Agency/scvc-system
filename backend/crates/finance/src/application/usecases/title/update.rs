use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    InstallmentInput, TitleView, capped_installments, check_version, drafts, label_ids, title_json,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{
    Labels, Ports, Repositories, invalid, load_labels, require_partner, require_planting,
};
use crate::enterprise::entities::title::{InstallmentDraft, Title};
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct UpdateTitleRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub description: Option<String>,
    pub category_id: Option<Uuid>,
    pub installments: Option<Vec<InstallmentInput>>,
    pub planting_id: Option<Option<Uuid>>,
    pub partner_id: Option<Option<Uuid>>,
}

fn changes_installments(title: &Title, drafts: &[InstallmentDraft]) -> bool {
    let mut wanted: Vec<_> = drafts
        .iter()
        .map(|draft| (draft.due_on, draft.amount))
        .collect();
    wanted.sort();
    let current: Vec<_> = title
        .installments()
        .iter()
        .map(|installment| (installment.due_on(), installment.amount()))
        .collect();
    wanted != current
}

pub struct UpdateTitleResponse {
    pub data: TitleView,
    pub labels: Labels,
}

pub struct UpdateTitleUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateTitleUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateTitleRequest,
    ) -> Result<UpdateTitleResponse, UseCaseError> {
        actor.require("title:update")?;
        capped_installments(request.installments.as_deref().unwrap_or_default())?;

        let stored = self
            .repositories
            .titles
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        check_version(&stored, request.version)?;
        let mut title = stored.clone();
        if let Some(description) = &request.description {
            title.describe(description)?;
        }
        if let Some(partner_id) = request.partner_id
            && partner_id != title.partner_id()
        {
            title.set_payee(partner_id)?;
            if let Some(partner_id) = partner_id {
                require_partner(&self.ports, actor.company_id(), partner_id).await?;
            }
        }
        if let Some(category_id) = request.category_id
            && category_id != title.category_id()
        {
            title.check_category_change()?;
            let category = self
                .repositories
                .categories
                .find(actor.company_id(), category_id)
                .await?
                .ok_or(UseCaseError::NotFound("category"))?;
            title.kind().check_category(category.kind())?;
            title.categorize(category.id());
        }
        if let Some(planting_id) = request.planting_id
            && planting_id != title.planting_id()
        {
            title.plant(planting_id)?;
            require_planting(&self.ports, actor.company_id(), planting_id).await?;
        }
        if let Some(installments) = &request.installments {
            let drafts = drafts(installments);
            if matches!(title.origin(), TitleOrigin::Brokerage(_))
                && changes_installments(&title, &drafts)
            {
                return Err(invalid(
                    "installments",
                    "A data desta conta vem do contrato. Mude a data de pagamento do corretor no contrato.",
                ));
            }
            let replaced = title.replace_installments(drafts);
            crate::application::usecases::not_charged::origin_guard::checked(
                &self.repositories,
                actor.company_id(),
                &[title.id()],
                replaced,
            )
            .await?;
        }

        if title != stored {
            let mut subjects: Vec<Uuid> = stored
                .partner_id()
                .into_iter()
                .chain(title.partner_id())
                .collect();
            subjects.dedup();
            let action = ActionPerformed::new(actor, "finance.title.update", "title", title.id())
                .before(title_json(&stored))
                .after(title_json(&title))
                .personal_fields(["/description"])
                .subject_ids(subjects);
            let mut changes = Changes::audited(action);
            changes.titles.push(Stored::Changed(title.clone()));
            self.repositories.unit_of_work.commit(changes).await?;
        }

        let title = self
            .repositories
            .titles
            .find(actor.company_id(), title.id())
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
            if actor.has("title:read") {
                super::with_not_charged_history(
                    label_ids(std::iter::once(&title), &settlements),
                    &title,
                )
            } else {
                label_ids(std::iter::once(&title), &settlements)
            },
        )
        .await?;
        Ok(UpdateTitleResponse {
            data: TitleView { title, settlements },
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{DomainError, RepositoryError};

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date};
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn request(id: Uuid) -> UpdateTitleRequest {
        UpdateTitleRequest {
            id,
            version: None,
            description: None,
            category_id: None,
            installments: None,
            planting_id: None,
            partner_id: None,
        }
    }

    fn split(first: i64, second: i64) -> Vec<InstallmentInput> {
        vec![
            InstallmentInput {
                due_on: date("2026-04-10"),
                amount: first,
            },
            InstallmentInput {
                due_on: date("2026-05-10"),
                amount: second,
            },
        ]
    }

    #[tokio::test]
    async fn changes_the_description_the_category_and_the_installments() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let taxes = kit.category("Impostos");

        let updated = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["title:update"]),
                UpdateTitleRequest {
                    version: Some(0),
                    description: Some("ICMS de março".to_string()),
                    category_id: Some(taxes.id()),
                    installments: Some(split(600, 600)),
                    ..request(title.id())
                },
            )
            .await
            .unwrap()
            .data
            .title;

        assert_eq!(updated.description(), "ICMS de março");
        assert_eq!(updated.category_id(), taxes.id());
        assert_eq!(updated.amount(), 1_200);
        assert_eq!(updated.version(), 1);
    }

    #[tokio::test]
    async fn the_payee_of_a_manual_payable_is_set_later_and_cleared_while_unsettled() {
        let kit = Kit::new();
        let title = kit.payee_less_title("2026-04-10", 1_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let owner = kit.owner();

        let set = usecase
            .handle(
                &owner,
                UpdateTitleRequest {
                    partner_id: Some(Some(kit.supplier)),
                    ..request(title.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(set.data.title.partner_id(), Some(kit.supplier));
        assert_eq!(set.labels.partner(kit.supplier), Some("Posto Estrada"));

        let cleared = usecase
            .handle(
                &owner,
                UpdateTitleRequest {
                    partner_id: Some(None),
                    ..request(title.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(cleared.data.title.partner_id(), None);
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(
            action.after.as_ref().unwrap()["partner_id"],
            serde_json::Value::Null
        );
        assert_eq!(action.subject_ids, [kit.supplier]);

        assert!(matches!(
            usecase
                .handle(
                    &owner,
                    UpdateTitleRequest {
                        partner_id: Some(Some(Uuid::now_v7())),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn changing_the_payee_audits_the_old_and_the_new_partner_and_is_refused_after_a_settlement()
     {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.payee_less_title("2026-04-10", 1_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let owner = kit.owner();
        let to = |partner| UpdateTitleRequest {
            partner_id: Some(partner),
            ..request(title.id())
        };

        usecase
            .handle(&owner, to(Some(kit.supplier)))
            .await
            .unwrap();
        assert_eq!(
            kit.store.actions().pop().unwrap().subject_ids,
            [kit.supplier]
        );
        usecase
            .handle(&owner, to(Some(kit.producer)))
            .await
            .unwrap();
        assert_eq!(
            kit.store.actions().pop().unwrap().subject_ids,
            [kit.supplier, kit.producer]
        );
        usecase.handle(&owner, to(None)).await.unwrap();
        assert_eq!(
            kit.store.actions().pop().unwrap().subject_ids,
            [kit.producer]
        );

        // set again from none, then settle: a change is refused, set-from-none was allowed
        usecase
            .handle(&owner, to(Some(kit.supplier)))
            .await
            .unwrap();
        crate::application::usecases::settlement::register::RegisterSettlementUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
        )
        .handle(
            &owner,
            crate::application::usecases::settlement::register::RegisterSettlementRequest {
                title_id: title.id(),
                version: None,
                installment_number: 1,
                account_id: account.id(),
                amount: 400,
                interest: 0,
                discount: 0,
                settled_on: date("2026-04-12"),
            },
        )
        .await
        .unwrap();
        assert!(matches!(
            usecase.handle(&owner, to(Some(kit.producer))).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "partner_id",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_payee_cannot_be_cleared_once_the_title_has_settlements() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        crate::application::usecases::settlement::register::RegisterSettlementUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
        )
        .handle(
            &kit.owner(),
            crate::application::usecases::settlement::register::RegisterSettlementRequest {
                title_id: title.id(),
                version: None,
                installment_number: 1,
                account_id: account.id(),
                amount: 400,
                interest: 0,
                discount: 0,
                settled_on: date("2026-04-12"),
            },
        )
        .await
        .unwrap();

        assert!(matches!(
            UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        partner_id: Some(None),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "partner_id",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_a_manual_payable_can_change_its_payee() {
        let kit = Kit::new();
        let receivable = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for partner_id in [None, Some(kit.supplier)] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateTitleRequest {
                            partner_id: Some(partner_id),
                            ..request(receivable.id())
                        }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "partner_id",
                    ..
                }))
            ));
        }

        let generated = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.producer),
            description: "Compra de Soja",
            category_id: kit.category("Compra de grão").id(),
            origin: TitleOrigin::Purchase(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store_title(&generated);
        for partner_id in [None, Some(kit.supplier)] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateTitleRequest {
                            partner_id: Some(partner_id),
                            ..request(generated.id())
                        }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "partner_id",
                    ..
                }))
            ));
        }
    }

    #[tokio::test]
    async fn a_generated_title_keeps_its_total() {
        let kit = Kit::new();
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.producer),
            description: "Compra de Soja",
            category_id: kit.category("Compra de grão").id(),
            origin: TitleOrigin::Purchase(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store_title(&title);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        installments: Some(split(500, 400)),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_total_fixed",
                ..
            }))
        ));
        assert!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        installments: Some(split(500, 500)),
                        ..request(title.id())
                    }
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_stale_version_conflicts_and_a_settled_title_keeps_its_installments() {
        let kit = Kit::new();
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        version: Some(7),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        title.settle(1, 100).unwrap();
        kit.store_title(&title);
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        installments: Some(split(500, 500)),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_new_category_must_match_the_kind_and_updating_needs_permission() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        category_id: Some(kit.income().id()),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "category_kind_mismatch",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&["title:read"]), request(title.id()))
                .await,
            Err(UseCaseError::Forbidden("title:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_description_before_and_after_and_names_the_partner() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);

        UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateTitleRequest {
                    description: Some("ICMS de março".to_string()),
                    ..request(title.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_typed_text_is_personal(action, &["Conta manual", "ICMS de março"]);
        assert_eq!(action.subject_ids, [kit.supplier]);
    }

    #[tokio::test]
    async fn a_brokers_payable_keeps_its_installments() {
        let kit = Kit::new();
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.broker),
            description: "Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)",
            category_id: kit.expense().id(),
            origin: TitleOrigin::Brokerage(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-06-30"),
                amount: 5_000,
            }],
        })
        .unwrap();
        kit.store_title(&title);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let installments = |due_on: &str, amounts: &[i64]| {
            Some(
                amounts
                    .iter()
                    .map(|amount| InstallmentInput {
                        due_on: date(due_on),
                        amount: *amount,
                    })
                    .collect::<Vec<_>>(),
            )
        };

        let moved = usecase
            .handle(
                &kit.owner(),
                UpdateTitleRequest {
                    installments: installments("2026-08-01", &[5_000]),
                    ..request(title.id())
                },
            )
            .await;
        let split = usecase
            .handle(
                &kit.owner(),
                UpdateTitleRequest {
                    installments: installments("2026-06-30", &[2_500, 2_500]),
                    ..request(title.id())
                },
            )
            .await;
        let same = usecase
            .handle(
                &kit.owner(),
                UpdateTitleRequest {
                    installments: installments("2026-06-30", &[5_000]),
                    description: Some("Comissão do Vinicius".to_string()),
                    ..request(title.id())
                },
            )
            .await;

        for result in [moved, split] {
            match result {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "installments");
                    assert_eq!(
                        message,
                        "A data desta conta vem do contrato. Mude a data de pagamento do corretor no contrato."
                    );
                }
                other => panic!("expected invalid installments, got {:?}", other.err()),
            }
        }
        assert_eq!(
            same.unwrap().data.title.description(),
            "Comissão do Vinicius"
        );
        assert_eq!(
            kit.store.titles()[0].installments()[0].due_on(),
            date("2026-06-30")
        );
    }

    #[tokio::test]
    async fn a_manual_payable_sets_changes_and_clears_its_planting_even_when_settled() {
        let kit = Kit::new();
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        title.settle(1, 1_000).unwrap();
        kit.store_title(&title);
        let first = kit.planting("Talhão A", false);
        let second = kit.planting("Talhão B", false);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let plant = |planting_id| UpdateTitleRequest {
            planting_id: Some(planting_id),
            ..request(title.id())
        };

        let set = usecase
            .handle(&kit.owner(), plant(Some(first)))
            .await
            .unwrap();
        assert_eq!(set.data.title.planting_id(), Some(first));
        assert_eq!(
            set.labels.planting(first).as_deref(),
            Some("Talhão A · Soja 2025/26")
        );
        let changed = usecase
            .handle(&kit.owner(), plant(Some(second)))
            .await
            .unwrap();
        assert_eq!(changed.data.title.planting_id(), Some(second));
        let cleared = usecase.handle(&kit.owner(), plant(None)).await.unwrap();
        assert_eq!(cleared.data.title.planting_id(), None);

        let actions = kit.store.actions();
        assert_eq!(actions.len(), 3);
        assert_eq!(
            actions[2].before.as_ref().unwrap()["planting_id"],
            serde_json::json!(second)
        );
        assert_eq!(
            actions[2].after.as_ref().unwrap()["planting_id"],
            serde_json::Value::Null
        );
    }

    #[tokio::test]
    async fn a_receivable_or_a_generated_title_takes_no_planting_and_the_planting_must_exist() {
        let kit = Kit::new();
        let receivable = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
        let generated = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.supplier),
            description: "Compra",
            category_id: kit.expense().id(),
            origin: TitleOrigin::Purchase(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store_title(&generated);
        let payable = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let planting = kit.planting("Talhão A", false);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for id in [receivable.id(), generated.id()] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateTitleRequest {
                            planting_id: Some(Some(planting)),
                            ..request(id)
                        }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "planting_id",
                    ..
                }))
            ));
        }
        for missing in [Uuid::now_v7(), kit.planting("Talhão B", true)] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateTitleRequest {
                            planting_id: Some(Some(missing)),
                            ..request(payable.id())
                        }
                    )
                    .await,
                Err(UseCaseError::NotFound("planting"))
            ));
        }
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_removed_planting_already_named_keeps_its_name_and_other_changes_pass() {
        let kit = Kit::new();
        let planting = kit.planting("Talhão A", false);
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        title.plant(Some(planting)).unwrap();
        kit.store_title(&title);
        kit.plantings.set(
            kit.company_id,
            crate::application::ports::planting_directory::PlantingInfo {
                id: planting,
                field_name: "Talhão A".to_string(),
                harvest_id: kit.harvest.id,
                removed: true,
            },
        );

        let response = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateTitleRequest {
                    description: Some("Pulverização aérea".to_string()),
                    planting_id: Some(Some(planting)),
                    ..request(title.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.title.planting_id(), Some(planting));
        assert_eq!(
            response.labels.planting(planting).as_deref(),
            Some("Talhão A · Soja 2025/26")
        );
    }
}
