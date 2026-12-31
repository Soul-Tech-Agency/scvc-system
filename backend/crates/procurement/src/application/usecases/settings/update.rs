use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};

use crate::application::usecases::Repositories;
use crate::enterprise::entities::settings::Settings;

pub struct UpdateSettingsRequest {
    pub approval_required: Option<bool>,
    pub approval_from: Option<Option<i64>>,
}

pub struct UpdateSettingsResponse {
    pub data: Settings,
}

fn audited(settings: &Settings) -> Value {
    json!({
        "approval_required": settings.approval_required(),
        "approval_from": settings.approval_from(),
    })
}

pub struct UpdateSettingsUseCase {
    repositories: Repositories,
}

impl UpdateSettingsUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateSettingsRequest,
    ) -> Result<UpdateSettingsResponse, UseCaseError> {
        actor.require_owner()?;
        request
            .approval_from
            .flatten()
            .map(|amount| capped_money("approval_from", amount))
            .transpose()?;

        let stored = self.repositories.settings.get(actor.company_id()).await?;
        let mut settings = stored.clone();
        if let Some(approval_required) = request.approval_required {
            settings.set_approval_required(approval_required);
        }
        if let Some(approval_from) = request.approval_from {
            settings.set_approval_from(approval_from)?;
        }
        if settings == stored {
            return Ok(UpdateSettingsResponse { data: stored });
        }

        let action = ActionPerformed::new(
            actor,
            "procurement.settings.update",
            "settings",
            actor.company_id(),
        )
        .before(audited(&stored))
        .after(audited(&settings));
        self.repositories.settings.save(&settings, &action).await?;
        Ok(UpdateSettingsResponse { data: settings })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::Kit;

    fn turn(on: bool) -> UpdateSettingsRequest {
        UpdateSettingsRequest {
            approval_required: Some(on),
            approval_from: None,
        }
    }

    fn amount(approval_from: Option<i64>) -> UpdateSettingsRequest {
        UpdateSettingsRequest {
            approval_required: None,
            approval_from: Some(approval_from),
        }
    }

    #[tokio::test]
    async fn the_owner_turns_approval_on() {
        let kit = Kit::new();

        let settings = UpdateSettingsUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), turn(true))
            .await
            .unwrap()
            .data;

        assert!(settings.approval_required());
        assert_eq!(kit.store.state().settings, [settings]);
        let actions = kit.store.actions();
        assert_eq!(actions[0].action, "procurement.settings.update");
        assert_eq!(actions[0].entity_id, kit.company_id);
        assert!(actions[0].personal_fields.is_empty());
    }

    #[tokio::test]
    async fn the_owner_sets_and_clears_the_amount_and_turning_approval_off_keeps_it() {
        let kit = Kit::new();
        kit.require_approval();
        let usecase = UpdateSettingsUseCase::new(kit.repositories.clone());

        let set = usecase
            .handle(&kit.owner(), amount(Some(50_000)))
            .await
            .unwrap()
            .data;
        let off = usecase
            .handle(&kit.owner(), turn(false))
            .await
            .unwrap()
            .data;
        let cleared = usecase
            .handle(&kit.owner(), amount(None))
            .await
            .unwrap()
            .data;

        assert!(set.approval_required());
        assert_eq!(set.approval_from(), Some(50_000));
        assert!(!off.approval_required());
        assert_eq!(off.approval_from(), Some(50_000));
        assert_eq!(cleared.approval_from(), None);
        let action = &kit.store.actions()[0];
        assert_eq!(
            action.before.as_ref().unwrap()["approval_from"],
            Value::Null
        );
        assert_eq!(action.after.as_ref().unwrap()["approval_from"], 50_000);
    }

    #[tokio::test]
    async fn the_amount_is_above_zero_and_within_the_cap() {
        let kit = Kit::new();

        for cents in [0, -1, i64::MAX] {
            let result = UpdateSettingsUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), amount(Some(cents)))
                .await;

            assert!(matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "approval_from",
                    ..
                }))
            ));
        }
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_member_who_is_not_the_owner_is_forbidden() {
        let kit = Kit::new();

        let result = UpdateSettingsUseCase::new(kit.repositories.clone())
            .handle(&kit.member(&["purchase_approval:create"]), turn(true))
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("owner"))));
    }

    #[tokio::test]
    async fn the_same_value_writes_nothing() {
        let kit = Kit::new();

        UpdateSettingsUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), turn(false))
            .await
            .unwrap();

        assert!(kit.store.actions().is_empty());
        assert!(kit.store.state().settings.is_empty());
    }

    #[tokio::test]
    async fn turning_approval_off_or_raising_the_amount_keeps_the_requests_awaiting_it() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, _) = kit.awaiting(None);

        UpdateSettingsUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), turn(false))
            .await
            .unwrap();

        UpdateSettingsUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                UpdateSettingsRequest {
                    approval_required: Some(true),
                    approval_from: Some(Some(100_000)),
                },
            )
            .await
            .unwrap();

        assert_eq!(kit.stored(stored.id()).status(), stored.status());
    }
}
