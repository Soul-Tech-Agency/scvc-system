use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, category_json, hides_payroll};
use crate::application::repositories::traits::settlement_repository::ForgivenPayables;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Repositories, brl, conflict};
use crate::enterprise::entities::category::Category;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryUpdateWarning {
    pub code: &'static str,
    pub count: i64,
    pub amount: i64,
    pub message: String,
}

fn made_payroll_warning(forgiven: ForgivenPayables) -> CategoryUpdateWarning {
    let accounts = if forgiven.count == 1 {
        "1 conta".to_string()
    } else {
        format!("{} contas", forgiven.count)
    };
    CategoryUpdateWarning {
        code: "forgiven_category_made_payroll",
        count: forgiven.count,
        amount: forgiven.amount,
        message: format!(
            "Esta categoria tem {accounts} com {} perdoados pelo credor, e contas de folha de pagamento não podem ser perdoadas. A mudança é permitida, e o valor perdoado continua registrado.",
            brl(forgiven.amount)
        ),
    }
}

pub struct UpdateCategoryRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub is_payroll: Option<bool>,
}

pub struct UpdateCategoryResponse {
    pub data: Category,
    pub warnings: Vec<CategoryUpdateWarning>,
}

pub struct UpdateCategoryUseCase {
    repositories: Repositories,
}

impl UpdateCategoryUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCategoryRequest,
    ) -> Result<UpdateCategoryResponse, UseCaseError> {
        actor.require("category:update")?;

        let stored = self
            .repositories
            .categories
            .find(actor.company_id(), request.id)
            .await?
            .filter(|category| !category.is_payroll() || !hides_payroll(actor))
            .ok_or(UseCaseError::NotFound("category"))?;
        let mut category = stored.clone();
        if let Some(name) = &request.name {
            category.rename(name)?;
        }
        if let Some(is_payroll) = request.is_payroll {
            if is_payroll != stored.is_payroll() {
                actor.require_owner()?;
            }
            category.mark_payroll(is_payroll)?;
        }
        if category == stored {
            return Ok(UpdateCategoryResponse {
                data: stored,
                warnings: Vec::new(),
            });
        }
        if self
            .repositories
            .categories
            .name_taken(actor.company_id(), category.name(), Some(category.id()))
            .await?
        {
            return Err(conflict("category_name_in_use", NAME_IN_USE));
        }

        let action =
            ActionPerformed::new(actor, "finance.category.update", "category", category.id())
                .before(category_json(&stored))
                .after(category_json(&category))
                .personal_fields(["/name"]);
        let mut changes = Changes::audited(action);
        changes.categories.push(Stored::Changed(category.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        let mut warnings = Vec::new();
        if category.is_payroll() && !stored.is_payroll() {
            let forgiven = self
                .repositories
                .settlements
                .forgiven_payables(actor.company_id(), category.id())
                .await?;
            if forgiven.count > 0 {
                warnings.push(made_payroll_warning(forgiven));
            }
        }
        Ok(UpdateCategoryResponse {
            data: category,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};

    #[tokio::test]
    async fn renames_even_a_system_category() {
        let kit = Kit::new();
        let freight = kit.category("Frete");

        let renamed = UpdateCategoryUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["category:update"]),
                UpdateCategoryRequest {
                    id: freight.id(),
                    name: Some("Fretes".to_string()),
                    is_payroll: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(renamed.name(), "Fretes");
        assert!(renamed.system_key().is_some());
    }

    #[tokio::test]
    async fn rejects_a_name_in_use() {
        let kit = Kit::new();
        let energy = kit.expense();

        assert!(matches!(
            UpdateCategoryUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.owner(),
                    UpdateCategoryRequest {
                        id: energy.id(),
                        name: Some("Impostos".to_string()),
                        is_payroll: None,
                    }
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "category_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn requires_category_update() {
        let kit = Kit::new();

        assert!(matches!(
            UpdateCategoryUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["category:read"]),
                    UpdateCategoryRequest {
                        id: Uuid::now_v7(),
                        name: None,
                        is_payroll: None,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("category:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_name_before_and_after() {
        let kit = Kit::new();
        let energy = kit.expense();

        UpdateCategoryUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                UpdateCategoryRequest {
                    id: energy.id(),
                    name: Some("Eletricidade".to_string()),
                    is_payroll: None,
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_typed_text_is_personal(action, &["Energia", "Eletricidade"]);
        assert!(action.subject_ids.is_empty());
    }

    mod forgiven {
        use super::*;
        use crate::application::usecases::not_charged::origin_guard::testing::not_charge;
        use crate::enterprise::entities::title::Title;
        use crate::enterprise::value_objects::title_kind::TitleKind;

        async fn forgiven_payable(kit: &Kit, amount: i64, forgiven: i64) -> Title {
            let title = kit.manual_title(TitleKind::Payable, "2026-12-31", amount);
            not_charge(kit, &title, forgiven).await
        }

        async fn toggle(
            kit: &Kit,
            category: &Category,
            is_payroll: bool,
        ) -> UpdateCategoryResponse {
            UpdateCategoryUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.owner(),
                    UpdateCategoryRequest {
                        id: category.id(),
                        name: None,
                        is_payroll: Some(is_payroll),
                    },
                )
                .await
                .unwrap()
        }

        #[test]
        fn amounts_are_written_as_reais_in_pt_br() {
            assert_eq!(brl(0), "R$ 0,00");
            assert_eq!(brl(5), "R$ 0,05");
            assert_eq!(brl(124_000), "R$ 1.240,00");
            assert_eq!(brl(123_456_789), "R$ 1.234.567,89");
        }

        #[tokio::test]
        async fn turning_payroll_on_with_forgiven_payables_warns_with_count_and_sum() {
            let kit = Kit::new();
            forgiven_payable(&kit, 200_000, 124_000).await;
            forgiven_payable(&kit, 1_000, 500).await;
            kit.manual_title(TitleKind::Payable, "2026-12-31", 9_000);

            let response = toggle(&kit, &kit.expense(), true).await;

            assert!(response.data.is_payroll());
            assert_eq!(
                response.warnings,
                vec![CategoryUpdateWarning {
                    code: "forgiven_category_made_payroll",
                    count: 2,
                    amount: 124_500,
                    message: "Esta categoria tem 2 contas com R$ 1.245,00 perdoados pelo credor, e contas de folha de pagamento não podem ser perdoadas. A mudança é permitida, e o valor perdoado continua registrado.".to_string(),
                }]
            );
        }

        #[tokio::test]
        async fn one_forgiven_payable_is_written_in_the_singular() {
            let kit = Kit::new();
            forgiven_payable(&kit, 200_000, 124_000).await;

            let response = toggle(&kit, &kit.expense(), true).await;

            assert_eq!(
                response.warnings[0].message,
                "Esta categoria tem 1 conta com R$ 1.240,00 perdoados pelo credor, e contas de folha de pagamento não podem ser perdoadas. A mudança é permitida, e o valor perdoado continua registrado."
            );
        }

        #[tokio::test]
        async fn turning_payroll_off_a_rename_or_no_forgiveness_gives_no_warning() {
            let kit = Kit::new();
            let none = toggle(&kit, &kit.category("Combustível"), true).await;
            forgiven_payable(&kit, 1_000, 500).await;
            let on = toggle(&kit, &kit.expense(), true).await;
            assert_eq!(on.warnings.len(), 1);

            let off = toggle(&kit, &kit.expense(), false).await;
            let renamed = UpdateCategoryUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.owner(),
                    UpdateCategoryRequest {
                        id: kit.expense().id(),
                        name: Some("Energia elétrica".to_string()),
                        is_payroll: None,
                    },
                )
                .await
                .unwrap();

            for response in [none, off, renamed] {
                assert!(response.warnings.is_empty());
            }
        }

        #[tokio::test]
        async fn a_fully_reversed_forgiveness_gives_no_warning_when_turning_payroll_on() {
            use crate::application::usecases::not_charged::reverse::{
                ReverseOffsetRequest, ReverseOffsetUseCase,
            };

            let kit = Kit::new();
            let title = forgiven_payable(&kit, 1_000, 500).await;
            let offset_id = kit.store.state().offsets[0].id();
            ReverseOffsetUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    ReverseOffsetRequest {
                        id: offset_id,
                        reason: "Lançado por engano.".to_string(),
                        version: title.version(),
                    },
                )
                .await
                .unwrap();

            let response = toggle(&kit, &kit.expense(), true).await;

            assert!(response.data.is_payroll());
            assert!(response.warnings.is_empty());
        }

        #[tokio::test]
        async fn a_member_with_category_update_cannot_turn_payroll_on_and_nothing_is_counted() {
            let kit = Kit::new();
            forgiven_payable(&kit, 1_000, 500).await;

            let result = UpdateCategoryUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["category:update"]),
                    UpdateCategoryRequest {
                        id: kit.expense().id(),
                        name: None,
                        is_payroll: Some(true),
                    },
                )
                .await;

            assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
            assert!(!kit.expense().is_payroll());
        }

        #[tokio::test]
        async fn a_not_charged_receivable_is_never_counted() {
            use crate::application::repositories::traits::settlement_repository::SettlementRepository;

            let kit = Kit::new();
            let receivable = kit.manual_title(TitleKind::Receivable, "2026-12-31", 1_000);
            not_charge(&kit, &receivable, 1_000).await;

            let found = kit
                .store
                .forgiven_payables(kit.company_id, kit.income().id())
                .await
                .unwrap();

            assert_eq!(found, ForgivenPayables::default());
        }
    }
}
