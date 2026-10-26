use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{EmployeeLabels, PERSONAL_FIELDS, check_account, employee_exists, employee_json};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::{rule, subjects, today};
use crate::enterprise::entities::employee::{Employee, NewEmployee};

pub struct RegisterEmployeeRequest {
    pub partner_id: Uuid,
    pub kind: Option<String>,
    pub user_id: Option<Uuid>,
    pub job_title: Option<String>,
    pub admitted_on: Option<NaiveDate>,
    pub notes: Option<String>,
}

pub struct RegisterEmployeeResponse {
    pub data: Employee,
    pub labels: EmployeeLabels,
}

pub struct RegisterEmployeeUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl RegisterEmployeeUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        membership_directory: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            employee_repository,
            partner_directory,
            membership_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterEmployeeRequest,
    ) -> Result<RegisterEmployeeResponse, UseCaseError> {
        actor.require("employee:create")?;
        if request.user_id.is_some() {
            actor.require("time_punch:update")?;
        }

        let employee = Employee::new(NewEmployee {
            company_id: actor.company_id(),
            partner_id: request.partner_id,
            kind: request.kind.as_deref(),
            user_id: request.user_id,
            job_title: request.job_title.as_deref(),
            admitted_on: request.admitted_on,
            notes: request.notes.as_deref(),
        })?;
        let partners = self
            .partner_directory
            .find(actor.company_id(), &[employee.partner_id()])
            .await?;
        let partner = partners
            .get(&employee.partner_id())
            .ok_or(UseCaseError::NotFound("partner"))?;
        if !partner.types.contains(&PartnerType::Employee) {
            return Err(rule(
                "partner_not_employee",
                "Marque esta pessoa como Funcionário no cadastro de parceiros.",
            ));
        }
        let same_person = self
            .employee_repository
            .of_partner(actor.company_id(), employee.partner_id())
            .await?;
        if same_person.iter().any(Employee::holds_uniqueness) {
            return Err(employee_exists());
        }
        employee.check_hire_overlap(&same_person)?;
        if let Some(user_id) = employee.user_id() {
            check_account(
                self.membership_directory.as_ref(),
                self.employee_repository.as_ref(),
                &employee,
                user_id,
            )
            .await?;
        }

        let action =
            ActionPerformed::new(actor, "staff.employee.register", "employee", employee.id())
                .after(employee_json(&employee))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids(subjects(&employee));
        self.employee_repository
            .register(&employee, &action)
            .await?;

        let labels = EmployeeLabels::load(
            self.partner_directory.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&employee],
            today(),
        )
        .await?
        .for_actor(actor);
        Ok(RegisterEmployeeResponse {
            data: employee,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        World, conflict_code, date, invalid_field, member, owner, rule_code, user,
    };
    use crate::enterprise::value_objects::employment_kind::{EmploymentKind, EmploymentStatus};

    fn usecase(world: &World) -> RegisterEmployeeUseCase {
        RegisterEmployeeUseCase::new(
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
        )
    }

    fn request(partner_id: Uuid) -> RegisterEmployeeRequest {
        RegisterEmployeeRequest {
            partner_id,
            kind: Some("registered".to_string()),
            user_id: None,
            job_title: Some("Operador de secador".to_string()),
            admitted_on: Some(date("2024-03-01")),
            notes: None,
        }
    }

    #[tokio::test]
    async fn registers_an_active_employee_of_a_partner_marked_funcionario() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:create"]),
                request(world.carlos_partner),
            )
            .await
            .unwrap();

        assert_eq!(response.data.kind(), EmploymentKind::Registered);
        assert_eq!(
            response.data.status(response.labels.today()),
            EmploymentStatus::Active
        );
        assert_eq!(
            response.labels.partner_name(world.carlos_partner),
            Some("Carlos Pereira")
        );
        assert!(world.store.employee(response.data.id()).is_some());
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.employee.register");
        assert_eq!(action.personal_fields, ["/job_title", "/notes"]);
        assert_eq!(action.subject_ids, [world.carlos_partner]);
    }

    #[tokio::test]
    async fn registers_a_diarista() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    kind: Some("day_laborer".to_string()),
                    job_title: Some("Colheita".to_string()),
                    ..request(world.carlos_partner)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.kind(), EmploymentKind::DayLaborer);
    }

    #[tokio::test]
    async fn a_partner_without_the_funcionario_type_is_refused() {
        let world = World::new();

        assert_eq!(
            rule_code(
                usecase(&world)
                    .handle(&owner(world.company_id), request(world.pedro_partner))
                    .await
            ),
            "partner_not_employee"
        );
    }

    #[tokio::test]
    async fn a_partner_of_another_company_or_removed_is_not_found() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), request(world.carlos_partner))
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn a_second_active_employee_of_the_same_partner_is_a_conflict() {
        let world = World::new();

        assert_eq!(
            conflict_code(
                usecase(&world)
                    .handle(&owner(world.company_id), request(world.jose.partner_id()))
                    .await
            ),
            "employee_exists"
        );
    }

    #[tokio::test]
    async fn a_missing_kind_job_title_or_admission_is_invalid_on_its_field() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let cases = [
            (
                RegisterEmployeeRequest {
                    kind: None,
                    ..request(world.carlos_partner)
                },
                "kind",
            ),
            (
                RegisterEmployeeRequest {
                    job_title: None,
                    ..request(world.carlos_partner)
                },
                "job_title",
            ),
            (
                RegisterEmployeeRequest {
                    admitted_on: None,
                    ..request(world.carlos_partner)
                },
                "admitted_on",
            ),
        ];
        for (request, field) in cases {
            assert_eq!(invalid_field(usecase.handle(&actor, request).await), field);
        }
    }

    #[tokio::test]
    async fn a_rehire_is_admitted_after_the_last_termination() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2026-09-30")), None).unwrap()
        });

        let refused = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    admitted_on: Some(date("2026-09-30")),
                    ..request(world.jose.partner_id())
                },
            )
            .await;
        let rehired = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    admitted_on: Some(date("2026-10-01")),
                    ..request(world.jose.partner_id())
                },
            )
            .await
            .unwrap();

        assert_eq!(invalid_field(refused), "admitted_on");
        assert_ne!(rehired.data.id(), world.jose.id());
        assert!(world.store.employee(world.jose.id()).is_some());
    }

    #[tokio::test]
    async fn links_an_account_that_is_a_member_and_free() {
        let world = World::new();
        let user_id = world.manager_user;

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    user_id: Some(user_id),
                    ..request(world.carlos_partner)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.user_id(), Some(user_id));
        assert_eq!(response.labels.user_phone(user_id), Some("14977777777"));
        assert!(response.labels.user_is_member(user_id));
        assert_eq!(
            world.store.actions()[0].subject_ids.len(),
            2,
            "the partner and the user"
        );
    }

    #[tokio::test]
    async fn an_account_that_is_not_a_member_unknown_or_linked_is_refused() {
        let world = World::new();
        let with_user = |user_id: Uuid| RegisterEmployeeRequest {
            user_id: Some(user_id),
            ..request(world.carlos_partner)
        };
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        assert_eq!(
            rule_code(usecase.handle(&actor, with_user(world.outsider_user)).await),
            "not_a_member"
        );
        assert!(matches!(
            usecase.handle(&actor, with_user(Uuid::now_v7())).await,
            Err(UseCaseError::NotFound("user"))
        ));
        assert_eq!(
            conflict_code(usecase.handle(&actor, with_user(world.jose_user)).await),
            "employee_account_in_use"
        );
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn requires_employee_create() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["employee:read"]),
                    request(world.carlos_partner)
                )
                .await,
            Err(UseCaseError::Forbidden("employee:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_has_no_before_and_keeps_the_kind_the_dates_and_the_personal_texts() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    kind: Some("day_laborer".to_string()),
                    notes: Some("Safra".to_string()),
                    ..request(world.carlos_partner)
                },
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "employee");
        assert_eq!(action.entity_id, response.data.id());
        assert!(action.before.is_none());
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["kind"], "day_laborer");
        assert_eq!(after["partner_id"], serde_json::json!(world.carlos_partner));
        assert_eq!(after["admitted_on"], "2024-03-01");
        assert_eq!(after["notes"], "Safra");
        assert_eq!(action.personal_fields, ["/job_title", "/notes"]);
    }

    #[tokio::test]
    async fn the_audit_of_a_linked_account_has_both_the_partner_and_the_user() {
        let world = World::new();

        usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    user_id: Some(world.manager_user),
                    ..request(world.carlos_partner)
                },
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert!(action.subject_ids.contains(&world.carlos_partner));
        assert!(action.subject_ids.contains(&world.manager_user));
    }

    #[tokio::test]
    async fn an_unknown_kind_or_notes_above_the_limit_are_invalid_on_their_field() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let kind = usecase
            .handle(
                &actor,
                RegisterEmployeeRequest {
                    kind: Some("intern".to_string()),
                    ..request(world.carlos_partner)
                },
            )
            .await;
        let notes = usecase
            .handle(
                &actor,
                RegisterEmployeeRequest {
                    notes: Some("x".repeat(201)),
                    ..request(world.carlos_partner)
                },
            )
            .await;

        assert_eq!(invalid_field(kind), "kind");
        assert_eq!(invalid_field(notes), "notes");
        assert!(world.store.employees().len() == 3);
    }

    #[tokio::test]
    async fn the_answer_embeds_the_partner_name_and_document() {
        let world = World::new();

        let response = usecase(&world)
            .handle(&owner(world.company_id), request(world.carlos_partner))
            .await
            .unwrap();

        assert_eq!(
            response.labels.partner_name(world.carlos_partner),
            Some("Carlos Pereira")
        );
        assert_eq!(
            response.labels.partner_document(world.carlos_partner),
            Some("28625587887")
        );
    }

    #[tokio::test]
    async fn a_hire_dated_before_the_persons_later_record_is_invalid_on_admitted_on() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-01-31")), None).unwrap()
        });

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    admitted_on: Some(date("2020-01-01")),
                    ..request(world.jose.partner_id())
                },
            )
            .await;

        assert_eq!(invalid_field(result), "admitted_on");
    }

    #[tokio::test]
    async fn linking_an_account_even_his_own_requires_time_punch_update() {
        let world = World::new();
        let with_own = RegisterEmployeeRequest {
            user_id: Some(world.manager_user),
            ..request(world.carlos_partner)
        };

        let result = usecase(&world)
            .handle(
                &user(world.company_id, world.manager_user, &["employee:create"]),
                with_own,
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn the_answer_hides_the_document_and_phone_without_employee_read() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:create", "time_punch:update"]),
                RegisterEmployeeRequest {
                    user_id: Some(world.manager_user),
                    ..request(world.carlos_partner)
                },
            )
            .await
            .unwrap();

        let labels = &response.labels;
        assert_eq!(
            labels.partner_name(world.carlos_partner),
            Some("Carlos Pereira")
        );
        assert_eq!(labels.partner_document(world.carlos_partner), None);
        assert_eq!(labels.user_phone(world.manager_user), None);
        assert!(labels.user_is_member(world.manager_user));
    }
}
