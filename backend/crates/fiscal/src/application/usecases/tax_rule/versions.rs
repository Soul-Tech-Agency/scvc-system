use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::Value;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Page, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{today, version_conflict, version_json};
use crate::application::ports::tax_rule_history::{
    TaxRuleChange, TaxRuleHistory, UnwiredTaxRuleHistory,
};
use crate::application::repositories::traits::tax_rule_repository::{
    TaxRuleRepository, VersionChange,
};
use crate::enterprise::entities::tax_rule::{
    TaxRule, TaxRuleVersion, VersionData, check_valid_from,
};
use crate::enterprise::value_objects::cfop::Cfop;

const DATED_STAYS_DATED: &str =
    "Uma vigência com data não pode passar a valer desde sempre. Informe uma data.";

pub struct VersionInput {
    pub valid_from: Option<NaiveDate>,
    pub nature: String,
    pub cfop: String,
    pub taxes: Value,
    pub additional_info: Option<String>,
}

#[derive(Default)]
pub struct VersionPatch {
    pub valid_from: Option<Option<NaiveDate>>,
    pub nature: Option<String>,
    pub cfop: Option<String>,
    pub taxes: Option<Value>,
    pub additional_info: Option<Option<String>>,
}

pub struct ListVersionsRequest {
    pub rule_id: Uuid,
}

pub struct RegisterVersionRequest {
    pub rule_id: Uuid,
    pub version: VersionInput,
}

pub struct UpdateVersionRequest {
    pub rule_id: Uuid,
    pub version_id: Uuid,
    pub patch: VersionPatch,
}

pub struct RemoveVersionRequest {
    pub rule_id: Uuid,
    pub version_id: Uuid,
}

pub struct ListVersionsResponse {
    pub data: Vec<TaxRuleVersion>,
}

pub struct VersionResponse {
    pub data: TaxRuleVersion,
}

pub struct TaxRuleHistoryRequest {
    pub rule_id: Uuid,
    pub page: PageRequest,
}

pub struct TaxRuleHistoryResponse {
    pub data: Page<TaxRuleChange>,
}

struct Versions {
    tax_rule_repository: Arc<dyn TaxRuleRepository>,
    history: Arc<dyn TaxRuleHistory>,
}

fn version_action(
    actor: &Actor,
    name: &str,
    rule_id: Uuid,
    before: Option<&TaxRuleVersion>,
    after: Option<&TaxRuleVersion>,
) -> ActionPerformed {
    let action = ActionPerformed::new(actor, name, "tax_rule", rule_id);
    let action = match before {
        Some(before) => action.before(version_json(before)),
        None => action,
    };
    match after {
        Some(after) => action.after(version_json(after)),
        None => action,
    }
}

impl Versions {
    fn new(
        tax_rule_repository: Arc<dyn TaxRuleRepository>,
        history: Arc<dyn TaxRuleHistory>,
    ) -> Self {
        Self {
            tax_rule_repository,
            history,
        }
    }

    async fn rule(&self, actor: &Actor, rule_id: Uuid) -> Result<TaxRule, UseCaseError> {
        self.tax_rule_repository
            .find_by_id(actor.company_id(), rule_id, today())
            .await?
            .ok_or(UseCaseError::NotFound("tax_rule"))
    }

    async fn version(
        &self,
        actor: &Actor,
        rule_id: Uuid,
        version_id: Uuid,
    ) -> Result<TaxRuleVersion, UseCaseError> {
        self.rule(actor, rule_id).await?;
        self.tax_rule_repository
            .version(actor.company_id(), rule_id, version_id)
            .await?
            .ok_or(UseCaseError::NotFound("tax_rule_version"))
    }

    async fn list(
        &self,
        actor: &Actor,
        request: ListVersionsRequest,
    ) -> Result<ListVersionsResponse, UseCaseError> {
        actor.require("tax_rule:read")?;
        self.rule(actor, request.rule_id).await?;
        let data = self
            .tax_rule_repository
            .versions(actor.company_id(), request.rule_id)
            .await?;
        Ok(ListVersionsResponse { data })
    }

    async fn register(
        &self,
        actor: &Actor,
        request: RegisterVersionRequest,
    ) -> Result<VersionResponse, UseCaseError> {
        actor.require("tax_rule:create")?;
        let input = request.version;
        let valid_from = input.valid_from.ok_or_else(|| {
            UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "valid_from",
                message: "Informe a data em que a nova vigência começa.".to_string(),
            })
        })?;
        let valid_from = check_valid_from(Some(valid_from), today())?;
        let rule = self.rule(actor, request.rule_id).await?;
        let version = TaxRuleVersion::new(
            actor.company_id(),
            rule.id(),
            VersionData {
                valid_from,
                nature: input.nature,
                cfop: Cfop::new(&input.cfop)?,
                taxes: input.taxes,
                additional_info: input.additional_info,
            },
        )?;
        let action = version_action(
            actor,
            "fiscal.tax_rule.version_register",
            rule.id(),
            None,
            Some(&version),
        );
        self.tax_rule_repository
            .change_version(VersionChange::Register(&version), &action)
            .await
            .map_err(version_conflict)?;
        Ok(VersionResponse { data: version })
    }

    async fn update(
        &self,
        actor: &Actor,
        request: UpdateVersionRequest,
    ) -> Result<VersionResponse, UseCaseError> {
        actor.require("tax_rule:update")?;
        let mut version = self
            .version(actor, request.rule_id, request.version_id)
            .await?;
        let before = version.clone();
        let current = version.data();
        let patch = request.patch;
        let valid_from = match patch.valid_from {
            Some(None) if current.valid_from.is_some() => {
                return Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                    field: "valid_from",
                    message: DATED_STAYS_DATED.to_string(),
                }));
            }
            Some(valid_from) => check_valid_from(valid_from, today())?,
            None if current.valid_from.is_some() => check_valid_from(current.valid_from, today())?,
            None => None,
        };
        version.change(VersionData {
            valid_from,
            nature: patch.nature.unwrap_or(current.nature),
            cfop: patch
                .cfop
                .map(|value| Cfop::new(&value))
                .transpose()?
                .unwrap_or(current.cfop),
            taxes: patch.taxes.unwrap_or(current.taxes),
            additional_info: patch.additional_info.unwrap_or(current.additional_info),
        })?;
        if version == before {
            return Ok(VersionResponse { data: version });
        }
        let action = version_action(
            actor,
            "fiscal.tax_rule.version_update",
            version.rule_id(),
            Some(&before),
            Some(&version),
        );
        self.tax_rule_repository
            .change_version(
                VersionChange::Update {
                    before: &before,
                    after: &version,
                },
                &action,
            )
            .await
            .map_err(version_conflict)?;
        Ok(VersionResponse { data: version })
    }

    async fn remove(
        &self,
        actor: &Actor,
        request: RemoveVersionRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("tax_rule:delete")?;
        let mut version = self
            .version(actor, request.rule_id, request.version_id)
            .await?;
        let before = version.clone();
        version.remove();
        let action = version_action(
            actor,
            "fiscal.tax_rule.version_remove",
            version.rule_id(),
            Some(&before),
            None,
        );
        self.tax_rule_repository
            .change_version(
                VersionChange::Remove {
                    before: &before,
                    after: &version,
                },
                &action,
            )
            .await
            .map_err(version_conflict)?;
        Ok(())
    }

    async fn history(
        &self,
        actor: &Actor,
        request: TaxRuleHistoryRequest,
    ) -> Result<TaxRuleHistoryResponse, UseCaseError> {
        actor.require("tax_rule:read")?;
        let rule = self
            .tax_rule_repository
            .find_any(actor.company_id(), request.rule_id, today())
            .await?
            .ok_or(UseCaseError::NotFound("tax_rule"))?;
        let data = self
            .history
            .changes(actor.company_id(), rule.id(), &request.page)
            .await?;
        Ok(TaxRuleHistoryResponse { data })
    }
}

pub struct ListTaxRuleVersionsUseCase(Versions);
pub struct RegisterTaxRuleVersionUseCase(Versions);
pub struct UpdateTaxRuleVersionUseCase(Versions);
pub struct RemoveTaxRuleVersionUseCase(Versions);
pub struct TaxRuleHistoryUseCase(Versions);

impl ListTaxRuleVersionsUseCase {
    pub fn new(tax_rule_repository: Arc<dyn TaxRuleRepository>) -> Self {
        Self(Versions::new(
            tax_rule_repository,
            Arc::new(UnwiredTaxRuleHistory),
        ))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListVersionsRequest,
    ) -> Result<ListVersionsResponse, UseCaseError> {
        self.0.list(actor, request).await
    }
}

impl RegisterTaxRuleVersionUseCase {
    pub fn new(tax_rule_repository: Arc<dyn TaxRuleRepository>) -> Self {
        Self(Versions::new(
            tax_rule_repository,
            Arc::new(UnwiredTaxRuleHistory),
        ))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterVersionRequest,
    ) -> Result<VersionResponse, UseCaseError> {
        self.0.register(actor, request).await
    }
}

impl UpdateTaxRuleVersionUseCase {
    pub fn new(tax_rule_repository: Arc<dyn TaxRuleRepository>) -> Self {
        Self(Versions::new(
            tax_rule_repository,
            Arc::new(UnwiredTaxRuleHistory),
        ))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateVersionRequest,
    ) -> Result<VersionResponse, UseCaseError> {
        self.0.update(actor, request).await
    }
}

impl RemoveTaxRuleVersionUseCase {
    pub fn new(tax_rule_repository: Arc<dyn TaxRuleRepository>) -> Self {
        Self(Versions::new(
            tax_rule_repository,
            Arc::new(UnwiredTaxRuleHistory),
        ))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveVersionRequest,
    ) -> Result<(), UseCaseError> {
        self.0.remove(actor, request).await
    }
}

impl TaxRuleHistoryUseCase {
    pub fn new(
        tax_rule_repository: Arc<dyn TaxRuleRepository>,
        history: Arc<dyn TaxRuleHistory>,
    ) -> Self {
        Self(Versions::new(tax_rule_repository, history))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: TaxRuleHistoryRequest,
    ) -> Result<TaxRuleHistoryResponse, UseCaseError> {
        self.0.history(actor, request).await
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use serde_json::json;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::tax_rule_history::FakeTaxRuleHistory;
    use crate::application::repositories::fakes::tax_rule_repository::FakeTaxRuleRepository;
    use crate::application::usecases::fixtures::{member, tax_rule};
    use crate::enterprise::value_objects::destination::Destination;

    struct Setup {
        repository: Arc<FakeTaxRuleRepository>,
        rule: TaxRule,
    }

    fn setup() -> Setup {
        let rule = tax_rule(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Destination::InState,
            None,
            "5101",
        );
        Setup {
            repository: Arc::new(FakeTaxRuleRepository::with(vec![rule.clone()])),
            rule,
        }
    }

    fn actor(setup: &Setup, granted: &[&str]) -> Actor {
        member(setup.rule.company_id(), granted)
    }

    fn input(valid_from: Option<NaiveDate>, cfop: &str) -> VersionInput {
        VersionInput {
            valid_from,
            nature: "Venda de produção do estabelecimento".to_string(),
            cfop: cfop.to_string(),
            taxes: json!({ "cbs": "0.9" }),
            additional_info: None,
        }
    }

    fn tomorrow() -> NaiveDate {
        today() + TimeDelta::days(1)
    }

    async fn register(setup: &Setup, valid_from: NaiveDate) -> TaxRuleVersion {
        RegisterTaxRuleVersionUseCase::new(setup.repository.clone())
            .handle(
                &actor(setup, &["tax_rule:create"]),
                RegisterVersionRequest {
                    rule_id: setup.rule.id(),
                    version: input(Some(valid_from), "5102"),
                },
            )
            .await
            .unwrap()
            .data
    }

    #[tokio::test]
    async fn a_new_version_starts_on_its_date_and_is_audited_on_the_rule() {
        let setup = setup();

        let version = register(&setup, tomorrow()).await;

        assert_eq!(version.valid_from(), Some(tomorrow()));
        assert_eq!(version.rule_id(), setup.rule.id());
        let action = setup.repository.actions().pop().unwrap();
        assert_eq!(action.action, "fiscal.tax_rule.version_register");
        assert_eq!(action.entity_id, setup.rule.id());
        assert_eq!(action.after.unwrap()["cfop"], "5102");
        assert_eq!(
            setup.repository.stored(setup.rule.id()).unwrap().revision(),
            1
        );
        let listed = ListTaxRuleVersionsUseCase::new(setup.repository.clone())
            .handle(
                &actor(&setup, &["tax_rule:read"]),
                ListVersionsRequest {
                    rule_id: setup.rule.id(),
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(listed.len(), 2);
    }

    #[tokio::test]
    async fn a_new_version_needs_a_date_of_today_or_later_not_taken_by_another() {
        let setup = setup();
        let usecase = RegisterTaxRuleVersionUseCase::new(setup.repository.clone());
        let creator = actor(&setup, &["tax_rule:create"]);
        let yesterday = today() - TimeDelta::days(1);

        for (valid_from, field) in [(None, "valid_from"), (Some(yesterday), "valid_from")] {
            assert!(matches!(
                usecase
                    .handle(
                        &creator,
                        RegisterVersionRequest {
                            rule_id: setup.rule.id(),
                            version: input(valid_from, "5102"),
                        },
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) if got == field
            ));
        }
        register(&setup, tomorrow()).await;
        assert!(matches!(
            usecase
                .handle(
                    &creator,
                    RegisterVersionRequest {
                        rule_id: setup.rule.id(),
                        version: input(Some(tomorrow()), "5103"),
                    },
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "tax_rule_version_date_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_version_used_by_a_note_never_changes_nor_goes() {
        let setup = setup();
        let used = setup.rule.version().unwrap().id();
        register(&setup, tomorrow()).await;
        setup.repository.use_version(used);

        let changed = UpdateTaxRuleVersionUseCase::new(setup.repository.clone())
            .handle(
                &actor(&setup, &["tax_rule:update"]),
                UpdateVersionRequest {
                    rule_id: setup.rule.id(),
                    version_id: used,
                    patch: VersionPatch {
                        cfop: Some("5109".to_string()),
                        ..VersionPatch::default()
                    },
                },
            )
            .await;
        let removed = RemoveTaxRuleVersionUseCase::new(setup.repository.clone())
            .handle(
                &actor(&setup, &["tax_rule:delete"]),
                RemoveVersionRequest {
                    rule_id: setup.rule.id(),
                    version_id: used,
                },
            )
            .await;

        for result in [changed.map(|_| ()), removed] {
            match result {
                Err(UseCaseError::Conflict { code, message }) => {
                    assert_eq!(code, "tax_rule_version_in_use");
                    assert_eq!(
                        message,
                        "Esta vigência já foi usada em nota e não muda. Crie uma nova vigência."
                    );
                }
                other => panic!("expected tax_rule_version_in_use, got {other:?}"),
            }
        }
    }

    #[tokio::test]
    async fn a_dated_version_never_becomes_since_always() {
        let setup = setup();
        let version = register(&setup, tomorrow()).await;

        let refused = UpdateTaxRuleVersionUseCase::new(setup.repository.clone())
            .handle(
                &actor(&setup, &["tax_rule:update"]),
                UpdateVersionRequest {
                    rule_id: setup.rule.id(),
                    version_id: version.id(),
                    patch: VersionPatch {
                        valid_from: Some(None),
                        ..VersionPatch::default()
                    },
                },
            )
            .await;

        match refused.map(|_| ()) {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "valid_from");
                assert_eq!(message, DATED_STAYS_DATED);
            }
            other => panic!("expected invalid valid_from, got {other:?}"),
        }
        assert_eq!(setup.repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn the_only_version_of_a_rule_is_not_removed() {
        let setup = setup();

        let result = RemoveTaxRuleVersionUseCase::new(setup.repository.clone())
            .handle(
                &actor(&setup, &["tax_rule:delete"]),
                RemoveVersionRequest {
                    rule_id: setup.rule.id(),
                    version_id: setup.rule.version().unwrap().id(),
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "tax_rule_last_version",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn an_unused_version_is_changed_and_removed_with_their_audit() {
        let setup = setup();
        let version = register(&setup, tomorrow()).await;

        let changed = UpdateTaxRuleVersionUseCase::new(setup.repository.clone())
            .handle(
                &actor(&setup, &["tax_rule:update"]),
                UpdateVersionRequest {
                    rule_id: setup.rule.id(),
                    version_id: version.id(),
                    patch: VersionPatch {
                        cfop: Some("5109".to_string()),
                        ..VersionPatch::default()
                    },
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(changed.cfop().as_str(), "5109");
        assert_eq!(changed.valid_from(), Some(tomorrow()));
        RemoveTaxRuleVersionUseCase::new(setup.repository.clone())
            .handle(
                &actor(&setup, &["tax_rule:delete"]),
                RemoveVersionRequest {
                    rule_id: setup.rule.id(),
                    version_id: version.id(),
                },
            )
            .await
            .unwrap();

        let actions: Vec<String> = setup
            .repository
            .actions()
            .into_iter()
            .map(|action| action.action)
            .collect();
        assert_eq!(
            actions,
            [
                "fiscal.tax_rule.version_register",
                "fiscal.tax_rule.version_update",
                "fiscal.tax_rule.version_remove"
            ]
        );
        assert_eq!(
            setup.repository.stored(setup.rule.id()).unwrap().revision(),
            3
        );
    }

    #[tokio::test]
    async fn a_version_of_another_rule_or_company_is_not_found_and_each_route_asks_its_permission()
    {
        let setup = setup();
        let other = tax_rule(
            setup.rule.company_id(),
            Uuid::now_v7(),
            Destination::OutOfState,
            None,
            "6101",
        );
        let other_version = other.version().unwrap().id();

        let wrong_rule = UpdateTaxRuleVersionUseCase::new(setup.repository.clone())
            .handle(
                &actor(&setup, &["tax_rule:update"]),
                UpdateVersionRequest {
                    rule_id: setup.rule.id(),
                    version_id: other_version,
                    patch: VersionPatch::default(),
                },
            )
            .await;
        let other_company = ListTaxRuleVersionsUseCase::new(setup.repository.clone())
            .handle(
                &member(Uuid::now_v7(), &["tax_rule:read"]),
                ListVersionsRequest {
                    rule_id: setup.rule.id(),
                },
            )
            .await;
        let forbidden = RegisterTaxRuleVersionUseCase::new(setup.repository.clone())
            .handle(
                &actor(&setup, &["tax_rule:update"]),
                RegisterVersionRequest {
                    rule_id: setup.rule.id(),
                    version: input(Some(tomorrow()), "5102"),
                },
            )
            .await;

        assert!(matches!(
            wrong_rule,
            Err(UseCaseError::NotFound("tax_rule_version"))
        ));
        assert!(matches!(
            other_company,
            Err(UseCaseError::NotFound("tax_rule"))
        ));
        assert!(matches!(
            forbidden,
            Err(UseCaseError::Forbidden("tax_rule:create"))
        ));
    }

    #[tokio::test]
    async fn the_history_reads_the_audit_only_for_a_rule_of_the_company_removed_ones_included() {
        let setup = setup();
        let mut removed = tax_rule(
            setup.rule.company_id(),
            Uuid::now_v7(),
            Destination::OutOfState,
            None,
            "6101",
        );
        removed.remove();
        let repository = Arc::new(FakeTaxRuleRepository::with(vec![
            setup.rule.clone(),
            removed.clone(),
        ]));
        let change = TaxRuleChange {
            action: "fiscal.tax_rule.register".to_string(),
            actor_name: None,
            by_assistant: false,
            before: None,
            after: Some(json!({ "name": "Venda" })),
            at: Utc::now(),
        };
        let history = Arc::new(FakeTaxRuleHistory::default().with(
            setup.rule.company_id(),
            removed.id(),
            change.clone(),
        ));
        let usecase = TaxRuleHistoryUseCase::new(repository, history.clone());
        let reader = actor(&setup, &["tax_rule:read"]);

        let found = usecase
            .handle(
                &reader,
                TaxRuleHistoryRequest {
                    rule_id: removed.id(),
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await
            .unwrap()
            .data;
        let elsewhere = usecase
            .handle(
                &member(Uuid::now_v7(), &["tax_rule:read"]),
                TaxRuleHistoryRequest {
                    rule_id: removed.id(),
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await;

        assert_eq!(found.items, [change]);
        assert!(matches!(elsewhere, Err(UseCaseError::NotFound("tax_rule"))));
        assert_eq!(history.asked(), [(setup.rule.company_id(), removed.id())]);
    }
}
