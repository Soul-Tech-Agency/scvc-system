use std::str::FromStr;
use std::sync::Arc;

use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{AliasRepository, ParticipantAliasFilter};
use crate::enterprise::entities::ParticipantAlias;
use crate::enterprise::value_objects::normalize_name;

pub(crate) struct ListParticipantAliasesRequest {
    pub(crate) scale_id: Option<Uuid>,
    pub(crate) partner_type: Option<String>,
    pub(crate) linked: Option<bool>,
    pub(crate) partner_id: Option<Uuid>,
    pub(crate) search: Option<String>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListParticipantAliasesResponse {
    pub(crate) data: Vec<ParticipantAlias>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListParticipantAliasesUseCase {
    alias_repository: Arc<dyn AliasRepository>,
}

pub(crate) fn search(value: Option<String>) -> Option<String> {
    value.map(|s| normalize_name(&s)).filter(|s| !s.is_empty())
}

impl ListParticipantAliasesUseCase {
    pub(crate) fn new(alias_repository: Arc<dyn AliasRepository>) -> Self {
        Self { alias_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListParticipantAliasesRequest,
    ) -> Result<ListParticipantAliasesResponse, UseCaseError> {
        actor.require("participant_alias:read")?;

        let filter = ParticipantAliasFilter {
            scale_id: request.scale_id,
            partner_type: request
                .partner_type
                .as_deref()
                .map(PartnerType::from_str)
                .transpose()?,
            linked: request.linked,
            partner_id: request.partner_id,
            search: search(request.search),
        };
        let page = self
            .alias_repository
            .list_participants(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListParticipantAliasesResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{invalid_field, is_forbidden, owner, restricted};
    use crate::application::usecases::ticket::register::tests::request;
    use crate::application::usecases::ticket::register::{ParticipantInput, RegisterTicketUseCase};
    use crate::enterprise::entities::scale::tests::scale;

    fn list(search: Option<&str>, linked: Option<bool>) -> ListParticipantAliasesRequest {
        ListParticipantAliasesRequest {
            scale_id: None,
            partner_type: None,
            linked,
            partner_id: None,
            search: search.map(Into::into),
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn searches_by_normalized_name_and_filters_linked() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        let mut ticket = request(scale.id(), "1");
        ticket.participants = Some(vec![
            ParticipantInput {
                partner_type: "producer".into(),
                external_id: "87".into(),
                name: "MARCO ANTÔNIO".into(),
            },
            ParticipantInput {
                partner_type: "driver".into(),
                external_id: "3".into(),
                name: "JOÃO".into(),
            },
        ]);
        RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), ticket)
            .await
            .unwrap();
        fake.link_participant(PartnerType::Producer, None, true);
        let usecase = ListParticipantAliasesUseCase::new(fake);

        let found = usecase
            .handle(&owner(company), list(Some("marco antonio"), None))
            .await
            .unwrap();
        let linked = usecase
            .handle(&owner(company), list(None, Some(true)))
            .await
            .unwrap();
        let unlinked = usecase
            .handle(&owner(company), list(None, Some(false)))
            .await
            .unwrap();

        assert_eq!(found.data.len(), 1);
        assert_eq!(found.data[0].external_id(), "87");
        assert_eq!(linked.data[0].external_id(), "87");
        assert_eq!(unlinked.data[0].external_id(), "3");
    }

    #[tokio::test]
    async fn rejects_an_unknown_partner_type_and_a_missing_permission() {
        let usecase = ListParticipantAliasesUseCase::new(FakeWeighing::new());
        let company = Uuid::now_v7();
        let mut bad = list(None, None);
        bad.partner_type = Some("owner".into());

        let bad = usecase.handle(&owner(company), bad).await;
        let forbidden = usecase
            .handle(&restricted(company, &[]), list(None, None))
            .await;

        assert_eq!(invalid_field(&bad), Some("partner_type"));
        assert!(is_forbidden(&forbidden));
    }
}
