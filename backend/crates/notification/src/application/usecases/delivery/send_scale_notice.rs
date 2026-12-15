use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::{InboxEntry, ScaleReviewKind};
use shared_kernel::value_objects::Channel;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Outgoing, deliver, owners, require_system, responsible_or_owners};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::{Recipient, RecipientDirectory};
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::content::Content;

pub enum ScaleNotice {
    ToReview {
        kind: ScaleReviewKind,
        scale_name: String,
        responsible_user_id: Uuid,
        scale_code: String,
    },
    AutoReversalCapReached {
        scale_name: String,
        daily_cap: i64,
    },
    AutoReversalsSummarized {
        scale_name: String,
        responsible_user_id: Uuid,
        day: NaiveDate,
        ticket_count: i64,
        scale_codes: Vec<String>,
    },
}

pub struct SendScaleNoticeRequest {
    pub notice: ScaleNotice,
    pub inbox: InboxEntry,
}

pub struct SendScaleNoticeResponse {
    pub data: Vec<Delivery>,
}

pub struct SendScaleNoticeUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl SendScaleNoticeUseCase {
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
        actor: &Actor,
        request: SendScaleNoticeRequest,
    ) -> Result<SendScaleNoticeResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendScaleNoticeResponse { data: Vec::new() });
        }

        let members = self.recipient_directory.members(actor.company_id()).await?;
        let (recipients, content): (Vec<&Recipient>, Content) = match request.notice {
            ScaleNotice::ToReview {
                kind,
                scale_name,
                responsible_user_id,
                scale_code,
            } => (
                responsible_or_owners(&members, responsible_user_id),
                match kind {
                    ScaleReviewKind::Removal => Content::TicketRemovedAtScale {
                        scale_name,
                        scale_code,
                    },
                    ScaleReviewKind::Change => Content::TicketChangedAtScale {
                        scale_name,
                        scale_code,
                    },
                },
            ),
            ScaleNotice::AutoReversalCapReached {
                scale_name,
                daily_cap,
            } => (
                owners(&members).collect(),
                Content::ScaleAutoReversalCapReached {
                    scale_name,
                    daily_cap,
                },
            ),
            ScaleNotice::AutoReversalsSummarized {
                scale_name,
                responsible_user_id,
                day,
                ticket_count,
                scale_codes,
            } => (
                responsible_or_owners(&members, responsible_user_id),
                Content::ScaleAutoReversalsSummary {
                    scale_name,
                    day,
                    ticket_count,
                    scale_codes,
                },
            ),
        };
        content.render(Channel::WhatsApp, &self.app_name)?;
        let outgoing = recipients
            .into_iter()
            .filter_map(|recipient| Outgoing::by_whatsapp(recipient, content.clone()))
            .collect();

        let deliveries = deliver(
            actor,
            self.delivery_repository.as_ref(),
            self.message_gateway.as_ref(),
            &self.app_name,
            &request.inbox,
            outgoing,
        )
        .await?;

        Ok(SendScaleNoticeResponse { data: deliveries })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{
        APP_NAME, ana, bruno, carla, inbox, member, owner, user_actor,
    };
    use crate::enterprise::value_objects::delivery::template::Template;

    struct Setup {
        repository: Arc<FakeDeliveryRepository>,
        gateway: Arc<FakeMessageGateway>,
        usecase: SendScaleNoticeUseCase,
    }

    fn setup(directory: FakeRecipientDirectory) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendScaleNoticeUseCase::new(
            repository.clone(),
            Arc::new(directory),
            gateway.clone(),
            APP_NAME.to_string(),
        );
        Setup {
            repository,
            gateway,
            usecase,
        }
    }

    fn to_review(responsible_user_id: Uuid) -> SendScaleNoticeRequest {
        SendScaleNoticeRequest {
            notice: ScaleNotice::ToReview {
                kind: ScaleReviewKind::Removal,
                scale_name: "Entrada".to_string(),
                responsible_user_id,
                scale_code: "1148".to_string(),
            },
            inbox: inbox("notification.TicketScaleRemovalToReview"),
        }
    }

    fn cap_reached(daily_cap: i64) -> SendScaleNoticeRequest {
        SendScaleNoticeRequest {
            notice: ScaleNotice::AutoReversalCapReached {
                scale_name: "Entrada".to_string(),
                daily_cap,
            },
            inbox: inbox("notification.ScaleAutoReversalCapReached"),
        }
    }

    fn summarized(responsible_user_id: Uuid) -> SendScaleNoticeRequest {
        SendScaleNoticeRequest {
            notice: ScaleNotice::AutoReversalsSummarized {
                scale_name: "Entrada".to_string(),
                responsible_user_id,
                day: NaiveDate::from_ymd_opt(2026, 12, 13).unwrap(),
                ticket_count: 2,
                scale_codes: vec!["1148".to_string(), "1149".to_string()],
            },
            inbox: inbox("notification.ScaleAutoReversalsSummarized"),
        }
    }

    fn destinations(setup: &Setup) -> Vec<String> {
        setup
            .gateway
            .sent()
            .into_iter()
            .map(|message| message.destination)
            .collect()
    }

    #[tokio::test]
    async fn a_removal_to_review_goes_to_the_scale_responsible_by_whatsapp() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno), member(&ana)]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), to_review(ana.user_id))
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514999999999");
        assert_eq!(sent[0].template, Template::TicketRemovedAtScale);
        assert_eq!(
            sent[0].body,
            "O ticket 1148 da balança Entrada foi excluído na balança e precisa de revisão em Balança: para revisar."
        );
    }

    #[tokio::test]
    async fn a_removal_to_review_goes_to_the_owners_when_the_responsible_cannot_get_it() {
        let company_id = Uuid::now_v7();
        let (mut ana, bruno, carla) = (ana(), bruno(), carla());
        ana.phone_proven = false;
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno), owner(&carla), member(&ana)]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), to_review(ana.user_id))
            .await
            .unwrap();

        assert_eq!(destinations(&setup), ["+5514988888888", "+5514977777777"]);
    }

    #[tokio::test]
    async fn the_cap_reached_goes_only_to_the_owners() {
        let company_id = Uuid::now_v7();
        let (ana, bruno, carla) = (ana(), bruno(), carla());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno), owner(&carla), member(&ana)]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), cap_reached(3))
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(destinations(&setup), ["+5514988888888", "+5514977777777"]);
        assert_eq!(sent[0].template, Template::ScaleAutoReversalCapReached);
        assert_eq!(
            sent[0].body,
            "A balança Entrada atingiu o limite de 3 estornos automáticos nas últimas 24 horas. Os próximos tickets excluídos ou alterados nesta balança vão para revisão em Balança: para revisar."
        );
    }

    #[tokio::test]
    async fn the_daily_summary_goes_to_the_scale_responsible() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno), member(&ana)]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), summarized(ana.user_id))
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(destinations(&setup), ["+5514999999999"]);
        assert_eq!(sent[0].template, Template::ScaleAutoReversalsSummary);
        assert_eq!(
            sent[0].body,
            "Ontem, 13/12, 2 tickets da balança Entrada foram estornados automaticamente porque foram excluídos na balança: 1148, 1149. Veja em Tickets, no filtro «Excluídos na balança»."
        );
    }

    #[tokio::test]
    async fn the_daily_summary_goes_to_the_owners_when_the_responsible_cannot_get_it() {
        let company_id = Uuid::now_v7();
        let (mut ana, bruno, carla) = (ana(), bruno(), carla());
        ana.phone_proven = false;
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno), owner(&carla), member(&ana)]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), summarized(ana.user_id))
            .await
            .unwrap();

        assert_eq!(destinations(&setup), ["+5514988888888", "+5514977777777"]);
    }

    #[tokio::test]
    async fn the_daily_summary_goes_to_the_owners_when_the_responsible_left_the_company() {
        let company_id = Uuid::now_v7();
        let bruno = bruno();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&bruno)]));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), summarized(Uuid::now_v7()))
            .await
            .unwrap();

        assert_eq!(destinations(&setup), ["+5514988888888"]);
    }

    #[tokio::test]
    async fn an_event_already_handled_sends_nothing() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]));
        let first = to_review(ana.user_id);
        let again = SendScaleNoticeRequest {
            inbox: first.inbox,
            ..to_review(ana.user_id)
        };
        let actor = Actor::system(None, company_id);

        setup.usecase.handle(&actor, first).await.unwrap();
        let deliveries = setup.usecase.handle(&actor, again).await.unwrap().data;

        assert!(deliveries.is_empty());
        assert_eq!(setup.gateway.sent().len(), 1);
    }

    #[tokio::test]
    async fn an_invalid_notice_sends_nothing() {
        let company_id = Uuid::now_v7();
        let bruno = bruno();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&bruno)]));
        let request = cap_reached(0);
        let entry = request.inbox;

        let result = setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await;

        assert!(matches!(result, Err(UseCaseError::Domain(_))));
        assert!(setup.gateway.sent().is_empty());
        assert!(!setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn only_the_system_sends_scale_notices() {
        let company_id = Uuid::now_v7();
        let setup = setup(FakeRecipientDirectory::default());

        assert!(matches!(
            setup
                .usecase
                .handle(&user_actor(company_id), to_review(Uuid::now_v7()))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
