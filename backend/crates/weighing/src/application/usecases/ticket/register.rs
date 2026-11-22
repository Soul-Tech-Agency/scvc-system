use std::str::FromStr;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::fingerprint;
use crate::application::repositories::{Registered, TicketRepository};
use crate::application::usecases::{
    accepted, decision_events, ticket_action, ticket_personal_fields, ticket_snapshot,
};
use crate::enterprise::entities::{
    DiscountCode, ParticipantCode, ProductCode, Ticket, TicketDraft, TicketFields,
};
use crate::enterprise::value_objects::Direction;
use crate::enterprise::value_objects::rules::{TICKET_CONFLICT, TICKET_CONFLICT_MESSAGE};

pub(crate) struct ProductInput {
    pub(crate) external_id: String,
    pub(crate) name: String,
}

pub(crate) struct ParticipantInput {
    pub(crate) partner_type: String,
    pub(crate) external_id: String,
    pub(crate) name: String,
}

pub(crate) struct DiscountInput {
    pub(crate) external_id: String,
    pub(crate) name: String,
    pub(crate) measured_value: Option<Decimal>,
    pub(crate) discount_percentage: Option<Decimal>,
    pub(crate) weight_kg: i32,
}

pub(crate) struct RegisterTicketRequest {
    pub(crate) scale_id: Uuid,
    pub(crate) external_id: String,
    pub(crate) scale_code: String,
    pub(crate) direction: String,
    pub(crate) tare_weight_kg: i32,
    pub(crate) gross_weight_kg: i32,
    pub(crate) first_weighing_at: DateTime<Utc>,
    pub(crate) second_weighing_at: DateTime<Utc>,
    pub(crate) tractor_plate: Option<String>,
    pub(crate) trailer_plates: Option<Vec<String>>,
    pub(crate) product: Option<ProductInput>,
    pub(crate) participants: Option<Vec<ParticipantInput>>,
    pub(crate) discounts: Option<Vec<DiscountInput>>,
    pub(crate) third_party: Option<bool>,
}

pub(crate) struct RegisterTicketResponse {
    pub(crate) data: Ticket,
    pub(crate) created: bool,
}

pub(crate) struct RegisterTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

fn draft(actor: &Actor, request: RegisterTicketRequest) -> Result<TicketDraft, DomainError> {
    let participants = request
        .participants
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            Ok(ParticipantCode {
                partner_type: PartnerType::from_str(&p.partner_type)?,
                external_id: p.external_id,
                name: p.name,
            })
        })
        .collect::<Result<_, DomainError>>()?;
    TicketDraft::new(TicketFields {
        company_id: actor.company_id(),
        scale_id: request.scale_id,
        external_id: request.external_id,
        scale_code: request.scale_code,
        direction: Direction::parse(&request.direction)?,
        tare_weight_kg: request.tare_weight_kg,
        gross_weight_kg: request.gross_weight_kg,
        first_weighing_at: request.first_weighing_at,
        second_weighing_at: request.second_weighing_at,
        tractor_plate: request.tractor_plate,
        trailer_plates: request.trailer_plates.unwrap_or_default(),
        product: request.product.map(|p| ProductCode {
            external_id: p.external_id,
            name: p.name,
        }),
        participants,
        discounts: request
            .discounts
            .unwrap_or_default()
            .into_iter()
            .map(|d| DiscountCode {
                external_id: d.external_id,
                name: d.name,
                measured_value: d.measured_value,
                discount_percentage: d.discount_percentage,
                weight_kg: d.weight_kg,
            })
            .collect(),
        third_party: request.third_party.unwrap_or(false),
    })
}

impl RegisterTicketUseCase {
    pub(crate) fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTicketRequest,
    ) -> Result<RegisterTicketResponse, UseCaseError> {
        actor.require("ticket:create")?;

        let draft = draft(actor, request)?;
        let sent = fingerprint::of_draft(&draft);
        let draft = draft.with_fingerprint(sent.clone());

        let finish_actor = actor.clone();
        let outcome = self
            .ticket_repository
            .register(
                &draft,
                Box::new(move |ticket, links| {
                    let decision = ticket.enter_stock(links);
                    let action = ticket_action(&finish_actor, "register", ticket, links)
                        .after(ticket_snapshot(ticket))
                        .personal_fields(ticket_personal_fields(ticket));
                    let events = decision_events(&finish_actor, ticket, &decision);
                    (action, events)
                }),
            )
            .await?;

        match accepted(outcome)? {
            Registered::Created(ticket) => Ok(RegisterTicketResponse {
                data: ticket,
                created: true,
            }),
            Registered::Existing(ticket)
                if ticket.deleted_at().is_none()
                    && (ticket.sent_fingerprint() == sent
                        || fingerprint::of_ticket(&ticket) == sent) =>
            {
                Ok(RegisterTicketResponse {
                    data: ticket,
                    created: false,
                })
            }
            Registered::Existing(_) => Err(UseCaseError::Conflict {
                code: TICKET_CONFLICT,
                message: TICKET_CONFLICT_MESSAGE.into(),
            }),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use chrono::TimeZone;
    use shared_kernel::events::TicketStockRequested;
    use shared_kernel::value_objects::TicketStockKind;

    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{
        integration, invalid_field, is_forbidden, not_found, owner, restricted,
    };
    use crate::enterprise::entities::scale::tests::scale;
    use crate::enterprise::entities::ticket::tests::decimal;
    use crate::enterprise::value_objects::StockStatus;

    pub(crate) fn request(scale_id: Uuid, external_id: &str) -> RegisterTicketRequest {
        RegisterTicketRequest {
            scale_id,
            external_id: external_id.into(),
            scale_code: "A-1".into(),
            direction: "inbound".into(),
            tare_weight_kg: 15000,
            gross_weight_kg: 48000,
            first_weighing_at: Utc.with_ymd_and_hms(2026, 10, 13, 17, 20, 0).unwrap(),
            second_weighing_at: Utc.with_ymd_and_hms(2026, 10, 13, 18, 5, 0).unwrap(),
            tractor_plate: Some("ABC1D23".into()),
            trailer_plates: Some(vec!["XYZ9K87".into()]),
            product: Some(ProductInput {
                external_id: "12".into(),
                name: "MILHO".into(),
            }),
            participants: Some(vec![ParticipantInput {
                partner_type: "producer".into(),
                external_id: "15".into(),
                name: "MARCO".into(),
            }]),
            discounts: Some(vec![DiscountInput {
                external_id: "1".into(),
                name: "UMIDADE".into(),
                measured_value: Some(decimal("18.0")),
                discount_percentage: Some(decimal("4.5")),
                weight_kg: 1485,
            }]),
            third_party: None,
        }
    }

    fn key(company: Uuid) -> Actor {
        integration(company, &["ticket:create"])
    }

    #[tokio::test]
    async fn creates_the_aliases_and_waits_for_the_links() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));

        let response = RegisterTicketUseCase::new(fake.clone())
            .handle(&key(company), request(scale.id(), "900"))
            .await
            .unwrap();

        assert!(response.created);
        assert_eq!(response.data.stock().status, StockStatus::AwaitingLinks);
        assert_eq!(fake.product_aliases().len(), 1);
        assert_eq!(fake.participant_aliases().len(), 1);
        assert_eq!(fake.discount_aliases().len(), 1);
        assert_eq!(response.data.sent_fingerprint().len(), 64);
        let discount = &response.data.discounts()[0];
        assert_eq!(discount.measured_value.unwrap().to_string(), "18.000");
        assert_eq!(discount.discount_percentage.unwrap().to_string(), "4.500");
        assert!(fake.event_types().is_empty());
        let action = &fake.actions()[0];
        assert_eq!(action.action, "weighing.ticket.register");
        assert_eq!(
            action.personal_fields,
            [
                "/participants/0/name",
                "/tractor_plate",
                "/trailer_plates/0"
            ]
        );
    }

    #[tokio::test]
    async fn requests_the_stock_in_the_same_transaction_when_the_links_are_complete() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        let usecase = RegisterTicketUseCase::new(fake.clone());
        usecase
            .handle(&key(company), request(scale.id(), "1"))
            .await
            .unwrap();
        let (product, producer) = (Uuid::now_v7(), Uuid::now_v7());
        fake.link_product("12", Some(product));
        fake.link_participant(PartnerType::Producer, Some(producer), false);

        let ticket = usecase
            .handle(&key(company), request(scale.id(), "2"))
            .await
            .unwrap()
            .data;

        assert_eq!(ticket.stock().status, StockStatus::Requested);
        let event: TicketStockRequested = fake.events()[0].decode().unwrap();
        assert_eq!(event.ticket_id, ticket.id());
        assert_eq!(event.kind, TicketStockKind::Entry);
        assert_eq!(event.product_id, product);
        assert_eq!(event.owner_id, Some(producer));
        assert_eq!(event.quantity_grams, 33_000_000);
        assert_eq!(fake.actions()[1].subject_ids, vec![producer]);
    }

    #[tokio::test]
    async fn skips_a_ticket_without_product() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        let mut request = request(scale.id(), "900");
        request.product = None;
        request.participants = None;
        request.discounts = None;
        request.trailer_plates = None;

        let ticket = RegisterTicketUseCase::new(fake.clone())
            .handle(&key(company), request)
            .await
            .unwrap()
            .data;

        assert_eq!(ticket.stock().status, StockStatus::Skipped);
        assert!(ticket.trailer_plates().is_empty());
    }

    #[tokio::test]
    async fn skips_a_third_party_ticket_even_with_its_links_complete() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        let usecase = RegisterTicketUseCase::new(fake.clone());
        usecase
            .handle(&key(company), request(scale.id(), "1"))
            .await
            .unwrap();
        fake.link_product("12", Some(Uuid::now_v7()));
        fake.link_participant(PartnerType::Producer, Some(Uuid::now_v7()), false);
        let mut request = request(scale.id(), "900");
        request.third_party = Some(true);

        let ticket = usecase.handle(&key(company), request).await.unwrap().data;

        assert!(ticket.third_party());
        assert_eq!(ticket.stock().status, StockStatus::Skipped);
        assert!(fake.events().is_empty());
    }

    #[tokio::test]
    async fn a_resend_with_the_same_data_returns_the_ticket_as_it_is_now() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        let usecase = RegisterTicketUseCase::new(fake.clone());
        let first = usecase
            .handle(&key(company), request(scale.id(), "900"))
            .await
            .unwrap()
            .data;
        let mut resend = request(scale.id(), " 900 ");
        resend.tractor_plate = Some("abc-1d23".into());
        resend.discounts.as_mut().unwrap()[0].measured_value = Some(decimal("18.000"));

        let again = usecase.handle(&key(company), resend).await.unwrap();

        assert!(!again.created);
        assert_eq!(again.data.id(), first.id());
        assert_eq!(fake.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_resend_with_other_data_or_of_a_removed_ticket_is_a_conflict() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        let usecase = RegisterTicketUseCase::new(fake.clone());
        let first = usecase
            .handle(&key(company), request(scale.id(), "900"))
            .await
            .unwrap()
            .data;
        let mut other = request(scale.id(), "900");
        other.gross_weight_kg += 10;

        let changed = usecase.handle(&key(company), other).await;
        fake.set_status(first.id(), |t| t.remove().unwrap());
        let removed = usecase
            .handle(&key(company), request(scale.id(), "900"))
            .await;

        for result in [changed, removed] {
            assert!(matches!(
                result,
                Err(UseCaseError::Conflict {
                    code: "ticket_conflict",
                    ..
                })
            ));
        }
        assert_eq!(fake.actions().len(), 1);
    }

    #[tokio::test]
    async fn rejects_a_scale_of_another_company_or_removed() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let other = fake.add_scale(scale(Uuid::now_v7()));
        let mut removed = scale(company);
        removed.remove();
        fake.add_scale(removed.clone());
        let usecase = RegisterTicketUseCase::new(fake.clone());

        for scale_id in [other.id(), removed.id()] {
            let result = usecase
                .handle(&key(company), request(scale_id, "900"))
                .await;
            assert_eq!(not_found(&result), Some("scale"));
        }
    }

    #[tokio::test]
    async fn rejects_bad_values_and_a_missing_permission() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        let usecase = RegisterTicketUseCase::new(fake.clone());
        let mut direction = request(scale.id(), "2");
        direction.direction = "in".into();
        let mut partner_type = request(scale.id(), "3");
        partner_type.participants.as_mut().unwrap()[0].partner_type = "owner".into();
        let mut false_third_party = request(scale.id(), "4");
        false_third_party.third_party = Some(false);

        let direction = usecase.handle(&key(company), direction).await;
        let partner_type = usecase.handle(&key(company), partner_type).await;
        let forbidden = usecase
            .handle(
                &restricted(company, &["ticket:read"]),
                request(scale.id(), "5"),
            )
            .await;

        assert_eq!(invalid_field(&direction), Some("direction"));
        assert_eq!(invalid_field(&partner_type), Some("partner_type"));
        assert!(is_forbidden(&forbidden));
        assert!(
            usecase
                .handle(&owner(company), false_third_party)
                .await
                .is_ok()
        );
    }
}
