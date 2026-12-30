use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{administrative, removed_by};
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::allocation_repository::AllocationRepository;
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::usecases::PAYROLL_READ;
use crate::enterprise::entities::allocation::Allocation;
use crate::enterprise::services::allocation::{Effective, default_in_effect, effective};
use crate::enterprise::value_objects::competence::Competence;

pub struct ListAllocationsRequest {
    pub competence: NaiveDate,
    pub pending: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationRow {
    pub employee_id: Uuid,
    pub partner_id: Uuid,
    pub effective: Effective,
    pub default_allocation_id: Option<Uuid>,
}

pub struct ListAllocationsResponse {
    pub data: Vec<AllocationRow>,
}

pub struct ListAllocationsUseCase {
    allocation_repository: Arc<dyn AllocationRepository>,
    cost_center_repository: Arc<dyn CostCenterRepository>,
    employee_directory: Arc<dyn EmployeeDirectory>,
}

impl ListAllocationsUseCase {
    pub fn new(
        allocation_repository: Arc<dyn AllocationRepository>,
        cost_center_repository: Arc<dyn CostCenterRepository>,
        employee_directory: Arc<dyn EmployeeDirectory>,
    ) -> Self {
        Self {
            allocation_repository,
            cost_center_repository,
            employee_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListAllocationsRequest,
    ) -> Result<ListAllocationsResponse, UseCaseError> {
        actor.require(PAYROLL_READ)?;
        let company_id = actor.company_id();
        let competence = Competence::new("competence", request.competence)?;
        let first = competence.first_day();
        let last = competence.last_day().unwrap_or(first);
        let centers = self
            .cost_center_repository
            .list_with_removed(company_id)
            .await?;
        let live: Vec<Uuid> = centers
            .iter()
            .filter(|center| center.deleted_at().is_none())
            .map(|center| center.id())
            .collect();
        let removed = removed_by(&centers, competence);
        let admin = administrative(&centers).unwrap_or_default();
        let allocations = self.allocation_repository.list(company_id, None).await?;
        let data = self
            .employee_directory
            .all(company_id)
            .await?
            .into_iter()
            .filter(|employee| employee.active_on(first, last))
            .map(|employee| AllocationRow {
                employee_id: employee.id,
                partner_id: employee.partner_id,
                effective: effective(
                    &allocations,
                    employee.id,
                    competence,
                    employee
                        .cost_center_id
                        .filter(|center| live.contains(center)),
                    admin,
                    &removed,
                ),
                default_allocation_id: default_in_effect(&allocations, employee.id, competence)
                    .map(Allocation::id),
            })
            .filter(|row| {
                request
                    .pending
                    .is_none_or(|pending| row.effective.pending == pending)
            })
            .collect();
        Ok(ListAllocationsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::ports::clock::FixedClock;
    use crate::application::usecases::allocation::ShareRequest;
    use crate::application::usecases::allocation::clear::{
        ClearMonthAllocationRequest, ClearMonthAllocationUseCase,
    };
    use crate::application::usecases::allocation::set::{
        SetAllocationRequest, SetAllocationUseCase,
    };
    use crate::application::usecases::fixtures::{
        World, closed_month, folha, invalid_field, rule_code,
    };
    use crate::enterprise::entities::cost_center::CostCenter;
    use crate::enterprise::services::allocation::AllocationSource;
    use crate::enterprise::value_objects::kinds::CostCenterKind;

    struct Setup {
        world: World,
        employee: Uuid,
        admin: Uuid,
        silo: Uuid,
        field: Uuid,
    }

    fn setup() -> Setup {
        let mut world = World::farm();
        let admin = CostCenter::administrative(world.company_id, Utc::now());
        let silo = CostCenter::new(
            world.company_id,
            CostCenterKind::Silo,
            "Silo 3",
            None,
            Utc::now(),
        )
        .unwrap();
        let field = CostCenter::new(
            world.company_id,
            CostCenterKind::Field,
            "Talhão 1",
            Some(Uuid::now_v7()),
            Utc::now(),
        )
        .unwrap();
        let ids = (admin.id(), silo.id(), field.id());
        for center in [admin, silo, field] {
            world.store.put_cost_center(center);
        }
        let employee = Uuid::now_v7();
        world.directories =
            world
                .directories
                .clone()
                .employee(world.company_id, employee, Uuid::now_v7());
        Setup {
            world,
            employee,
            admin: ids.0,
            silo: ids.1,
            field: ids.2,
        }
    }

    fn set(setup: &Setup) -> SetAllocationUseCase {
        SetAllocationUseCase::new(
            setup.world.store.clone(),
            setup.world.store.clone(),
            setup.world.directories(),
            Arc::new(FixedClock("2026-11-05T12:00:00Z".parse().unwrap())),
        )
    }

    fn list(setup: &Setup) -> ListAllocationsUseCase {
        ListAllocationsUseCase::new(
            setup.world.store.clone(),
            setup.world.store.clone(),
            setup.world.directories(),
        )
    }

    async fn row(setup: &Setup, competence: &str) -> AllocationRow {
        list(setup)
            .handle(
                &folha(setup.world.company_id),
                ListAllocationsRequest {
                    competence: competence.parse().unwrap(),
                    pending: None,
                },
            )
            .await
            .unwrap()
            .data
            .remove(0)
    }

    fn request(
        setup: &Setup,
        scope: &str,
        from: &str,
        lines: Vec<(Uuid, i32)>,
    ) -> SetAllocationRequest {
        SetAllocationRequest {
            employee_ids: vec![setup.employee],
            scope: scope.to_string(),
            valid_from: from.parse().unwrap(),
            lines: lines
                .into_iter()
                .map(|(cost_center_id, share)| ShareRequest {
                    cost_center_id,
                    share,
                })
                .collect(),
            expected: None,
        }
    }

    #[tokio::test]
    async fn without_any_split_the_cost_goes_to_administrativo_pending() {
        let setup = setup();

        let row = row(&setup, "2026-11-01").await;

        assert_eq!(row.effective.source, AllocationSource::Fallback);
        assert!(row.effective.pending);
        assert_eq!(row.effective.split.shares()[0].cost_center_id, setup.admin);
    }

    #[tokio::test]
    async fn a_default_split_from_this_month_and_a_month_override_for_a_past_one() {
        let setup = setup();
        let actor = folha(setup.world.company_id);

        set(&setup)
            .handle(
                &actor,
                request(
                    &setup,
                    "default",
                    "2026-11-01",
                    vec![(setup.silo, 6000), (setup.field, 4000)],
                ),
            )
            .await
            .unwrap();
        assert_eq!(
            rule_code(
                set(&setup)
                    .handle(
                        &actor,
                        request(
                            &setup,
                            "default",
                            "2026-11-01",
                            vec![(setup.silo, 6000), (setup.field, 3000)]
                        )
                    )
                    .await
                    .map(|r| r.data)
            ),
            "allocation_sum"
        );
        assert_eq!(
            invalid_field(
                set(&setup)
                    .handle(
                        &actor,
                        request(&setup, "default", "2026-10-01", vec![(setup.silo, 10_000)])
                    )
                    .await
                    .map(|r| r.data)
            ),
            "valid_from"
        );
        set(&setup)
            .handle(
                &actor,
                request(&setup, "month", "2026-10-01", vec![(setup.field, 10_000)]),
            )
            .await
            .unwrap();

        let november = row(&setup, "2026-11-01").await;
        assert_eq!(november.effective.source, AllocationSource::Default);
        assert_eq!(november.effective.split.shares().len(), 2);
        let october = row(&setup, "2026-10-01").await;
        assert_eq!(october.effective.source, AllocationSource::Month);

        ClearMonthAllocationUseCase::new(setup.world.store.clone())
            .handle(
                &actor,
                ClearMonthAllocationRequest {
                    employee_id: setup.employee,
                    competence: "2026-10-01".parse().unwrap(),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            row(&setup, "2026-10-01").await.effective.source,
            AllocationSource::Fallback
        );
        assert!(matches!(
            set(&setup)
                .handle(
                    &actor,
                    request(
                        &setup,
                        "month",
                        "2026-10-01",
                        vec![(Uuid::now_v7(), 10_000)]
                    )
                )
                .await,
            Err(UseCaseError::NotFound("cost_center"))
        ));
        assert_eq!(
            setup.world.store.action_names(),
            [
                "payroll.allocation.set",
                "payroll.allocation.set",
                "payroll.allocation.set"
            ]
        );
    }

    #[tokio::test]
    async fn a_split_changed_since_it_was_read_is_not_overwritten() {
        let setup = setup();
        let actor = folha(setup.world.company_id);
        let save = async |expected: Option<Option<Uuid>>, scope: &'static str, center: Uuid| {
            set(&setup)
                .handle(
                    &actor,
                    SetAllocationRequest {
                        expected,
                        ..request(&setup, scope, "2026-11-01", vec![(center, 10_000)])
                    },
                )
                .await
                .map(|response| response.data[0].id())
        };
        let seen = row(&setup, "2026-11-01").await.effective.allocation_id;

        let first = save(Some(seen), "month", setup.silo).await.unwrap();
        let stale = save(Some(seen), "month", setup.field).await;
        let kept = row(&setup, "2026-11-01").await.effective.allocation_id;
        let fresh = save(Some(Some(first)), "month", setup.field).await;

        assert_eq!(seen, None);
        assert!(matches!(
            stale,
            Err(UseCaseError::Conflict {
                code: "allocation_changed",
                ..
            })
        ));
        assert_eq!(kept, Some(first));
        assert!(fresh.is_ok());
        assert!(save(None, "month", setup.silo).await.is_ok());
    }

    #[tokio::test]
    async fn a_default_is_compared_with_the_default_even_when_the_month_has_its_own_split() {
        let setup = setup();
        let actor = folha(setup.world.company_id);
        let save = async |expected: Option<Uuid>, scope: &'static str, center: Uuid| {
            set(&setup)
                .handle(
                    &actor,
                    SetAllocationRequest {
                        expected: Some(expected),
                        ..request(&setup, scope, "2026-11-01", vec![(center, 10_000)])
                    },
                )
                .await
                .map(|response| response.data[0].id())
        };
        let month = save(None, "month", setup.admin).await.unwrap();
        let seen = row(&setup, "2026-11-01").await;

        let first = save(seen.default_allocation_id, "default", setup.silo)
            .await
            .unwrap();
        let stale = save(seen.default_allocation_id, "default", setup.field).await;
        let after = row(&setup, "2026-11-01").await;

        assert_eq!(seen.default_allocation_id, None);
        assert!(matches!(
            stale,
            Err(UseCaseError::Conflict {
                code: "allocation_changed",
                ..
            })
        ));
        assert_eq!(after.default_allocation_id, Some(first));
        assert_eq!(after.effective.allocation_id, Some(month));
    }

    #[tokio::test]
    async fn a_default_with_a_sector_removed_is_pending_from_the_month_of_the_removal() {
        let setup = setup();
        set(&setup)
            .handle(
                &folha(setup.world.company_id),
                request(&setup, "default", "2026-11-01", vec![(setup.silo, 10_000)]),
            )
            .await
            .unwrap();
        for center in setup.world.store.cost_centers.lock().unwrap().iter_mut() {
            if center.id() == setup.silo {
                center.remove("2026-12-10T12:00:00Z".parse().unwrap());
            }
        }

        let pending = async |month: &'static str| row(&setup, month).await.effective.pending;

        assert!(!pending("2026-11-01").await);
        assert!(pending("2026-12-01").await);
        assert!(pending("2027-01-01").await);
    }

    #[tokio::test]
    async fn the_audit_shows_a_split_only_with_the_payroll_permission() {
        let setup = setup();
        let actor = folha(setup.world.company_id);
        set(&setup)
            .handle(
                &actor,
                request(&setup, "month", "2026-10-01", vec![(setup.silo, 10_000)]),
            )
            .await
            .unwrap();
        ClearMonthAllocationUseCase::new(setup.world.store.clone())
            .handle(
                &actor,
                ClearMonthAllocationRequest {
                    employee_id: setup.employee,
                    competence: "2026-10-01".parse().unwrap(),
                },
            )
            .await
            .unwrap();

        let actions = setup.world.store.actions();

        assert_eq!(actions[0].personal_fields, ["/0/lines"]);
        assert!(
            actions[0]
                .after
                .as_ref()
                .is_some_and(|after| after.pointer("/0/lines").is_some())
        );
        assert_eq!(actions[1].personal_fields, ["/month"]);
        assert!(
            actions
                .iter()
                .all(|action| action.read_permission.as_deref() == Some("payroll:read"))
        );
    }

    #[tokio::test]
    async fn a_split_of_a_closed_month_is_not_set_or_cleared_until_it_reopens() {
        let setup = setup();
        let company_id = setup.world.company_id;
        let actor = folha(company_id);
        let store = &setup.world.store;
        let month = "2026-10-01".parse().unwrap();
        let split = || request(&setup, "month", "2026-10-01", vec![(setup.field, 10_000)]);
        let clears = ClearMonthAllocationUseCase::new(store.clone());
        let clear = || ClearMonthAllocationRequest {
            employee_id: setup.employee,
            competence: month,
        };

        store.closed_months.close(company_id, month);
        let refused = set(&setup).handle(&actor, split()).await;
        assert_eq!(
            closed_month(refused.map(|response| response.data)),
            "2026-10-01"
        );
        store.closed_months.reopen(company_id, month);
        set(&setup).handle(&actor, split()).await.unwrap();

        store.closed_months.close(company_id, month);
        let refused = clears.handle(&actor, clear()).await;
        assert_eq!(closed_month(refused.map(|_| ())), "2026-10-01");
        assert_eq!(
            row(&setup, "2026-10-01").await.effective.source,
            AllocationSource::Month
        );
        store.closed_months.reopen(company_id, month);
        clears.handle(&actor, clear()).await.unwrap();
    }
}
