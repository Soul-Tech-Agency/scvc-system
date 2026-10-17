use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::punch_json;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::usecases::{own_employee, subjects};
use crate::enterprise::entities::time_punch::{TimePunch, not_an_employee};
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::pairing::{PunchRole, pairs, role_of};
use crate::enterprise::value_objects::punch_origin::PunchOrigin;

pub struct RegisterOwnPunchRequest;

pub struct RegisterOwnPunchResponse {
    pub data: TimePunch,
    pub role: PunchRole,
}

pub struct RegisterOwnPunchUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
}

impl RegisterOwnPunchUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        time_punch_repository: Arc<dyn TimePunchRepository>,
    ) -> Self {
        Self {
            employee_repository,
            time_punch_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: RegisterOwnPunchRequest,
    ) -> Result<RegisterOwnPunchResponse, UseCaseError> {
        let now = Utc::now();
        let employee = own_employee(actor, self.employee_repository.as_ref(), date_of(now))
            .await?
            .ok_or_else(not_an_employee)?;
        let punch = TimePunch::new(&employee, PunchOrigin::Employee, None, now)?;

        let action =
            ActionPerformed::new(actor, "staff.time_punch.register", "time_punch", punch.id())
                .after(punch_json(&punch, None))
                .subject_ids(subjects(&employee));
        self.time_punch_repository
            .register(&punch, None, None, &action)
            .await?;

        let around = self
            .time_punch_repository
            .for_pairing(
                actor.company_id(),
                &[employee.id()],
                punch.punched_at(),
                None,
            )
            .await?;
        let role = role_of(&pairs(&around, now), punch.id()).unwrap_or(PunchRole::Entrada);
        Ok(RegisterOwnPunchResponse { data: punch, role })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{
        World, date, integration, member, owner, rule_code, user,
    };
    use crate::enterprise::value_objects::pairing::PunchRole;

    fn usecase(world: &World) -> RegisterOwnPunchUseCase {
        RegisterOwnPunchUseCase::new(world.store.clone(), world.store.clone())
    }

    #[tokio::test]
    async fn the_employee_punches_at_the_servers_time_and_learns_its_role() {
        let world = World::new();
        let usecase = usecase(&world);
        let before = Utc::now() - Duration::seconds(1);

        let first = usecase
            .handle(&world.jose_actor(), RegisterOwnPunchRequest)
            .await
            .unwrap();
        let second = usecase
            .handle(&world.jose_actor(), RegisterOwnPunchRequest)
            .await
            .unwrap();

        assert!(first.data.punched_at() >= before && first.data.punched_at() <= Utc::now());
        assert_eq!(first.data.origin(), PunchOrigin::Employee);
        assert_eq!(first.data.employee_id(), world.jose.id());
        assert_eq!(first.role, PunchRole::Entrada);
        assert_eq!(second.role, PunchRole::Saida);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.time_punch.register");
        assert!(action.subject_ids.contains(&world.jose_user));
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
    }

    #[tokio::test]
    async fn a_diarista_with_an_account_punches_too() {
        let world = World::new();

        let response = usecase(&world)
            .handle(&world.antonio_actor(), RegisterOwnPunchRequest)
            .await
            .unwrap();

        assert_eq!(response.data.employee_id(), world.antonio.id());
    }

    #[tokio::test]
    async fn anyone_who_is_not_a_current_employee_is_refused() {
        let world = World::new();
        let usecase = usecase(&world);

        for actor in [
            member(world.company_id, &["time_punch:update"]),
            owner(world.company_id),
            integration(world.company_id, crate::PERMISSIONS),
            user(Uuid::now_v7(), world.jose_user, &[]),
        ] {
            assert_eq!(
                rule_code(usecase.handle(&actor, RegisterOwnPunchRequest).await),
                "not_an_employee"
            );
        }
        assert!(world.store.punches().is_empty());
    }

    #[tokio::test]
    async fn before_the_admission_or_after_the_termination_he_is_not_an_employee() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-01-31")), None).unwrap()
        });
        world.store.update_employee(world.antonio.id(), |antonio| {
            antonio.change_admission(date("2999-01-01"))
        });

        for actor in [world.jose_actor(), world.antonio_actor()] {
            assert_eq!(
                rule_code(
                    usecase(&world)
                        .handle(&actor, RegisterOwnPunchRequest)
                        .await
                ),
                "not_an_employee"
            );
        }
    }

    #[tokio::test]
    async fn a_punch_after_an_entrada_open_for_more_than_a_day_is_a_new_entrada() {
        let world = World::new();
        world.punch(&world.jose, Utc::now() - Duration::hours(25));

        let response = usecase(&world)
            .handle(&world.jose_actor(), RegisterOwnPunchRequest)
            .await
            .unwrap();

        assert_eq!(response.role, PunchRole::Entrada);
    }

    #[tokio::test]
    async fn a_punch_within_a_day_of_an_entrada_closes_it() {
        let world = World::new();
        world.punch(&world.jose, Utc::now() - Duration::hours(23));

        let response = usecase(&world)
            .handle(&world.jose_actor(), RegisterOwnPunchRequest)
            .await
            .unwrap();

        assert_eq!(response.role, PunchRole::Saida);
    }

    #[tokio::test]
    async fn the_role_follows_the_order_not_the_day() {
        let world = World::new();
        let now = Utc::now();
        world.punch(&world.jose, now - Duration::hours(20));
        world.punch(&world.jose, now - Duration::hours(10));
        let usecase = usecase(&world);

        let third = usecase
            .handle(&world.jose_actor(), RegisterOwnPunchRequest)
            .await
            .unwrap();
        let fourth = usecase
            .handle(&world.jose_actor(), RegisterOwnPunchRequest)
            .await
            .unwrap();

        assert_eq!(third.role, PunchRole::Entrada);
        assert_eq!(fourth.role, PunchRole::Saida);
    }

    #[tokio::test]
    async fn the_audit_has_the_punch_after_and_no_reason() {
        let world = World::new();

        let response = usecase(&world)
            .handle(&world.jose_actor(), RegisterOwnPunchRequest)
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "time_punch");
        assert_eq!(action.entity_id, response.data.id());
        assert!(action.before.is_none());
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["origin"], "employee");
        assert_eq!(after["disregarded"], false);
        assert!(after.get("reason").is_none());
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_removed_employee_cannot_punch() {
        let world = World::new();
        world
            .store
            .update_employee(world.jose.id(), |jose| jose.remove());

        let result = usecase(&world)
            .handle(&world.jose_actor(), RegisterOwnPunchRequest)
            .await;

        assert_eq!(rule_code(result), "not_an_employee");
    }
}
