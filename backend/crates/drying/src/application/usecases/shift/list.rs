use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{ShiftLabels, ShiftSources};
use crate::application::repositories::traits::ShiftFilter;
use crate::enterprise::entities::shift::Shift;
use crate::enterprise::value_objects::shift_period::ShiftPeriod;

pub struct ListShiftsRequest {
    pub dryer_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub period: Option<String>,
    pub operator_user_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListShiftsResponse {
    pub data: Vec<Shift>,
    pub meta: PageMeta,
    pub labels: ShiftLabels,
}

pub struct ListShiftsUseCase {
    sources: ShiftSources,
}

impl ListShiftsUseCase {
    pub fn new(sources: ShiftSources) -> Self {
        Self { sources }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListShiftsRequest,
    ) -> Result<ListShiftsResponse, UseCaseError> {
        actor.require("drying_shift:read")?;

        let page = PageRequest::new(request.page, request.per_page)?;
        if let (Some(from), Some(to)) = (request.from, request.to)
            && from > to
        {
            return Err(DomainError::Invalid {
                field: "from",
                message: "A data inicial não pode ser depois da final.".to_string(),
            }
            .into());
        }
        let filter = ShiftFilter {
            dryer_id: request.dryer_id,
            from: request.from,
            to: request.to,
            period: request
                .period
                .as_deref()
                .map(ShiftPeriod::parse)
                .transpose()?,
            operator_user_id: request.operator_user_id,
            product_id: request.product_id,
        };
        let found = self
            .sources
            .shift_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = self
            .sources
            .labels(actor.company_id(), &found.items.iter().collect::<Vec<_>>())
            .await?;
        Ok(ListShiftsResponse {
            meta: PageMeta::new(&page, found.total),
            data: found.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, date, invalid, member, owner};
    use crate::enterprise::entities::shift::OpenShift;

    fn request() -> ListShiftsRequest {
        ListShiftsRequest {
            dryer_id: None,
            from: None,
            to: None,
            period: None,
            operator_user_id: None,
            product_id: None,
            page: None,
            per_page: None,
        }
    }

    fn add(world: &World, dryer_id: Uuid, on: &str, period: ShiftPeriod, operator: Uuid) -> Uuid {
        let shift = Shift::open(
            world.company_id,
            OpenShift {
                dryer_id,
                date: date(on),
                period,
                operator_user_id: operator,
                helper_name: None,
                product_id: Some(world.soja),
                notes: None,
            },
            date(on),
        )
        .unwrap();
        let id = shift.id();
        world.store.add_shift(shift);
        id
    }

    #[tokio::test]
    async fn lists_by_date_descending_night_before_day_then_dryer_and_filters() {
        let world = World::new();
        let (first, second) = (world.dryer("Secador 1"), world.dryer("Secador 2"));
        let carlos = Uuid::now_v7();
        world.add_member(carlos, "Carlos");
        let old = add(&world, first, "2026-03-14", ShiftPeriod::Night, carlos);
        let day_second = add(&world, second, "2026-03-15", ShiftPeriod::Day, carlos);
        let day_first = add(
            &world,
            first,
            "2026-03-15",
            ShiftPeriod::Day,
            Uuid::now_v7(),
        );
        let night = add(&world, second, "2026-03-15", ShiftPeriod::Night, carlos);
        let usecase = ListShiftsUseCase::new(world.sources());
        let actor = member(world.company_id, &["drying_shift:read"]);
        let ids = |response: &ListShiftsResponse| -> Vec<Uuid> {
            response.data.iter().map(Shift::id).collect()
        };

        let all = usecase.handle(&actor, request()).await.unwrap();
        assert_eq!(ids(&all), [night, day_first, day_second, old]);
        assert_eq!(all.labels.operator_name(carlos), Some("Carlos"));
        assert_eq!(all.labels.dryer(second).unwrap().name(), "Secador 2");
        assert_eq!(all.labels.product_name(world.soja), Some("Soja"));

        let filtered = usecase
            .handle(
                &actor,
                ListShiftsRequest {
                    dryer_id: Some(first),
                    ..request()
                },
            )
            .await
            .unwrap();
        assert_eq!(ids(&filtered), [day_first, old]);
        let filtered = usecase
            .handle(
                &actor,
                ListShiftsRequest {
                    from: Some(date("2026-03-15")),
                    to: Some(date("2026-03-15")),
                    period: Some("day".to_string()),
                    operator_user_id: Some(carlos),
                    product_id: Some(world.soja),
                    ..request()
                },
            )
            .await
            .unwrap();
        assert_eq!(ids(&filtered), [day_second]);
        assert_eq!(filtered.meta.total, 1);
    }

    #[tokio::test]
    async fn refuses_from_after_to_and_keeps_companies_apart() {
        let world = World::new();
        let dryer = world.dryer("Secador 1");
        add(
            &world,
            dryer,
            "2026-03-15",
            ShiftPeriod::Day,
            Uuid::now_v7(),
        );
        let usecase = ListShiftsUseCase::new(world.sources());

        assert_eq!(
            invalid(
                usecase
                    .handle(
                        &owner(world.company_id),
                        ListShiftsRequest {
                            from: Some(date("2026-03-16")),
                            to: Some(date("2026-03-15")),
                            ..request()
                        }
                    )
                    .await
            )
            .0,
            "from"
        );
        assert!(
            usecase
                .handle(&owner(Uuid::now_v7()), request())
                .await
                .unwrap()
                .data
                .is_empty()
        );
        assert!(matches!(
            usecase
                .handle(&member(world.company_id, &[]), request())
                .await,
            Err(UseCaseError::Forbidden("drying_shift:read"))
        ));
    }
}
