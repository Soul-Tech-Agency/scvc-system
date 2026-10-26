use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, ShiftResponse, ShiftSources, shift_state};

pub struct UpdateShiftRequest {
    pub id: Uuid,
    pub operator_user_id: Option<Uuid>,
    pub helper_name: Option<Option<String>>,
    pub product_id: Option<Option<Uuid>>,
    pub notes: Option<Option<String>>,
}

pub struct UpdateShiftUseCase {
    sources: ShiftSources,
}

impl UpdateShiftUseCase {
    pub fn new(sources: ShiftSources) -> Self {
        Self { sources }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateShiftRequest,
    ) -> Result<ShiftResponse, UseCaseError> {
        actor.require("drying_shift:update")?;
        let company_id = actor.company_id();

        let before = self.sources.active_shift(company_id, request.id).await?;
        let mut shift = before.clone();
        if let Some(user_id) = request.operator_user_id
            && user_id != before.operator_user_id()
        {
            self.sources.check_operator(actor, user_id).await?;
            shift.set_operator(user_id);
        }
        if let Some(helper_name) = request.helper_name {
            shift.set_helper_name(helper_name.as_deref())?;
        }
        if let Some(notes) = request.notes {
            shift.set_notes(notes.as_deref())?;
        }
        if let Some(product_id) = request.product_id {
            if let Some(id) = product_id.filter(|id| Some(*id) != before.product_id()) {
                self.sources.check_product(company_id, id).await?;
            }
            shift.set_product(product_id);
        }

        let action = ActionPerformed::new(actor, "drying.shift.update", "shift", shift.id())
            .before(shift_state(&before))
            .after(shift_state(&shift))
            .personal_fields(PERSONAL_FIELDS);
        self.sources.save(&before, shift, &[], action).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, invalid, member, owner};

    fn request(id: Uuid) -> UpdateShiftRequest {
        UpdateShiftRequest {
            id,
            operator_user_id: None,
            helper_name: None,
            product_id: None,
            notes: None,
        }
    }

    #[tokio::test]
    async fn changes_the_operator_helper_product_and_notes_and_audits_them() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let shift = world
            .open_shift(&owner(world.company_id), dryer, "day")
            .await;
        let pedro = Uuid::now_v7();
        world.add_member(pedro, "Pedro");

        let response = UpdateShiftUseCase::new(world.sources())
            .handle(
                &member(world.company_id, &["drying_shift:update"]),
                UpdateShiftRequest {
                    operator_user_id: Some(pedro),
                    helper_name: Some(Some("José".to_string())),
                    product_id: Some(Some(world.milho)),
                    notes: Some(Some("Chuva à noite".to_string())),
                    ..request(shift.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.labels.operator_name(pedro), Some("Pedro"));
        assert_eq!(response.labels.product_name(world.milho), Some("Milho"));
        assert_eq!(response.data.version(), 2);
        let stored = world.store.shift(shift.id()).unwrap();
        assert_eq!(stored.helper_name(), Some("José"));
        assert_eq!(stored.version(), 2);
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.action, "drying.shift.update");
        assert_eq!(
            action.before.as_ref().unwrap()["helper_name"],
            serde_json::Value::Null
        );
        assert_eq!(action.after.as_ref().unwrap()["notes"], "Chuva à noite");
        assert_eq!(action.personal_fields, ["/helper_name", "/notes"]);
    }

    #[tokio::test]
    async fn nothing_changed_writes_nothing_and_null_clears() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let shift = world
            .open_shift(&owner(world.company_id), dryer, "day")
            .await;
        let usecase = UpdateShiftUseCase::new(world.sources());
        let actor = owner(world.company_id);

        usecase
            .handle(
                &actor,
                UpdateShiftRequest {
                    helper_name: Some(Some("José".to_string())),
                    ..request(shift.id())
                },
            )
            .await
            .unwrap();
        let writes = world.store.actions().len();
        usecase
            .handle(
                &actor,
                UpdateShiftRequest {
                    helper_name: Some(Some(" José ".to_string())),
                    ..request(shift.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(world.store.actions().len(), writes);
        let cleared = usecase
            .handle(
                &actor,
                UpdateShiftRequest {
                    helper_name: Some(None),
                    ..request(shift.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(cleared.data.helper_name(), None);
    }

    #[tokio::test]
    async fn refuses_a_stranger_operator_a_product_not_grain_and_without_permission() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        let shift = world
            .open_shift(&owner(world.company_id), dryer, "day")
            .await;
        let usecase = UpdateShiftUseCase::new(world.sources());
        let actor = owner(world.company_id);

        assert!(matches!(
            usecase
                .handle(
                    &actor,
                    UpdateShiftRequest {
                        operator_user_id: Some(Uuid::now_v7()),
                        ..request(shift.id())
                    }
                )
                .await,
            Err(UseCaseError::NotFound("member"))
        ));
        assert_eq!(
            invalid(
                usecase
                    .handle(
                        &actor,
                        UpdateShiftRequest {
                            product_id: Some(Some(world.diesel)),
                            ..request(shift.id())
                        }
                    )
                    .await
            ),
            ("product_id", "Escolha um grão.".to_string())
        );
        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["drying_shift:create"]),
                    request(shift.id())
                )
                .await,
            Err(UseCaseError::Forbidden("drying_shift:update"))
        ));
    }
}
