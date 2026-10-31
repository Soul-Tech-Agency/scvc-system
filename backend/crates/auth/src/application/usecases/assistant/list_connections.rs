use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::assistant_companies::AssistantCompanyDirectory;
use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, CompanyConnection,
};
use crate::enterprise::entities::assistant_connection::AssistantConnection;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionView {
    #[default]
    Own,
    Company,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionEntry {
    Own(AssistantConnection),
    Company(CompanyConnection),
}

impl ConnectionEntry {
    pub fn company(connection: AssistantConnection, company_id: Uuid) -> Option<Self> {
        let row = connection
            .companies
            .iter()
            .find(|company| company.company_id == company_id)?
            .clone();
        let other_companies = connection
            .active_companies()
            .filter(|company| company.id != row.id)
            .count() as i64;
        Some(Self::Company(CompanyConnection {
            connection: AssistantConnection {
                companies: vec![row],
                ..connection
            },
            other_companies,
        }))
    }
}

pub type CompanyNames = HashMap<Uuid, String>;

pub async fn company_names<'a>(
    directory: &dyn AssistantCompanyDirectory,
    connections: impl IntoIterator<Item = &'a AssistantConnection>,
) -> Result<CompanyNames, UseCaseError> {
    let ids: BTreeSet<Uuid> = connections
        .into_iter()
        .flat_map(|connection| connection.companies.iter())
        .map(|company| company.company_id)
        .collect();
    if ids.is_empty() {
        return Ok(CompanyNames::new());
    }
    let ids: Vec<Uuid> = ids.into_iter().collect();
    Ok(directory
        .company_names(&ids)
        .await?
        .into_iter()
        .map(|company| (company.company_id, company.name))
        .collect())
}

pub struct ListConnectionsRequest {
    pub view: ConnectionView,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListConnectionsResponse {
    pub data: Vec<ConnectionEntry>,
    pub names: CompanyNames,
    pub meta: PageMeta,
}

pub struct ListConnectionsUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
    companies: Arc<dyn AssistantCompanyDirectory>,
}

impl ListConnectionsUseCase {
    pub fn new(
        assistant_repository: Arc<dyn AssistantRepository>,
        companies: Arc<dyn AssistantCompanyDirectory>,
    ) -> Self {
        Self {
            assistant_repository,
            companies,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListConnectionsRequest,
    ) -> Result<ListConnectionsResponse, UseCaseError> {
        let page = PageRequest::new(request.page, request.per_page)?;
        match request.view {
            ConnectionView::Own => {
                let user_id = actor.caller().require_user()?;
                let found = self
                    .assistant_repository
                    .list_own_connections(user_id, &page)
                    .await?;
                let names = company_names(self.companies.as_ref(), &found.items).await?;
                Ok(ListConnectionsResponse {
                    meta: PageMeta::new(&page, found.total),
                    data: found.items.into_iter().map(ConnectionEntry::Own).collect(),
                    names,
                })
            }
            ConnectionView::Company => {
                actor.require_owner()?;
                let found = self
                    .assistant_repository
                    .list_company_connections(actor.company_id(), &page)
                    .await?;
                Ok(ListConnectionsResponse {
                    meta: PageMeta::new(&page, found.total),
                    data: found
                        .items
                        .into_iter()
                        .map(ConnectionEntry::Company)
                        .collect(),
                    names: CompanyNames::new(),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};

    use super::*;
    use crate::application::ports::fakes::assistant_companies::FakeAssistantCompanyDirectory;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{
        connection, connection_in, integration, restricted,
    };
    use crate::enterprise::entities::assistant_connection::CompanyRemovalReason;
    use crate::enterprise::value_objects::assistant_scope::AssistantScope;

    fn member(user_id: Uuid, company_id: Uuid, owner: bool) -> Actor {
        Actor::user(None, user_id, company_id, owner, BTreeSet::new())
    }

    fn request(view: ConnectionView) -> ListConnectionsRequest {
        ListConnectionsRequest {
            view,
            page: None,
            per_page: None,
        }
    }

    fn usecase(
        connections: Vec<AssistantConnection>,
        directory: FakeAssistantCompanyDirectory,
    ) -> ListConnectionsUseCase {
        ListConnectionsUseCase::new(
            Arc::new(FakeAssistantRepository::with(vec![], connections, vec![])),
            Arc::new(directory),
        )
    }

    #[tokio::test]
    async fn a_member_sees_all_his_active_connections_in_any_company_last_used_first() {
        let (ana, beto, company_id, elsewhere) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let never = connection(ana, company_id);
        let used = AssistantConnection {
            last_used_at: Some(Utc::now() - TimeDelta::hours(1)),
            ..connection(ana, company_id)
        };
        let other_company = connection(ana, elsewhere);
        let revoked = AssistantConnection {
            revoked_at: Some(Utc::now()),
            ..connection(ana, company_id)
        };
        let directory = FakeAssistantCompanyDirectory::default();
        directory.name(company_id, "Fazenda Boa Vista");

        let response = usecase(
            vec![
                never.clone(),
                used.clone(),
                other_company.clone(),
                revoked,
                connection(beto, company_id),
            ],
            directory,
        )
        .handle(
            &member(ana, company_id, false),
            request(ConnectionView::Own),
        )
        .await
        .unwrap();

        let ids: Vec<Uuid> = response
            .data
            .iter()
            .map(|entry| match entry {
                ConnectionEntry::Own(connection) => connection.id,
                ConnectionEntry::Company(_) => panic!("own view"),
            })
            .collect();
        assert_eq!(ids.len(), 3);
        assert_eq!(ids[0], used.id);
        assert!(ids.contains(&never.id) && ids.contains(&other_company.id));
        assert_eq!(response.meta.total, 3);
        assert_eq!(
            response.names.get(&company_id).map(String::as_str),
            Some("Fazenda Boa Vista")
        );
        assert_eq!(response.names.get(&elsewhere), None);
    }

    #[tokio::test]
    async fn the_own_view_keeps_removed_companies_with_their_reason() {
        let (ana, farm, merchant) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let mut stored = connection_in(
            ana,
            &[
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read),
            ],
        );
        let row = stored.companies[1].id;
        stored.remove_company(row, None, CompanyRemovalReason::Owner, None, Utc::now());

        let response = usecase(vec![stored], FakeAssistantCompanyDirectory::default())
            .handle(&member(ana, farm, false), request(ConnectionView::Own))
            .await
            .unwrap();

        let ConnectionEntry::Own(found) = &response.data[0] else {
            panic!("own view");
        };
        assert_eq!(found.companies.len(), 2);
        assert_eq!(
            found.companies[1].removed_reason,
            Some(CompanyRemovalReason::Owner)
        );
    }

    #[tokio::test]
    async fn the_owner_of_b_sees_only_his_row_and_a_count_of_the_others() {
        let (ana, farm, merchant, third) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let shared = connection_in(
            ana,
            &[
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read),
                (third, AssistantScope::Read),
            ],
        );
        let only_farm = connection(ana, farm);

        let response = usecase(
            vec![shared.clone(), only_farm],
            FakeAssistantCompanyDirectory::default(),
        )
        .handle(
            &member(Uuid::now_v7(), merchant, true),
            request(ConnectionView::Company),
        )
        .await
        .unwrap();

        assert_eq!(response.data.len(), 1);
        let ConnectionEntry::Company(found) = &response.data[0] else {
            panic!("company view");
        };
        assert_eq!(found.connection.id, shared.id);
        assert_eq!(found.other_companies, 2);
        assert_eq!(found.connection.companies.len(), 1);
        assert_eq!(found.connection.companies[0].company_id, merchant);
        assert_eq!(found.connection.companies[0].scope, AssistantScope::Read);
        assert!(response.names.is_empty());
    }

    #[tokio::test]
    async fn only_the_owner_sees_the_company_view_and_keys_have_no_own_view() {
        let usecase = ListConnectionsUseCase::new(
            Arc::new(FakeAssistantRepository::default()),
            Arc::new(FakeAssistantCompanyDirectory::default()),
        );
        let company_id = Uuid::now_v7();

        assert!(matches!(
            usecase
                .handle(
                    &restricted(company_id, &[]),
                    request(ConnectionView::Company)
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            usecase
                .handle(&integration(company_id, &[]), request(ConnectionView::Own))
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }
}
