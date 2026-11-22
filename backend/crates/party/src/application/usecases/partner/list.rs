use std::sync::Arc;

use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, parse_ids};

use crate::application::repositories::{PartnerFilter, PartnerRepository};
use crate::enterprise::entities::Partner;
use crate::enterprise::value_objects::{normalize_document_prefix, normalize_name};

pub(crate) struct ListPartnersRequest {
    pub(crate) partner_type: Option<PartnerType>,
    pub(crate) search: Option<String>,
    pub(crate) ids: Option<String>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListPartnersResponse {
    pub(crate) data: Vec<Partner>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListPartnersUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
}

impl ListPartnersUseCase {
    pub(crate) fn new(partner_repository: Arc<dyn PartnerRepository>) -> Self {
        Self { partner_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListPartnersRequest,
    ) -> Result<ListPartnersResponse, UseCaseError> {
        actor.require("partner:read")?;

        let search = request.search.as_deref().unwrap_or_default();
        let filter = PartnerFilter {
            partner_type: request.partner_type,
            name: Some(normalize_name(search)).filter(|term| !term.is_empty()),
            document_prefix: Some(normalize_document_prefix(search))
                .filter(|term| !term.is_empty()),
            ids: parse_ids(request.ids.as_deref())?,
        };
        let page = self
            .partner_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListPartnersResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, restricted};
    use crate::enterprise::entities::PartnerFields;
    use crate::enterprise::entities::partner::tests::fields_with_document;

    fn partner(company_id: Uuid, name: &str, document: &str, types: &[PartnerType]) -> Partner {
        Partner::new(
            company_id,
            PartnerFields {
                name: name.into(),
                types: types.to_vec(),
                ..fields_with_document(document)
            },
        )
        .unwrap()
    }

    fn request(partner_type: Option<PartnerType>, search: Option<&str>) -> ListPartnersRequest {
        ListPartnersRequest {
            partner_type,
            search: search.map(str::to_string),
            ids: None,
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    async fn names(
        fake: Arc<FakeParty>,
        company_id: Uuid,
        request: ListPartnersRequest,
    ) -> Vec<String> {
        let actor = restricted(company_id, Uuid::now_v7(), &["partner:read"]);
        ListPartnersUseCase::new(fake)
            .handle(&actor, request)
            .await
            .unwrap()
            .data
            .iter()
            .map(|p| p.name().to_string())
            .collect()
    }

    fn seeded() -> (Arc<FakeParty>, Uuid) {
        let fake = FakeParty::new();
        let company_id = Uuid::now_v7();
        fake.add_partner(partner(
            company_id,
            "JOÃO Pereira",
            "52998224725",
            &[PartnerType::Producer],
        ));
        fake.add_partner(partner(
            company_id,
            "Transportes Rápidos",
            "11222333000181",
            &[PartnerType::Carrier],
        ));
        fake.add_partner(partner(
            Uuid::now_v7(),
            "João de Outra Empresa",
            "52998224725",
            &[PartnerType::Producer],
        ));
        let mut removed = partner(
            company_id,
            "João Removido",
            "12ABC34501DE35",
            &[PartnerType::Producer],
        );
        removed.remove(Utc::now());
        fake.add_partner(removed);
        (fake, company_id)
    }

    #[tokio::test]
    async fn lists_only_the_companys_partners_not_removed() {
        let (fake, company_id) = seeded();

        let names = names(fake, company_id, request(None, None)).await;

        assert_eq!(names.len(), 2);
        assert!(
            !names
                .iter()
                .any(|n| n.contains("Outra") || n.contains("Removido"))
        );
    }

    #[tokio::test]
    async fn search_ignores_accents_and_case() {
        let (fake, company_id) = seeded();

        let names = names(fake, company_id, request(None, Some("joao"))).await;

        assert_eq!(names, vec!["JOÃO Pereira".to_string()]);
    }

    #[tokio::test]
    async fn search_finds_the_document_prefix_with_punctuation() {
        let (fake, company_id) = seeded();

        let names = names(fake, company_id, request(None, Some("11.222.333/"))).await;

        assert_eq!(names, vec!["Transportes Rápidos".to_string()]);
    }

    #[tokio::test]
    async fn filters_by_type() {
        let (fake, company_id) = seeded();

        let names = names(fake, company_id, request(Some(PartnerType::Carrier), None)).await;

        assert_eq!(names, vec!["Transportes Rápidos".to_string()]);
    }

    #[tokio::test]
    async fn requires_partner_read() {
        let usecase = ListPartnersUseCase::new(FakeParty::new());

        let result = usecase
            .handle(
                &restricted(Uuid::now_v7(), Uuid::now_v7(), &[]),
                request(None, None),
            )
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn meta_carries_the_page_and_the_total() {
        let fake = FakeParty::new();
        let company_id = Uuid::now_v7();
        for document in ["52998224725", "11222333000181", "12ABC34501DE35"] {
            fake.add_partner(partner(company_id, "A", document, &[PartnerType::Producer]));
        }
        let usecase = ListPartnersUseCase::new(fake.clone());

        let response = usecase
            .handle(
                &restricted(company_id, Uuid::now_v7(), &["partner:read"]),
                ListPartnersRequest {
                    partner_type: None,
                    search: None,
                    ids: None,
                    page: PageRequest::new(Some(2), Some(2)).unwrap(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(
            response.meta,
            PageMeta {
                page: 2,
                per_page: 2,
                total: 3
            }
        );
    }

    #[tokio::test]
    async fn a_search_of_only_punctuation_lists_everything() {
        let fake = FakeParty::new();
        let company_id = Uuid::now_v7();
        fake.add_partner(partner(
            company_id,
            "A",
            "52998224725",
            &[PartnerType::Producer],
        ));
        let usecase = ListPartnersUseCase::new(fake.clone());

        let response = usecase
            .handle(
                &restricted(company_id, Uuid::now_v7(), &["partner:read"]),
                ListPartnersRequest {
                    partner_type: None,
                    search: Some(" %_ ".into()),
                    ids: None,
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 1);
    }

    #[tokio::test]
    async fn ids_returns_those_partners_removed_included() {
        let (fake, company_id) = seeded();
        let all = fake.state().partners.clone();
        let ids: Vec<String> = all.iter().map(|p| p.id().to_string()).collect();

        let names = names(
            fake,
            company_id,
            ListPartnersRequest {
                ids: Some(ids.join(",")),
                ..request(None, Some("joao"))
            },
        )
        .await;

        assert_eq!(
            names,
            vec!["João Removido".to_string(), "JOÃO Pereira".to_string()]
        );
    }

    #[tokio::test]
    async fn rejects_ids_that_are_not_uuids() {
        let usecase = ListPartnersUseCase::new(FakeParty::new());
        let company_id = Uuid::now_v7();

        let result = usecase
            .handle(
                &restricted(company_id, Uuid::now_v7(), &["partner:read"]),
                ListPartnersRequest {
                    ids: Some("abc".into()),
                    ..request(None, None)
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "ids",
                ..
            }))
        ));
    }
}
