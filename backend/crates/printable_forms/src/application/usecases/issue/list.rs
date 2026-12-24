use std::collections::HashMap;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::member_names::MemberNames;

use crate::application::repositories::issued_form_repository::{
    IssuedFilter, IssuedForm, IssuedFormRepository,
};
use crate::application::usecases::issue::issued_reader;
use crate::application::usecases::template::list::check_search;
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub struct ListIssuedFormsRequest {
    pub template_id: Option<Uuid>,
    pub number: Option<i64>,
    pub kind: Option<TemplateKind>,
    pub search: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Debug)]
pub struct ListIssuedFormsResponse {
    pub data: Vec<IssuedForm>,
    pub issuer_names: HashMap<Uuid, String>,
    pub meta: PageMeta,
}

pub const MAX_PERIOD_DAYS: i64 = 366;

pub const DATE_OUT_OF_RANGE: &str = "Informe uma data entre 01/01/2000 e 31/12/2100.";

fn period_invalid(message: &str) -> UseCaseError {
    invalid_on("to", message)
}

fn invalid_on(field: &'static str, message: &str) -> UseCaseError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
    .into()
}

fn check_in_window(field: &'static str, date: Option<NaiveDate>) -> Result<(), UseCaseError> {
    let earliest = NaiveDate::from_ymd_opt(2000, 1, 1);
    let latest = NaiveDate::from_ymd_opt(2100, 12, 31);
    match date {
        Some(date) if Some(date) < earliest || Some(date) > latest => {
            Err(invalid_on(field, DATE_OUT_OF_RANGE))
        }
        _ => Ok(()),
    }
}

pub fn check_period(from: Option<NaiveDate>, to: Option<NaiveDate>) -> Result<(), UseCaseError> {
    check_in_window("from", from)?;
    check_in_window("to", to)?;
    let (Some(from), Some(to)) = (from, to) else {
        return Ok(());
    };
    if to < from {
        return Err(period_invalid(
            "A data final não pode ser antes da inicial.",
        ));
    }
    if (to - from).num_days() + 1 > MAX_PERIOD_DAYS {
        return Err(period_invalid("Escolha um período de até um ano."));
    }
    Ok(())
}

pub struct ListIssuedFormsUseCase {
    issued_forms: Arc<dyn IssuedFormRepository>,
    members: Arc<dyn MemberNames>,
}

impl ListIssuedFormsUseCase {
    pub fn new(issued_forms: Arc<dyn IssuedFormRepository>, members: Arc<dyn MemberNames>) -> Self {
        Self {
            issued_forms,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListIssuedFormsRequest,
    ) -> Result<ListIssuedFormsResponse, UseCaseError> {
        let issued_by = issued_reader(actor)?;
        check_search(request.search.as_deref())?;
        check_period(request.from, request.to)?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let filter = IssuedFilter {
            template_id: request.template_id,
            number: request.number,
            kind: request.kind,
            search: request
                .search
                .map(|search| search.trim().to_string())
                .filter(|search| !search.is_empty()),
            issued_from: request.from,
            issued_to: request.to,
            issued_by,
        };
        let found = self
            .issued_forms
            .list(actor.company_id(), &filter, &page)
            .await?;
        let mut issuers: Vec<Uuid> = found.items.iter().map(|form| form.issued_by).collect();
        issuers.sort_unstable();
        issuers.dedup();
        let issuer_names = self.members.names(actor.company_id(), &issuers).await?;
        Ok(ListIssuedFormsResponse {
            data: found.items,
            issuer_names,
            meta: PageMeta::new(&page, found.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::member_names::FakeMemberNames;
    use crate::application::repositories::fakes::issued_form_repository::FakeIssuedFormRepository;
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::issue::testing::issuing;
    use crate::application::usecases::template::testing::{assistant, issuer};

    fn request() -> ListIssuedFormsRequest {
        ListIssuedFormsRequest {
            template_id: None,
            number: None,
            kind: None,
            search: None,
            from: None,
            to: None,
            page: None,
            per_page: None,
        }
    }

    fn usecase() -> ListIssuedFormsUseCase {
        ListIssuedFormsUseCase::new(
            Arc::new(FakeIssuedFormRepository::new(Arc::new(
                FakeTemplateRepository::default(),
            ))),
            Arc::new(FakeMemberNames::default()),
        )
    }

    fn date(value: &str) -> Option<NaiveDate> {
        Some(value.parse().unwrap())
    }

    fn invalid_on_to(result: Result<ListIssuedFormsResponse, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "to",
                message,
            })) => message,
            other => panic!("{other:?}"),
        }
    }

    fn invalid_field(
        result: Result<ListIssuedFormsResponse, UseCaseError>,
    ) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn refuses_each_date_outside_2000_to_2100_on_its_own_field() {
        for (from, to, field) in [
            (date("1999-12-31"), None, "from"),
            (NaiveDate::from_ymd_opt(50000, 1, 1), None, "from"),
            (None, date("2101-01-01"), "to"),
            (
                date("2026-01-01"),
                NaiveDate::from_ymd_opt(50000, 1, 1),
                "to",
            ),
        ] {
            let request = ListIssuedFormsRequest {
                from,
                to,
                ..request()
            };

            assert_eq!(
                invalid_field(usecase().handle(&issuing(&[]), request).await),
                (field, DATE_OUT_OF_RANGE.to_string()),
                "{from:?} {to:?}"
            );
        }
    }

    #[tokio::test]
    async fn takes_the_first_and_the_last_day_of_the_window() {
        let first = ListIssuedFormsRequest {
            from: date("2000-01-01"),
            to: date("2000-12-31"),
            ..request()
        };
        let last = ListIssuedFormsRequest {
            from: date("2100-12-31"),
            to: date("2100-12-31"),
            ..request()
        };

        assert!(usecase().handle(&issuing(&[]), first).await.is_ok());
        assert!(usecase().handle(&issuing(&[]), last).await.is_ok());
    }

    #[tokio::test]
    async fn takes_a_whole_leap_year() {
        let request = ListIssuedFormsRequest {
            from: date("2028-01-01"),
            to: date("2028-12-31"),
            ..request()
        };

        assert!(usecase().handle(&issuing(&[]), request).await.is_ok());
    }

    #[tokio::test]
    async fn refuses_a_period_that_ends_before_it_starts() {
        let request = ListIssuedFormsRequest {
            from: date("2026-12-21"),
            to: date("2026-12-20"),
            ..request()
        };

        assert_eq!(
            invalid_on_to(usecase().handle(&issuing(&[]), request).await),
            "A data final não pode ser antes da inicial."
        );
    }

    #[tokio::test]
    async fn refuses_a_period_longer_than_a_year_and_takes_a_whole_year() {
        let longer = ListIssuedFormsRequest {
            from: date("2026-01-01"),
            to: date("2027-01-02"),
            ..request()
        };
        let year = ListIssuedFormsRequest {
            from: date("2026-01-01"),
            to: date("2027-01-01"),
            ..request()
        };

        assert_eq!(
            invalid_on_to(usecase().handle(&issuing(&[]), longer).await),
            "Escolha um período de até um ano."
        );
        assert!(usecase().handle(&issuing(&[]), year).await.is_ok());
    }

    #[tokio::test]
    async fn takes_one_sided_periods() {
        for (from, to) in [(date("2026-12-01"), None), (None, date("2026-12-01"))] {
            let request = ListIssuedFormsRequest {
                from,
                to,
                ..request()
            };

            assert!(usecase().handle(&issuing(&[]), request).await.is_ok());
        }
    }

    #[tokio::test]
    async fn refuses_a_search_over_two_hundred_characters() {
        let usecase = usecase();
        let request = ListIssuedFormsRequest {
            search: Some("a".repeat(201)),
            ..request()
        };
        assert!(matches!(
            usecase.handle(&issuing(&[]), request).await,
            Err(UseCaseError::Detailed(detailed)) if detailed.code == "invalid"
        ));
    }

    #[tokio::test]
    async fn needs_read_or_issue_and_refuses_assistants() {
        let usecase = usecase();
        assert!(usecase.handle(&issuing(&[]), request()).await.is_ok());
        assert!(usecase.handle(&issuer(), request()).await.is_ok());
        assert!(matches!(
            usecase.handle(&assistant(), request()).await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn an_issuer_without_read_lists_only_the_documents_they_issued() {
        let templates = Arc::new(FakeTemplateRepository::default());
        let issued = Arc::new(FakeIssuedFormRepository::new(templates));
        let actor = issuer();
        let mut own = crate::application::repositories::fakes::issued_form_repository::issued_form(
            actor.company_id(),
        );
        own.issued_by = actor.user_id().unwrap();
        let colleague =
            crate::application::repositories::fakes::issued_form_repository::issued_form(
                actor.company_id(),
            );
        issued.seed(own.clone());
        issued.seed(colleague.clone());
        let usecase = ListIssuedFormsUseCase::new(issued, Arc::new(FakeMemberNames::default()));

        let as_issuer = usecase.handle(&actor, request()).await.unwrap();
        let as_reader = usecase.handle(&issuing(&[]), request()).await.unwrap();

        assert_eq!(
            as_issuer
                .data
                .iter()
                .map(|form| form.id)
                .collect::<Vec<_>>(),
            [own.id]
        );
        assert_eq!(as_issuer.meta.total, 1);
        assert_eq!(as_reader.meta.total, 2);
    }

    #[tokio::test]
    async fn names_each_issuer_through_the_company_members_only() {
        let templates = Arc::new(FakeTemplateRepository::default());
        let issued = Arc::new(FakeIssuedFormRepository::new(templates));
        let actor = issuing(&[]);
        let form = crate::application::repositories::fakes::issued_form_repository::issued_form(
            actor.company_id(),
        );
        let gone = crate::application::repositories::fakes::issued_form_repository::issued_form(
            actor.company_id(),
        );
        issued.seed(form.clone());
        issued.seed(gone.clone());
        let usecase = ListIssuedFormsUseCase::new(
            issued,
            Arc::new(FakeMemberNames::default().with(actor.company_id(), form.issued_by, "Ana")),
        );

        let listed = usecase.handle(&actor, request()).await.unwrap();

        assert_eq!(
            listed.issuer_names.get(&form.issued_by).map(String::as_str),
            Some("Ana")
        );
        assert_eq!(listed.issuer_names.get(&gone.issued_by), None);
    }
}
