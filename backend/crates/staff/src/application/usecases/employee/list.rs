use std::sync::Arc;

use shared_kernel::{Actor, DomainError, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::EmployeeLabels;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::employee_repository::{
    EmployeeFilter, EmployeeRepository, StatusFilter,
};
use crate::application::usecases::today;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::value_objects::employment_kind::EmploymentKind;

pub struct ListEmployeesRequest {
    pub status: Option<String>,
    pub kind: Option<String>,
    pub partner_id: Option<Uuid>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListEmployeesResponse {
    pub data: Vec<Employee>,
    pub meta: PageMeta,
    pub labels: EmployeeLabels,
}

pub struct ListEmployeesUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
    finance_directory: Arc<dyn FinanceDirectory>,
}

fn status(value: Option<&str>) -> Result<StatusFilter, DomainError> {
    match value {
        None | Some("active") => Ok(StatusFilter::Active),
        Some("terminated") => Ok(StatusFilter::Terminated),
        Some("all") => Ok(StatusFilter::All),
        Some(_) => Err(DomainError::Invalid {
            field: "status",
            message: "Situação inválida.".to_string(),
        }),
    }
}

impl ListEmployeesUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        membership_directory: Arc<dyn MembershipDirectory>,
        finance_directory: Arc<dyn FinanceDirectory>,
    ) -> Self {
        Self {
            employee_repository,
            partner_directory,
            membership_directory,
            finance_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListEmployeesRequest,
    ) -> Result<ListEmployeesResponse, UseCaseError> {
        actor.require("employee:read")?;

        let page = PageRequest::new(request.page, request.per_page)?;
        let today = today();
        let filter = EmployeeFilter {
            status: status(request.status.as_deref())?,
            kind: request
                .kind
                .as_deref()
                .map(EmploymentKind::parse)
                .transpose()?,
            partner_id: request.partner_id,
            today,
        };
        let found = self
            .employee_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = EmployeeLabels::load(
            self.employee_repository.as_ref(),
            self.partner_directory.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &found.items.iter().collect::<Vec<_>>(),
            today,
        )
        .await?
        .with_salary(
            self.finance_directory.as_ref(),
            actor,
            &found.items.iter().collect::<Vec<_>>(),
        )
        .await?;
        Ok(ListEmployeesResponse {
            meta: PageMeta::new(&page, found.total),
            data: found.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        World, date, days_ago, invalid_field, member, owner,
    };

    fn usecase(world: &World) -> ListEmployeesUseCase {
        ListEmployeesUseCase::new(
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            Arc::new(world.finance()),
        )
    }

    fn request() -> ListEmployeesRequest {
        ListEmployeesRequest {
            status: None,
            kind: None,
            partner_id: None,
            page: None,
            per_page: None,
        }
    }

    fn ids(response: &ListEmployeesResponse) -> Vec<Uuid> {
        response.data.iter().map(Employee::id).collect()
    }

    #[tokio::test]
    async fn lists_the_active_by_admission_newest_first() {
        let world = World::new();
        world.store.update_employee(world.maria.id(), |maria| {
            maria.terminate(Some(date("2025-01-31")), None).unwrap()
        });

        let response = usecase(&world)
            .handle(&member(world.company_id, &["employee:read"]), request())
            .await
            .unwrap();

        assert_eq!(ids(&response), [world.antonio.id(), world.jose.id()]);
        assert_eq!(response.meta.total, 2);
        assert_eq!(
            response.labels.partner_name(world.antonio.partner_id()),
            Some("Antônio Lima")
        );
    }

    #[tokio::test]
    async fn filters_by_status_kind_and_partner() {
        let world = World::new();
        world.store.update_employee(world.maria.id(), |maria| {
            maria.terminate(Some(date("2025-01-31")), None).unwrap()
        });
        let usecase = usecase(&world);
        let actor = owner(world.company_id);
        let with = |status: Option<&str>, kind: Option<&str>, partner_id: Option<Uuid>| {
            ListEmployeesRequest {
                status: status.map(str::to_string),
                kind: kind.map(str::to_string),
                partner_id,
                ..request()
            }
        };

        let terminated = usecase
            .handle(&actor, with(Some("terminated"), None, None))
            .await
            .unwrap();
        let all = usecase
            .handle(&actor, with(Some("all"), None, None))
            .await
            .unwrap();
        let diaristas = usecase
            .handle(&actor, with(None, Some("day_laborer"), None))
            .await
            .unwrap();
        let jose = usecase
            .handle(
                &actor,
                with(Some("all"), None, Some(world.jose.partner_id())),
            )
            .await
            .unwrap();

        assert_eq!(ids(&terminated), [world.maria.id()]);
        assert_eq!(all.meta.total, 3);
        assert_eq!(ids(&diaristas), [world.antonio.id()]);
        assert_eq!(ids(&jose), [world.jose.id()]);
    }

    #[tokio::test]
    async fn an_unknown_status_or_kind_is_invalid() {
        let world = World::new();
        let actor = owner(world.company_id);

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &actor,
                        ListEmployeesRequest {
                            status: Some("fired".to_string()),
                            ..request()
                        }
                    )
                    .await
            ),
            "status"
        );
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &actor,
                        ListEmployeesRequest {
                            kind: Some("intern".to_string()),
                            ..request()
                        }
                    )
                    .await
            ),
            "kind"
        );
    }

    #[tokio::test]
    async fn another_company_lists_nothing() {
        let world = World::new();

        let response = usecase(&world)
            .handle(&owner(Uuid::now_v7()), request())
            .await
            .unwrap();

        assert_eq!(response.meta.total, 0);
    }

    #[tokio::test]
    async fn an_employee_without_employee_read_is_forbidden() {
        let world = World::new();

        assert!(matches!(
            usecase(&world).handle(&world.jose_actor(), request()).await,
            Err(UseCaseError::Forbidden("employee:read"))
        ));
    }

    #[tokio::test]
    async fn pages_keep_the_order_without_repeating_or_losing_an_employee() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);
        let mut seen = Vec::new();

        for page in 1..=3 {
            let response = usecase
                .handle(
                    &actor,
                    ListEmployeesRequest {
                        page: Some(page),
                        per_page: Some(1),
                        ..request()
                    },
                )
                .await
                .unwrap();
            assert_eq!(response.meta.total, 3);
            assert_eq!(response.meta.per_page, 1);
            seen.extend(ids(&response));
        }

        assert_eq!(
            seen,
            [world.antonio.id(), world.maria.id(), world.jose.id()]
        );
    }

    #[tokio::test]
    async fn the_page_and_the_per_page_have_bounds() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        for (page, per_page, field) in [
            (Some(0), None, "page"),
            (None, Some(0), "per_page"),
            (None, Some(101), "per_page"),
        ] {
            assert_eq!(
                invalid_field(
                    usecase
                        .handle(
                            &actor,
                            ListEmployeesRequest {
                                page,
                                per_page,
                                ..request()
                            },
                        )
                        .await
                ),
                field
            );
        }
        for per_page in [1, 100] {
            assert!(
                usecase
                    .handle(
                        &actor,
                        ListEmployeesRequest {
                            per_page: Some(per_page),
                            ..request()
                        },
                    )
                    .await
                    .is_ok()
            );
        }
    }

    #[tokio::test]
    async fn removed_employees_never_appear_and_a_termination_in_the_future_is_still_active() {
        let world = World::new();
        world
            .store
            .update_employee(world.maria.id(), |maria| maria.remove());
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(
                Some(crate::application::usecases::fixtures::days_ago(-3)),
                None,
            )
            .unwrap()
        });

        let active = usecase(&world)
            .handle(&owner(world.company_id), request())
            .await
            .unwrap();
        let all = usecase(&world)
            .handle(
                &owner(world.company_id),
                ListEmployeesRequest {
                    status: Some("all".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(ids(&active), [world.antonio.id(), world.jose.id()]);
        assert_eq!(all.meta.total, 2);
    }

    #[tokio::test]
    async fn the_answer_carries_the_phone_and_the_membership_of_the_linked_account() {
        let world = World::new();

        let response = usecase(&world)
            .handle(&owner(world.company_id), request())
            .await
            .unwrap();

        assert_eq!(
            response.labels.user_phone(world.jose_user),
            Some("14999999999")
        );
        assert!(response.labels.user_is_member(world.jose_user));
        assert_eq!(
            response.labels.partner_document(world.jose.partner_id()),
            Some("52998224725")
        );
        assert_eq!(response.labels.partner_name(Uuid::now_v7()), None);
    }

    #[tokio::test]
    async fn the_answer_tells_an_owner_and_since_when_the_linked_account_is_a_member() {
        let world = World::new();
        let since = "2026-10-01".parse().unwrap();
        let memberships = world
            .memberships()
            .owner_since(world.company_id, world.jose_user, since);
        let employees = [&world.jose, &world.antonio, &world.maria];

        let labels = EmployeeLabels::load(
            world.store.as_ref(),
            &world.partners(),
            &memberships,
            world.company_id,
            &employees,
            days_ago(0),
        )
        .await
        .unwrap();
        let elsewhere = EmployeeLabels::load(
            world.store.as_ref(),
            &world.partners(),
            &memberships,
            Uuid::now_v7(),
            &employees,
            days_ago(0),
        )
        .await
        .unwrap();

        assert!(labels.user_is_owner(world.jose_user));
        assert_eq!(labels.user_member_since(world.jose_user), Some(since));
        assert!(!labels.user_is_owner(world.antonio_user));
        assert!(labels.user_member_since(world.antonio_user).is_some());
        assert!(!elsewhere.user_is_member(world.jose_user));
        assert!(!elsewhere.user_is_owner(world.jose_user));
        assert_eq!(elsewhere.user_member_since(world.jose_user), None);
    }
}
