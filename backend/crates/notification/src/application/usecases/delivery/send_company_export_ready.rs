use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{A_USER, Outgoing, deliver, require_system};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::RecipientDirectory;
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::content::Content;

pub struct SendCompanyExportReadyRequest {
    pub company_name: String,
    pub requested_by: Uuid,
    pub owner_ids: Vec<Uuid>,
    pub expires_at: DateTime<Utc>,
    pub owners_can_download: bool,
    pub inbox: InboxEntry,
}

pub struct SendCompanyExportReadyResponse {
    pub data: Vec<Delivery>,
}

pub struct SendCompanyExportReadyUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl SendCompanyExportReadyUseCase {
    pub fn new(
        delivery_repository: Arc<dyn DeliveryRepository>,
        recipient_directory: Arc<dyn RecipientDirectory>,
        message_gateway: Arc<dyn MessageGateway>,
        app_name: String,
    ) -> Self {
        Self {
            delivery_repository,
            recipient_directory,
            message_gateway,
            app_name,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: SendCompanyExportReadyRequest,
    ) -> Result<SendCompanyExportReadyResponse, UseCaseError> {
        require_system(caller)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendCompanyExportReadyResponse { data: Vec::new() });
        }

        let ids: Vec<Uuid> = std::iter::once(request.requested_by)
            .chain(request.owner_ids.iter().copied())
            .collect();
        let users = self.recipient_directory.users(&ids).await?;
        let requester = users
            .iter()
            .find(|user| user.user_id == request.requested_by);
        let other_owners: Vec<_> = request
            .owner_ids
            .iter()
            .filter(|owner_id| **owner_id != request.requested_by)
            .filter_map(|owner_id| users.iter().find(|user| user.user_id == *owner_id))
            .collect();

        let mut outgoing = Vec::new();
        if let Some(requester) = requester {
            outgoing.extend(Outgoing::by_email_and_whatsapp(
                requester,
                Content::CompanyExportReady {
                    company_name: request.company_name.clone(),
                    expires_at: request.expires_at,
                },
            ));
        }
        if !other_owners.is_empty() {
            let content = Content::CompanyPurgedNotice {
                company_name: request.company_name,
                requester_name: requester
                    .map_or_else(|| A_USER.to_string(), |requester| requester.name.clone()),
                expires_at: request.owners_can_download.then_some(request.expires_at),
            };
            outgoing.extend(
                other_owners
                    .into_iter()
                    .flat_map(|owner| Outgoing::by_email_and_whatsapp(owner, content.clone())),
            );
        }

        let deliveries = deliver(
            caller,
            self.delivery_repository.as_ref(),
            self.message_gateway.as_ref(),
            &self.app_name,
            &request.inbox,
            outgoing,
        )
        .await?;

        Ok(SendCompanyExportReadyResponse { data: deliveries })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::ports::recipient_directory::Recipient;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{APP_NAME, ana, bruno, carla, inbox};
    use crate::enterprise::value_objects::delivery::template::Template;

    struct Setup {
        repository: Arc<FakeDeliveryRepository>,
        gateway: Arc<FakeMessageGateway>,
        usecase: SendCompanyExportReadyUseCase,
    }

    fn setup(users: Vec<Recipient>) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendCompanyExportReadyUseCase::new(
            repository.clone(),
            Arc::new(FakeRecipientDirectory::default().with_users(users)),
            gateway.clone(),
            APP_NAME.to_string(),
        );
        Setup {
            repository,
            gateway,
            usecase,
        }
    }

    fn request(requested_by: Uuid, owner_ids: Vec<Uuid>) -> SendCompanyExportReadyRequest {
        SendCompanyExportReadyRequest {
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by,
            owner_ids,
            expires_at: Utc.with_ymd_and_hms(2026, 11, 15, 2, 0, 0).unwrap(),
            owners_can_download: true,
            inbox: inbox("notification.CompanyExportReady"),
        }
    }

    #[tokio::test]
    async fn the_requester_gets_the_export_and_the_other_owners_the_purge_notice() {
        let (ana, bruno, carla) = (ana(), bruno(), carla());
        let setup = setup(vec![ana.clone(), bruno.clone(), carla.clone()]);

        let deliveries = setup
            .usecase
            .handle(
                &Caller::system(None),
                request(ana.user_id, vec![ana.user_id, bruno.user_id]),
            )
            .await
            .unwrap()
            .data;

        let sent = setup.gateway.sent();
        let summary: Vec<(Template, &str)> = sent
            .iter()
            .map(|message| (message.template, message.destination.as_str()))
            .collect();
        assert_eq!(
            summary,
            [
                (Template::CompanyExportReady, "ana@example.com"),
                (Template::CompanyExportReady, "+5514999999999"),
                (Template::CompanyPurgedNotice, "bruno@example.com"),
                (Template::CompanyPurgedNotice, "+5514988888888"),
            ]
        );
        assert_eq!(
            sent[0].body,
            "A companhia Fazenda Santa Rita foi apagada do Safra. Os dados dela estão em um arquivo .zip que você pode baixar no Safra até 14/11/2026. Guarde os XMLs das notas fiscais por 5 anos: é uma obrigação legal da empresa."
        );
        assert_eq!(
            sent[2].body,
            "A companhia Fazenda Santa Rita foi apagada do Safra a pedido de Ana. O arquivo com os dados dela fica disponível para você baixar por 30 dias, até 14/11/2026."
        );
        assert_eq!(deliveries.len(), 4);
        assert!(
            setup
                .repository
                .actions()
                .iter()
                .all(|action| action.company_id.is_none())
        );
    }

    #[tokio::test]
    async fn an_export_only_the_requester_can_download_does_not_offer_the_file_to_the_owners() {
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(vec![ana.clone(), bruno.clone()]);
        let request = SendCompanyExportReadyRequest {
            owners_can_download: false,
            ..request(ana.user_id, vec![ana.user_id, bruno.user_id])
        };

        setup
            .usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert_eq!(
            setup.gateway.sent()[2].body,
            "A companhia Fazenda Santa Rita foi apagada do Safra a pedido de Ana. O arquivo com os dados dela ficou com quem pediu."
        );
    }

    #[tokio::test]
    async fn an_owner_who_no_longer_exists_gets_nothing() {
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(vec![ana.clone()]);

        setup
            .usecase
            .handle(
                &Caller::system(None),
                request(ana.user_id, vec![ana.user_id, bruno.user_id]),
            )
            .await
            .unwrap();

        assert_eq!(setup.gateway.sent().len(), 2);
    }

    #[tokio::test]
    async fn a_requester_who_no_longer_exists_is_named_as_a_user_to_the_other_owners() {
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(vec![bruno.clone()]);
        let request = request(ana.user_id, vec![ana.user_id, bruno.user_id]);
        let entry = request.inbox;

        setup
            .usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(
            sent[0].body,
            "A companhia Fazenda Santa Rita foi apagada do Safra a pedido de um usuário da empresa. O arquivo com os dados dela fica disponível para você baixar por 30 dias, até 14/11/2026."
        );
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn with_nobody_left_records_only_the_inbox_entry() {
        let setup = setup(Vec::new());
        let ana_id = Uuid::now_v7();
        let request = request(ana_id, vec![ana_id]);
        let entry = request.inbox;

        setup
            .usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn an_event_already_in_the_inbox_sends_nothing() {
        let ana = ana();
        let setup = setup(vec![ana.clone()]);
        let first = request(ana.user_id, vec![ana.user_id]);
        let again = SendCompanyExportReadyRequest {
            inbox: first.inbox,
            ..request(ana.user_id, vec![ana.user_id])
        };
        setup
            .usecase
            .handle(&Caller::system(None), first)
            .await
            .unwrap();

        setup
            .usecase
            .handle(&Caller::system(None), again)
            .await
            .unwrap();

        assert_eq!(setup.gateway.sent().len(), 2);
    }

    #[tokio::test]
    async fn the_requester_gets_the_export_even_when_missing_from_the_owner_list() {
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(vec![ana.clone(), bruno.clone()]);

        setup
            .usecase
            .handle(
                &Caller::system(None),
                request(ana.user_id, vec![bruno.user_id]),
            )
            .await
            .unwrap();

        let summary: Vec<(Template, String)> = setup
            .gateway
            .sent()
            .into_iter()
            .map(|message| (message.template, message.destination))
            .collect();
        assert_eq!(
            summary,
            [
                (Template::CompanyExportReady, "ana@example.com".to_string()),
                (Template::CompanyExportReady, "+5514999999999".to_string()),
                (
                    Template::CompanyPurgedNotice,
                    "bruno@example.com".to_string()
                ),
                (Template::CompanyPurgedNotice, "+5514988888888".to_string()),
            ]
        );
    }

    #[tokio::test]
    async fn an_owner_listed_twice_gets_one_notice_per_channel() {
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(vec![ana.clone(), bruno.clone()]);

        let deliveries = setup
            .usecase
            .handle(
                &Caller::system(None),
                request(
                    ana.user_id,
                    vec![ana.user_id, bruno.user_id, bruno.user_id, ana.user_id],
                ),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(deliveries.len(), 4);
        assert_eq!(setup.gateway.sent().len(), 4);
    }

    #[tokio::test]
    async fn a_requester_who_is_the_only_owner_gets_no_purge_notice() {
        let ana = ana();
        let setup = setup(vec![ana.clone()]);

        setup
            .usecase
            .handle(
                &Caller::system(None),
                request(ana.user_id, vec![ana.user_id]),
            )
            .await
            .unwrap();

        assert!(
            setup
                .gateway
                .sent()
                .iter()
                .all(|message| message.template == Template::CompanyExportReady)
        );
    }

    #[tokio::test]
    async fn a_requester_who_no_longer_exists_without_other_owners_still_records_the_inbox_entry() {
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(vec![bruno.clone()]);
        let request = request(ana.user_id, vec![ana.user_id]);
        let entry = request.inbox;

        setup
            .usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn only_the_system_sends_it() {
        let ana = ana();
        let setup = setup(vec![ana.clone()]);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &Caller::new(None, CallerKind::User(ana.user_id)),
                    request(ana.user_id, vec![ana.user_id]),
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
