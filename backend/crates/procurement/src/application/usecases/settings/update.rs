use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use crate::application::usecases::Repositories;
use crate::enterprise::entities::settings::Settings;

pub struct UpdateSettingsRequest {
    pub approval_required: Option<bool>,
}

pub struct UpdateSettingsResponse {
    pub data: Settings,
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

        let stored = self.repositories.settings.get(actor.company_id()).await?;
        let mut settings = stored.clone();
        if let Some(approval_required) = request.approval_required {
            settings.set_approval_required(approval_required);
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
        .before(json!({ "approval_required": stored.approval_required() }))
        .after(json!({ "approval_required": settings.approval_required() }));
        self.repositories.settings.save(&settings, &action).await?;
        Ok(UpdateSettingsResponse { data: settings })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    fn turn(on: bool) -> UpdateSettingsRequest {
        UpdateSettingsRequest {
            approval_required: Some(on),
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
    async fn turning_approval_off_keeps_the_requests_awaiting_it() {
        let kit = Kit::new();
        kit.require_approval();
        let (stored, _) = kit.awaiting(None);

        UpdateSettingsUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), turn(false))
            .await
            .unwrap();

        assert_eq!(kit.stored(stored.id()).status(), stored.status());
    }
}
