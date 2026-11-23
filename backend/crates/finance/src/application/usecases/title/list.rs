use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, parse_ids};
use uuid::Uuid;

use crate::application::repositories::{TitleFilter, TitleRepository};
use crate::enterprise::entities::Title;
use crate::enterprise::value_objects::{TitleKind, TitleOrigin, TitleStatusFilter, brasilia};

pub(crate) struct ListTitlesRequest {
    pub(crate) kind: Option<String>,
    pub(crate) partner_id: Option<Uuid>,
    pub(crate) category_id: Option<Uuid>,
    pub(crate) status: Option<String>,
    pub(crate) due_from: Option<NaiveDate>,
    pub(crate) due_to: Option<NaiveDate>,
    pub(crate) origin: Option<String>,
    pub(crate) origin_id: Option<Uuid>,
    pub(crate) ids: Option<String>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListTitlesResponse {
    pub(crate) data: Vec<Title>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListTitlesUseCase {
    title_repository: Arc<dyn TitleRepository>,
}

impl ListTitlesUseCase {
    pub(crate) fn new(title_repository: Arc<dyn TitleRepository>) -> Self {
        Self { title_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListTitlesRequest,
    ) -> Result<ListTitlesResponse, UseCaseError> {
        actor.require("title:read")?;

        let filter = TitleFilter {
            kind: request.kind.as_deref().map(TitleKind::parse).transpose()?,
            partner_id: request.partner_id,
            category_id: request.category_id,
            status: request
                .status
                .as_deref()
                .map(TitleStatusFilter::parse)
                .transpose()?,
            due_from: request.due_from,
            due_to: request.due_to,
            origin: request
                .origin
                .as_deref()
                .map(TitleOrigin::parse_kind)
                .transpose()?,
            origin_id: request.origin_id,
            ids: parse_ids(request.ids.as_deref())?,
        };
        let page = self
            .title_repository
            .list(
                actor.company_id(),
                &filter,
                brasilia::today(),
                &request.page,
            )
            .await?;

        Ok(ListTitlesResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{invalid_field, owner};
    use crate::application::usecases::title::tests::stored_title;

    fn request(status: Option<&str>, origin: Option<&str>) -> ListTitlesRequest {
        ListTitlesRequest {
            kind: None,
            partner_id: None,
            category_id: None,
            status: status.map(str::to_string),
            due_from: None,
            due_to: None,
            origin: origin.map(str::to_string),
            origin_id: None,
            ids: None,
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn orders_by_the_next_due_date_and_filters_by_status_and_origin() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let late = stored_title(
            &fake,
            company_id,
            TitleOrigin::Manual,
            &[("2020-05-01", 10)],
        )
        .await;
        let freight_id = Uuid::now_v7();
        let early = stored_title(
            &fake,
            company_id,
            TitleOrigin::Freight(freight_id),
            &[("2020-01-01", 10)],
        )
        .await;
        let usecase = ListTitlesUseCase::new(fake.clone());

        let all = usecase
            .handle(&owner(company_id), request(None, None))
            .await
            .unwrap();
        let overdue = usecase
            .handle(&owner(company_id), request(Some("overdue"), Some("manual")))
            .await
            .unwrap();
        let settled = usecase
            .handle(&owner(company_id), request(Some("settled"), None))
            .await
            .unwrap();
        let bad = usecase
            .handle(&owner(company_id), request(Some("late"), None))
            .await;
        let of_freight = usecase
            .handle(
                &owner(company_id),
                ListTitlesRequest {
                    origin_id: Some(freight_id),
                    ..request(None, Some("freight"))
                },
            )
            .await
            .unwrap();
        let of_other_origin = usecase
            .handle(
                &owner(company_id),
                ListTitlesRequest {
                    origin_id: Some(freight_id),
                    ..request(None, Some("purchase"))
                },
            )
            .await
            .unwrap();

        assert_eq!(
            all.data.iter().map(Title::id).collect::<Vec<_>>(),
            vec![early.id(), late.id()]
        );
        assert_eq!(
            overdue.data.iter().map(Title::id).collect::<Vec<_>>(),
            vec![late.id()]
        );
        assert_eq!(settled.meta.total, 0);
        assert_eq!(invalid_field(&bad), Some("status"));
        assert_eq!(
            of_freight.data.iter().map(Title::id).collect::<Vec<_>>(),
            vec![early.id()]
        );
        assert_eq!(of_other_origin.meta.total, 0);
    }

    #[tokio::test]
    async fn filters_by_ids_and_refuses_a_bad_list() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let first = stored_title(
            &fake,
            company_id,
            TitleOrigin::Manual,
            &[("2020-05-01", 10)],
        )
        .await;
        let second = stored_title(
            &fake,
            company_id,
            TitleOrigin::Manual,
            &[("2020-01-01", 10)],
        )
        .await;
        let elsewhere = stored_title(
            &fake,
            Uuid::now_v7(),
            TitleOrigin::Manual,
            &[("2020-01-01", 10)],
        )
        .await;
        let usecase = ListTitlesUseCase::new(fake.clone());

        let found = usecase
            .handle(
                &owner(company_id),
                ListTitlesRequest {
                    ids: Some(format!("{}, {}", first.id(), elsewhere.id())),
                    ..request(None, None)
                },
            )
            .await
            .unwrap();
        let not_uuid = usecase
            .handle(
                &owner(company_id),
                ListTitlesRequest {
                    ids: Some(format!("{},abc", second.id())),
                    ..request(None, None)
                },
            )
            .await;
        let too_many = usecase
            .handle(
                &owner(company_id),
                ListTitlesRequest {
                    ids: Some(
                        (0..101)
                            .map(|_| Uuid::now_v7().to_string())
                            .collect::<Vec<_>>()
                            .join(","),
                    ),
                    ..request(None, None)
                },
            )
            .await;

        assert_eq!(
            found.data.iter().map(Title::id).collect::<Vec<_>>(),
            vec![first.id()]
        );
        assert_eq!(invalid_field(&not_uuid), Some("ids"));
        assert_eq!(invalid_field(&too_many), Some("ids"));
    }
}
