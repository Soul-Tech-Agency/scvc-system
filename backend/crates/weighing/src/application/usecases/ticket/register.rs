use std::sync::Arc;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{
    TicketAliasMap, TicketLabels, TicketSources, personal_fields, stock_requested, ticket_json,
};
use crate::application::repositories::traits::ticket_repository::{
    Admission, TicketAliases, TicketRepository,
};
use crate::application::usecases::conflict;
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::entities::product_alias::ProductAlias;
use crate::enterprise::entities::ticket::{
    Discount, Participant, Ticket, TicketDraft, TicketProduct,
};
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::ticket_import::{
    CodeDraft, DiscountDraft, ImportDraft, ParticipantDraft, TicketImport,
};

const RESENT_WITH_OTHER_DATA: &str = "A balança já enviou este ticket com outros dados. Um ticket enviado errado é corrigido no sistema.";
const RESENT_AFTER_REMOVAL: &str =
    "Este ticket foi removido do sistema e não pode ser recebido de novo.";

pub struct ImportedCodeRequest {
    pub external_id: String,
    pub name: String,
}

pub struct ImportedParticipantRequest {
    pub partner_type: String,
    pub external_id: String,
    pub name: String,
}

pub struct ImportedDiscountRequest {
    pub external_id: String,
    pub name: String,
    pub measured_value: Option<Decimal>,
    pub discount_percentage: Option<Decimal>,
    pub weight_kg: Decimal,
}

pub struct RegisterTicketRequest {
    pub scale_id: Uuid,
    pub external_id: String,
    pub scale_code: String,
    pub direction: String,
    pub tare_weight_kg: i32,
    pub gross_weight_kg: i32,
    pub first_weighing_at: DateTime<Utc>,
    pub second_weighing_at: DateTime<Utc>,
    pub tractor_plate: Option<String>,
    pub trailer_plates: Vec<String>,
    pub product: Option<ImportedCodeRequest>,
    pub participants: Vec<ImportedParticipantRequest>,
    pub discounts: Vec<ImportedDiscountRequest>,
    pub third_party: bool,
}

pub struct RegisterTicketResponse {
    pub data: Ticket,
    pub created: bool,
    pub labels: TicketLabels,
}

pub struct RegisterTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

fn draft(request: RegisterTicketRequest) -> Result<ImportDraft, DomainError> {
    Ok(ImportDraft {
        scale_id: request.scale_id,
        external_id: request.external_id,
        scale_code: request.scale_code,
        direction: request.direction.parse::<Direction>()?,
        tare_weight_kg: request.tare_weight_kg,
        gross_weight_kg: request.gross_weight_kg,
        first_weighing_at: request.first_weighing_at,
        second_weighing_at: request.second_weighing_at,
        tractor_plate: request.tractor_plate,
        trailer_plates: request.trailer_plates,
        product: request.product.map(|product| CodeDraft {
            external_id: product.external_id,
            name: product.name,
        }),
        participants: request
            .participants
            .into_iter()
            .map(|participant| {
                Ok(ParticipantDraft {
                    partner_type: participant.partner_type.parse::<PartnerType>()?,
                    external_id: participant.external_id,
                    name: participant.name,
                })
            })
            .collect::<Result<_, DomainError>>()?,
        discounts: request
            .discounts
            .into_iter()
            .map(|discount| DiscountDraft {
                external_id: discount.external_id,
                name: discount.name,
                measured_value: discount.measured_value,
                discount_percentage: discount.discount_percentage,
                weight_kg: discount.weight_kg,
            })
            .collect(),
        third_party: request.third_party,
    })
}

fn candidates(company_id: Uuid, import: &TicketImport) -> Result<TicketAliases, DomainError> {
    let scale_id = import.scale_id();
    Ok(TicketAliases {
        product: import
            .product()
            .map(|product| {
                ProductAlias::new(company_id, scale_id, product.external_id(), product.name())
            })
            .transpose()?,
        participants: import
            .participants()
            .iter()
            .map(|participant| {
                ParticipantAlias::new(
                    company_id,
                    scale_id,
                    participant.partner_type(),
                    participant.external_id(),
                    participant.name(),
                )
            })
            .collect::<Result<_, _>>()?,
        discounts: import
            .discounts()
            .iter()
            .map(|discount| {
                DiscountAlias::new(
                    company_id,
                    scale_id,
                    discount.external_id(),
                    discount.name(),
                )
            })
            .collect::<Result<_, _>>()?,
    })
}

fn admit(
    actor: &Actor,
    import: &TicketImport,
    fingerprint: &str,
    aliases: &TicketAliases,
) -> Result<Admission, DomainError> {
    let missing = || DomainError::Invalid {
        field: "aliases",
        message: "Um código da balança não foi encontrado.".to_string(),
    };
    let product = import
        .product()
        .map(|product| {
            let alias = aliases.product(product.external_id()).ok_or_else(missing)?;
            TicketProduct::new(product.name(), alias.id())
        })
        .transpose()?;
    let participants = import
        .participants()
        .iter()
        .map(|participant| {
            let alias = aliases
                .participant(participant.partner_type(), participant.external_id())
                .ok_or_else(missing)?;
            Participant::new(participant.partner_type(), participant.name(), alias.id())
        })
        .collect::<Result<_, _>>()?;
    let discounts = import
        .discounts()
        .iter()
        .map(|discount| {
            let alias = aliases
                .discount(discount.external_id())
                .ok_or_else(missing)?;
            Discount::new(
                discount.name(),
                alias.id(),
                discount.measured_value().map(|value| value.value()),
                discount.discount_percentage().map(|value| value.value()),
                discount.weight(),
            )
        })
        .collect::<Result<_, _>>()?;
    let mut ticket = Ticket::new(TicketDraft {
        company_id: actor.company_id(),
        scale_id: import.scale_id(),
        external_id: import.external_id().to_string(),
        scale_code: import.scale_code().to_string(),
        direction: import.direction(),
        tare_weight_kg: import.tare_weight_kg(),
        gross_weight_kg: import.gross_weight_kg(),
        first_weighing_at: import.first_weighing_at(),
        second_weighing_at: import.second_weighing_at(),
        tractor_plate: import.tractor_plate().cloned(),
        trailer_plates: import.trailer_plates().to_vec(),
        product,
        participants,
        discounts,
        third_party: import.third_party(),
        sent_fingerprint: fingerprint.to_string(),
    })?;
    let map = TicketAliasMap::from_aliases(aliases);
    let request = ticket.admit(&map.links(&ticket));
    let events = request
        .map(|request| stock_requested(actor, &ticket, request))
        .into_iter()
        .collect();
    let action = ActionPerformed::new(actor, "weighing.ticket.register", "ticket", ticket.id())
        .after(ticket_json(&ticket))
        .personal_fields(personal_fields(&[&ticket]))
        .subject_ids(map.partner_ids(&ticket));
    Ok(Admission {
        ticket,
        action,
        events,
    })
}

fn current_import(ticket: &Ticket, aliases: &TicketAliasMap) -> Option<TicketImport> {
    let product = match ticket.product() {
        Some(product) => Some(CodeDraft {
            external_id: aliases
                .product(product.alias_id())?
                .external_id()
                .to_string(),
            name: product.name().unwrap_or_default().to_string(),
        }),
        None => None,
    };
    let participants = ticket
        .participants()
        .iter()
        .map(|participant| {
            Some(ParticipantDraft {
                partner_type: participant.partner_type(),
                external_id: aliases
                    .participant(participant.alias_id())?
                    .external_id()
                    .to_string(),
                name: participant.name().unwrap_or_default().to_string(),
            })
        })
        .collect::<Option<_>>()?;
    let discounts = ticket
        .discounts()
        .iter()
        .map(|discount| {
            Some(DiscountDraft {
                external_id: aliases
                    .discount(discount.alias_id())?
                    .external_id()
                    .to_string(),
                name: discount.name().unwrap_or_default().to_string(),
                measured_value: discount.measured_value(),
                discount_percentage: discount.discount_percentage(),
                weight_kg: discount.weight_kg(),
            })
        })
        .collect::<Option<_>>()?;
    TicketImport::new(ImportDraft {
        scale_id: ticket.scale_id(),
        external_id: ticket.external_id().to_string(),
        scale_code: ticket.scale_code().to_string(),
        direction: ticket.direction(),
        tare_weight_kg: ticket.tare_weight_kg(),
        gross_weight_kg: ticket.gross_weight_kg(),
        first_weighing_at: ticket.first_weighing_at(),
        second_weighing_at: ticket.second_weighing_at(),
        tractor_plate: ticket
            .tractor_plate()
            .map(|plate| plate.as_str().to_string()),
        trailer_plates: ticket
            .trailer_plates()
            .iter()
            .map(|plate: &Plate| plate.as_str().to_string())
            .collect(),
        product,
        participants,
        discounts,
        third_party: ticket.third_party(),
    })
    .ok()
}

impl RegisterTicketUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTicketRequest,
    ) -> Result<RegisterTicketResponse, UseCaseError> {
        actor.require("ticket:create")?;

        let import = TicketImport::new(draft(request)?)?;
        let company_id = actor.company_id();
        self.sources
            .scales
            .find_by_id(company_id, import.scale_id())
            .await?
            .ok_or(UseCaseError::NotFound("scale"))?;

        if let Some(existing) = self.existing(company_id, &import).await? {
            return self
                .respond(self.resend(existing, &import).await?, false)
                .await;
        }

        let candidates = candidates(company_id, &import)?;
        let fingerprint = import.fingerprint();
        let admission = |aliases: &TicketAliases| admit(actor, &import, &fingerprint, aliases);
        match self
            .ticket_repository
            .register(&candidates, &admission)
            .await
        {
            Ok(ticket) => self.respond(ticket, true).await,
            Err(RepositoryError::Conflict(constraint)) => {
                match self.existing(company_id, &import).await? {
                    Some(existing) => {
                        self.respond(self.resend(existing, &import).await?, false)
                            .await
                    }
                    None => Err(RepositoryError::Conflict(constraint).into()),
                }
            }
            Err(error) => Err(error.into()),
        }
    }

    async fn existing(
        &self,
        company_id: Uuid,
        import: &TicketImport,
    ) -> Result<Option<Ticket>, UseCaseError> {
        Ok(self
            .ticket_repository
            .find_by_external_id(company_id, import.scale_id(), import.external_id())
            .await?)
    }

    async fn resend(&self, ticket: Ticket, import: &TicketImport) -> Result<Ticket, UseCaseError> {
        if ticket.is_removed() {
            return Err(conflict("ticket_conflict", RESENT_AFTER_REMOVAL));
        }
        let fingerprint = import.fingerprint();
        if ticket.sent_fingerprint() == fingerprint {
            return Ok(ticket);
        }
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, ticket.company_id(), &[&ticket]).await?;
        match current_import(&ticket, &aliases) {
            Some(current) if current.fingerprint() == fingerprint => Ok(ticket),
            _ => Err(conflict("ticket_conflict", RESENT_WITH_OTHER_DATA)),
        }
    }

    async fn respond(
        &self,
        ticket: Ticket,
        created: bool,
    ) -> Result<RegisterTicketResponse, UseCaseError> {
        let labels = TicketLabels::load(&self.sources, ticket.company_id(), &[&ticket]).await?;
        Ok(RegisterTicketResponse {
            data: ticket,
            created,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::TicketStockRequested;
    use shared_kernel::value_objects::TicketStockKind;

    use super::*;
    use crate::application::usecases::fixtures::{
        World, decimal, integration, member, moment, owner,
    };
    use crate::application::usecases::ticket::update::{UpdateTicketRequest, UpdateTicketUseCase};
    use crate::enterprise::value_objects::participant_link::ParticipantLink;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> RegisterTicketUseCase {
        RegisterTicketUseCase::new(world.store.clone(), world.sources())
    }

    fn scale_key(world: &World) -> Actor {
        integration(world.company_id, &["ticket:create"])
    }

    #[tokio::test]
    async fn a_linked_ticket_is_requested_in_the_stock_with_its_final_weight() {
        let world = World::new().linked();

        let response = usecase(&world)
            .handle(&scale_key(&world), world.request())
            .await
            .unwrap();

        let ticket = response.data;
        assert!(response.created);
        assert_eq!(ticket.stock().status(), StockStatus::Requested);
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].ticket_id, ticket.id());
        assert_eq!(requested[0].kind, TicketStockKind::Entry);
        assert_eq!(requested[0].product_id, world.soybean);
        assert_eq!(requested[0].owner_id, Some(world.marco));
        assert_eq!(requested[0].harvest_id, None);
        assert_eq!(requested[0].quantity_grams, 17_460_000);
        assert_eq!(requested[0].occurred_at, ticket.second_weighing_at());
        assert_eq!(ticket.stock().weight_grams(), Some(17_460_000));
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.register");
        assert_eq!(action.subject_ids, [world.marco]);
        assert!(
            action
                .personal_fields
                .contains(&"/tractor_plate".to_string())
        );
    }

    #[tokio::test]
    async fn an_outbound_ticket_of_the_company_own_grain_has_no_owner_and_names_its_buyer() {
        let world = World::new().linked();
        let producer = world.alias_of(PartnerType::Producer, "15");
        world
            .store
            .update_participant_alias(producer.id(), |alias| {
                alias.relink(ParticipantLink::OwnStock).unwrap()
            });
        let mut customer = ParticipantAlias::new(
            world.company_id,
            world.scale.id(),
            PartnerType::Customer,
            "40",
            Some("Cerealista Beta"),
        )
        .unwrap();
        customer
            .relink(ParticipantLink::Partner(world.joao))
            .unwrap();
        world.store.add_participant_alias(customer);
        let mut request = world.request();
        request.direction = "outbound".to_string();
        request.participants.push(ImportedParticipantRequest {
            partner_type: "customer".to_string(),
            external_id: "40".to_string(),
            name: "Cerealista Beta".to_string(),
        });

        world.import_request(request).await;

        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested[0].kind, TicketStockKind::Exit);
        assert_eq!(requested[0].owner_id, None);
        assert_eq!(requested[0].counterparty_id, Some(world.joao));
    }

    #[tokio::test]
    async fn codes_never_seen_become_aliases_and_the_ticket_waits_for_links() {
        let world = World::new();

        let ticket = world.import(&owner(world.company_id)).await;

        assert_eq!(ticket.stock().status(), StockStatus::AwaitingLinks);
        assert!(world.store.published::<TicketStockRequested>().is_empty());
        assert_eq!(world.store.product_aliases().len(), 1);
        assert_eq!(world.store.participant_aliases().len(), 2);
        assert_eq!(world.store.discount_aliases().len(), 1);
        assert_eq!(
            ticket.product().unwrap().alias_id(),
            world.product_alias_of("3").id()
        );
    }

    #[tokio::test]
    async fn a_known_code_with_a_new_name_renames_its_alias_and_the_ticket_keeps_the_sent_name() {
        let world = World::new().linked();
        let mut request = world.request();
        request.participants[0].name = "Marco Antônio".to_string();

        let ticket = world.import_request(request).await;

        let alias = world.alias_of(PartnerType::Producer, "15");
        assert_eq!(alias.name(), Some("Marco Antônio"));
        assert_eq!(alias.partner_id(), Some(world.marco));
        assert_eq!(
            ticket.participant(PartnerType::Producer).unwrap().name(),
            Some("Marco Antônio")
        );
        assert_eq!(world.store.participant_aliases().len(), 2);
    }

    #[tokio::test]
    async fn half_blank_entries_never_reject_a_ticket() {
        let world = World::new();
        let mut request = world.request();
        request.product = Some(ImportedCodeRequest {
            external_id: "3".to_string(),
            name: " ".to_string(),
        });
        request.participants[0].name = String::new();
        request.participants[1].external_id = " ".to_string();
        request.discounts[0].name = String::new();
        request.tractor_plate = Some("ABC.1234".to_string());
        request.trailer_plates = vec!["- .".to_string()];

        let ticket = world.import_request(request).await;

        let product = ticket.product().unwrap();
        assert_eq!(product.name(), None);
        assert_eq!(world.product_alias_of("3").name(), None);
        assert_eq!(ticket.participants().len(), 1);
        let producer = ticket.participant(PartnerType::Producer).unwrap();
        assert_eq!(producer.name(), None);
        assert!(ticket.participant(PartnerType::Driver).is_none());
        assert_eq!(ticket.discounts()[0].name(), None);
        assert_eq!(ticket.discounts()[0].weight_grams(), 540_000);
        assert_eq!(ticket.tractor_plate().unwrap().as_str(), "ABC1234");
        assert!(ticket.trailer_plates().is_empty());
    }

    #[tokio::test]
    async fn a_name_fills_a_nameless_alias_and_a_blank_one_never_erases_it() {
        let world = World::new();
        let mut nameless = world.request();
        nameless.participants[0].name = String::new();
        world.import_request(nameless).await;
        let mut named = world.request();
        named.external_id = "9002".to_string();
        world.import_request(named).await;
        let mut blank_again = world.request();
        blank_again.external_id = "9003".to_string();
        blank_again.participants[0].name = " ".to_string();

        let ticket = world.import_request(blank_again).await;

        let alias = world.alias_of(PartnerType::Producer, "15");
        assert_eq!(alias.name(), Some("Marco"));
        assert_eq!(alias.normalized_name().as_str(), "marco");
        assert_eq!(
            ticket.participant(PartnerType::Producer).unwrap().name(),
            None
        );
    }

    #[tokio::test]
    async fn a_third_party_weighing_is_skipped_and_never_requested() {
        let world = World::new().linked();
        let mut request = world.request();
        request.third_party = true;

        let ticket = world.import_request(request).await;

        assert!(ticket.third_party());
        assert_eq!(ticket.stock().status(), StockStatus::Skipped);
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    #[tokio::test]
    async fn a_ticket_sent_without_third_party_goes_to_the_stock() {
        let world = World::new().linked();

        let ticket = world.import_request(world.request()).await;

        assert!(!ticket.third_party());
        assert_eq!(ticket.stock().status(), StockStatus::Requested);
    }

    #[tokio::test]
    async fn a_ticket_without_product_or_net_weight_is_skipped() {
        let world = World::new().linked();
        let mut without_product = world.request();
        without_product.product = None;
        let mut empty = world.request();
        empty.external_id = "9002".to_string();
        empty.gross_weight_kg = 15_000;
        empty.discounts.clear();

        let skipped = [
            world.import_request(without_product).await,
            world.import_request(empty).await,
        ];

        for ticket in skipped {
            assert_eq!(ticket.stock().status(), StockStatus::Skipped);
        }
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    fn ticket_250(world: &World) -> RegisterTicketRequest {
        let mut request = world.request();
        request.external_id = "250".to_string();
        request.scale_code = "250".to_string();
        request.tare_weight_kg = 15_000;
        request.gross_weight_kg = 49_300;
        request.discounts[0].discount_percentage = Some(decimal("2.5"));
        request.discounts[0].weight_kg = decimal("857.5");
        request
    }

    #[tokio::test]
    async fn the_stock_takes_the_final_weight_after_the_discounts_exact_to_the_gram() {
        let world = World::new().linked();

        let ticket = usecase(&world)
            .handle(&scale_key(&world), ticket_250(&world))
            .await
            .unwrap()
            .data;

        assert_eq!(ticket.net_weight_kg(), 34_300);
        assert_eq!(ticket.discount_weight_kg().to_string(), "857.5");
        assert_eq!(ticket.final_weight_kg().to_string(), "33442.5");
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].quantity_grams, 33_442_500);
        assert_eq!(ticket.stock().weight_grams(), Some(33_442_500));
        assert_eq!(
            world
                .store
                .ticket(ticket.id())
                .unwrap()
                .stock()
                .weight_grams(),
            Some(33_442_500)
        );
    }

    #[tokio::test]
    async fn the_register_record_carries_the_exact_weights_and_the_weight_sent_to_the_stock() {
        let world = World::new().linked();

        usecase(&world)
            .handle(&scale_key(&world), ticket_250(&world))
            .await
            .unwrap();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "weighing.ticket.register");
        let after = actions[0].after.as_ref().unwrap();
        assert_eq!(after["net_weight_kg"], 34_300);
        assert_eq!(after["discounts"][0]["weight_kg"], "857.5");
        assert_eq!(after["final_weight_kg"], "33442.5");
        assert_eq!(after["stock_weight_kg"], "33442.5");
        assert_eq!(after["stock_status"], "requested");
    }

    #[tokio::test]
    async fn a_ticket_waiting_for_links_registers_with_no_stock_weight() {
        let world = World::new();

        let ticket = usecase(&world)
            .handle(&scale_key(&world), ticket_250(&world))
            .await
            .unwrap()
            .data;

        assert_eq!(ticket.stock().status(), StockStatus::AwaitingLinks);
        assert_eq!(ticket.stock().weight_grams(), None);
        let after = world.store.actions()[0].after.clone().unwrap();
        assert!(after["stock_weight_kg"].is_null());
        assert_eq!(after["final_weight_kg"], "33442.5");
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    #[tokio::test]
    async fn a_discount_weight_is_kept_exactly_with_up_to_three_decimals() {
        let world = World::new().linked();
        let mut grams = world.request();
        grams.discounts[0].weight_kg = decimal("728.875");
        let mut whole = world.request();
        whole.external_id = "9002".to_string();
        whole.discounts[0].weight_kg = decimal("857");

        let grams = world.import_request(grams).await;
        let whole = world.import_request(whole).await;

        assert_eq!(grams.discounts()[0].weight_grams(), 728_875);
        assert_eq!(grams.discounts()[0].weight_kg().to_string(), "728.875");
        assert_eq!(grams.final_weight_grams(), 17_271_125);
        assert_eq!(whole.discounts()[0].weight_grams(), 857_000);
        assert_eq!(whole.discounts()[0].weight_kg().to_string(), "857");
    }

    #[tokio::test]
    async fn a_discount_weight_with_more_than_three_decimals_or_negative_is_refused() {
        let world = World::new().linked();

        for text in ["857.55555", "-1"] {
            let mut request = world.request();
            request.discounts[0].weight_kg = decimal(text);

            match usecase(&world).handle(&scale_key(&world), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                    assert_eq!(field, "discounts.0.weight_kg", "{text}")
                }
                other => panic!("expected invalid weight, got {:?}", other.err()),
            }
        }
        assert!(world.store.tickets().is_empty());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_resend_of_a_whole_discount_is_identical_but_a_new_fraction_is_a_conflict() {
        let world = World::new().linked();
        let ticket = world.import(&scale_key(&world)).await;
        world.store.forget_writes();
        let mut with_zeros = world.request();
        with_zeros.discounts[0].weight_kg = decimal("540.000");
        let mut with_fraction = world.request();
        with_fraction.discounts[0].weight_kg = decimal("540.5");

        let resent = usecase(&world)
            .handle(&scale_key(&world), with_zeros)
            .await
            .unwrap();
        let conflict = usecase(&world)
            .handle(&scale_key(&world), with_fraction)
            .await;

        assert!(!resent.created);
        assert_eq!(resent.data, ticket);
        assert!(matches!(
            conflict,
            Err(UseCaseError::Conflict {
                code: "ticket_conflict",
                ..
            })
        ));
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn an_identical_resend_returns_the_ticket_as_it_is_now_without_writing() {
        let world = World::new().linked();
        let first = world.import(&scale_key(&world)).await;
        world.store.forget_writes();

        let response = usecase(&world)
            .handle(&scale_key(&world), world.request())
            .await
            .unwrap();

        assert!(!response.created);
        assert_eq!(response.data, world.store.ticket(first.id()).unwrap());
        assert!(world.store.actions().is_empty());
        assert_eq!(world.store.tickets().len(), 1);
    }

    #[tokio::test]
    async fn a_resend_identical_to_the_first_send_returns_the_corrected_ticket_unchanged() {
        let world = World::new().linked();
        let ticket = world.import(&scale_key(&world)).await;
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &member(world.company_id, &["ticket:update"]),
                UpdateTicketRequest {
                    tractor_plate: Some(Some("XYZ9A87".to_string())),
                    ..UpdateTicketRequest::new(ticket.id(), "Placa digitada errada")
                },
            )
            .await
            .unwrap();
        let corrected = world.store.ticket(ticket.id()).unwrap();

        let response = usecase(&world)
            .handle(&scale_key(&world), world.request())
            .await
            .unwrap();

        assert_eq!(response.data, corrected);
        assert_eq!(response.data.tractor_plate().unwrap().as_str(), "XYZ9A87");
    }

    #[tokio::test]
    async fn a_resend_identical_to_the_current_data_returns_the_ticket() {
        let world = World::new().linked();
        let ticket = world.import(&scale_key(&world)).await;
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &member(world.company_id, &["ticket:update"]),
                UpdateTicketRequest {
                    scale_code: Some("48299".to_string()),
                    ..UpdateTicketRequest::new(ticket.id(), "Código digitado errado")
                },
            )
            .await
            .unwrap();
        let mut request = world.request();
        request.scale_code = "48299".to_string();

        let response = usecase(&world)
            .handle(&scale_key(&world), request)
            .await
            .unwrap();

        assert_eq!(response.data.id(), ticket.id());
        assert_eq!(response.data.scale_code(), "48299");
    }

    #[tokio::test]
    async fn a_resend_with_other_data_is_a_conflict_and_changes_nothing() {
        let world = World::new().linked();
        let ticket = world.import(&scale_key(&world)).await;
        world.store.forget_writes();
        let mut other_weight = world.request();
        other_weight.gross_weight_kg = 33_100;
        let mut unmarked = world.request();
        unmarked.third_party = true;

        for request in [other_weight, unmarked] {
            match usecase(&world).handle(&scale_key(&world), request).await {
                Err(UseCaseError::Conflict { code, .. }) => assert_eq!(code, "ticket_conflict"),
                other => panic!("expected ticket_conflict, got {:?}", other.err()),
            }
        }
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(world.store.actions().is_empty());
        assert_eq!(
            world.alias_of(PartnerType::Producer, "15").name(),
            Some("Marco")
        );
    }

    #[tokio::test]
    async fn the_scale_cannot_unmark_a_third_party_ticket_by_resending_it() {
        let world = World::new().linked();
        let mut avulsa = world.request();
        avulsa.third_party = true;
        let ticket = world.import_request(avulsa).await;
        world.store.forget_writes();

        let resent = usecase(&world)
            .handle(&scale_key(&world), world.request())
            .await;

        assert!(matches!(
            resent,
            Err(UseCaseError::Conflict {
                code: "ticket_conflict",
                ..
            })
        ));
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_resend_of_a_removed_ticket_is_a_conflict() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        world
            .store
            .update_ticket(ticket.id(), |ticket| ticket.remove().unwrap());

        assert!(matches!(
            usecase(&world)
                .handle(&scale_key(&world), world.request())
                .await,
            Err(UseCaseError::Conflict {
                code: "ticket_conflict",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn the_same_id_in_another_scale_is_another_ticket() {
        let world = World::new().linked();
        let other =
            crate::application::usecases::fixtures::scale(world.company_id, "Balança da filial");
        world.store.add_scale(other.clone());
        world.import(&scale_key(&world)).await;
        let mut request = world.request();
        request.scale_id = other.id();

        let response = usecase(&world)
            .handle(&scale_key(&world), request)
            .await
            .unwrap();

        assert!(response.created);
        assert_eq!(world.store.tickets().len(), 2);
        assert_eq!(world.store.product_aliases().len(), 2);
        assert_eq!(response.data.stock().status(), StockStatus::AwaitingLinks);
    }

    #[tokio::test]
    async fn a_removed_scale_or_one_of_another_company_accepts_no_tickets() {
        let world = World::new();
        let removed = World::new();
        removed
            .store
            .update_scale(removed.scale.id(), |scale| scale.remove());

        assert!(matches!(
            usecase(&removed)
                .handle(&scale_key(&removed), removed.request())
                .await,
            Err(UseCaseError::NotFound("scale"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(uuid::Uuid::now_v7(), &["ticket:create"]),
                    world.request()
                )
                .await,
            Err(UseCaseError::NotFound("scale"))
        ));
    }

    #[tokio::test]
    async fn invalid_data_is_refused_on_its_field() {
        let world = World::new();
        let mut direction = world.request();
        direction.direction = "entrada".to_string();
        let mut weights = world.request();
        weights.gross_weight_kg = 10;
        let mut percentage = world.request();
        percentage.discounts[0].discount_percentage = Some(decimal("101"));

        for (request, field) in [
            (direction, "direction"),
            (weights, "gross_weight_kg"),
            (percentage, "discounts.discount_percentage"),
        ] {
            match usecase(&world).handle(&scale_key(&world), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field: actual, .. })) => {
                    assert_eq!(actual, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
        assert!(world.store.tickets().is_empty());
    }

    #[tokio::test]
    async fn requires_ticket_create() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(world.company_id, &["ticket:read"]),
                    world.request()
                )
                .await,
            Err(UseCaseError::Forbidden("ticket:create"))
        ));
    }

    #[tokio::test]
    async fn the_response_brings_the_names_of_the_links() {
        let world = World::new().linked();

        let response = usecase(&world)
            .handle(&scale_key(&world), world.request())
            .await
            .unwrap();

        assert_eq!(
            response.labels.partner_name(world.marco),
            Some("Marco Antonio da Silva")
        );
        assert_eq!(response.labels.product_name(world.soybean), Some("Soja"));
    }

    type Mutation = Box<dyn Fn(&mut RegisterTicketRequest)>;

    fn base_request(world: &World) -> RegisterTicketRequest {
        let mut request = world.request();
        request.trailer_plates = vec!["DEF4G56".to_string(), "GHI7J89".to_string()];
        request.discounts.push(ImportedDiscountRequest {
            external_id: "2".to_string(),
            name: "Impureza".to_string(),
            measured_value: None,
            discount_percentage: Some(decimal("1.5")),
            weight_kg: decimal("270"),
        });
        request
    }

    #[tokio::test]
    async fn a_resend_differing_in_any_field_is_a_conflict_that_changes_nothing() {
        let world = World::new().linked();
        let ticket = world.import_request(base_request(&world)).await;
        world.store.forget_writes();
        let before = (
            world.store.product_aliases(),
            world.store.participant_aliases(),
            world.store.discount_aliases(),
        );
        let mutations: Vec<(&str, Mutation)> = vec![
            ("scale_code", Box::new(|r| r.scale_code = "48214".into())),
            ("direction", Box::new(|r| r.direction = "outbound".into())),
            ("tare", Box::new(|r| r.tare_weight_kg = 15_001)),
            ("gross", Box::new(|r| r.gross_weight_kg = 33_001)),
            (
                "first weighing",
                Box::new(|r| r.first_weighing_at = moment("2026-10-13T14:21:00-03:00")),
            ),
            (
                "second weighing",
                Box::new(|r| r.second_weighing_at = moment("2026-10-13T14:56:00-03:00")),
            ),
            (
                "tractor plate changed",
                Box::new(|r| r.tractor_plate = Some("XYZ9A87".into())),
            ),
            (
                "tractor plate removed",
                Box::new(|r| r.tractor_plate = None),
            ),
            (
                "trailer plate removed",
                Box::new(|r| r.trailer_plates.truncate(1)),
            ),
            (
                "trailer plates reordered",
                Box::new(|r| r.trailer_plates.reverse()),
            ),
            ("product removed", Box::new(|r| r.product = None)),
            (
                "product code",
                Box::new(|r| r.product.as_mut().unwrap().external_id = "4".into()),
            ),
            (
                "product name",
                Box::new(|r| r.product.as_mut().unwrap().name = "SOJA 2".into()),
            ),
            (
                "driver removed",
                Box::new(|r| {
                    r.participants.pop();
                }),
            ),
            (
                "producer code",
                Box::new(|r| r.participants[0].external_id = "16".into()),
            ),
            (
                "producer name",
                Box::new(|r| r.participants[0].name = "Marco A.".into()),
            ),
            (
                "driver type",
                Box::new(|r| r.participants[1].partner_type = "carrier".into()),
            ),
            (
                "customer added",
                Box::new(|r| {
                    r.participants.push(ImportedParticipantRequest {
                        partner_type: "customer".into(),
                        external_id: "40".into(),
                        name: "Beta".into(),
                    })
                }),
            ),
            ("discounts removed", Box::new(|r| r.discounts.clear())),
            (
                "discount removed",
                Box::new(|r| {
                    r.discounts.pop();
                }),
            ),
            (
                "discount weight",
                Box::new(|r| r.discounts[0].weight_kg = decimal("541")),
            ),
            (
                "discount measured",
                Box::new(|r| r.discounts[0].measured_value = Some(decimal("18.5"))),
            ),
            (
                "discount percentage",
                Box::new(|r| r.discounts[0].discount_percentage = Some(decimal("3.5"))),
            ),
            (
                "discount name",
                Box::new(|r| r.discounts[0].name = "Umidade 2".into()),
            ),
            ("third party", Box::new(|r| r.third_party = true)),
        ];

        for (label, mutate) in mutations {
            let mut request = base_request(&world);
            mutate(&mut request);
            match usecase(&world).handle(&scale_key(&world), request).await {
                Err(UseCaseError::Conflict { code, message }) => {
                    assert_eq!(code, "ticket_conflict", "{label}");
                    assert_eq!(message, RESENT_WITH_OTHER_DATA, "{label}");
                }
                other => panic!("{label}: expected ticket_conflict, got {:?}", other.err()),
            }
        }

        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert_eq!(world.store.tickets().len(), 1);
        assert!(world.store.actions().is_empty());
        assert!(world.store.events().is_empty());
        assert_eq!(
            (
                world.store.product_aliases(),
                world.store.participant_aliases(),
                world.store.discount_aliases(),
            ),
            before
        );
    }

    #[tokio::test]
    async fn a_resend_written_differently_is_still_the_same_ticket() {
        let world = World::new().linked();
        let ticket = world.import_request(base_request(&world)).await;
        world.store.forget_writes();
        let mutations: Vec<(&str, Mutation)> = vec![
            (
                "participants reordered",
                Box::new(|r| r.participants.reverse()),
            ),
            ("discounts reordered", Box::new(|r| r.discounts.reverse())),
            (
                "tractor plate formatted",
                Box::new(|r| r.tractor_plate = Some(" ABC 1D23 ".into())),
            ),
            (
                "trailer plates formatted",
                Box::new(|r| {
                    r.trailer_plates = vec!["def-4g56".into(), " ".into(), "ghi 7j89".into()]
                }),
            ),
            (
                "decimals written another way",
                Box::new(|r| {
                    r.discounts[0].measured_value = Some(decimal("18"));
                    r.discounts[0].discount_percentage = Some(decimal("3.000"));
                    r.discounts[1].discount_percentage = Some(decimal("1.50"));
                }),
            ),
            (
                "times in UTC",
                Box::new(|r| {
                    r.first_weighing_at = moment("2026-10-13T17:20:00Z");
                    r.second_weighing_at = moment("2026-10-13T17:55:00.000Z");
                }),
            ),
            (
                "codes with spaces",
                Box::new(|r| {
                    r.external_id = " 9001 ".into();
                    r.scale_code = " 48213 ".into();
                    r.product.as_mut().unwrap().external_id = " 3 ".into();
                }),
            ),
            (
                "entries without a code",
                Box::new(|r| {
                    r.participants.push(ImportedParticipantRequest {
                        partner_type: "carrier".into(),
                        external_id: " ".into(),
                        name: "Sem código".into(),
                    });
                    r.discounts.push(ImportedDiscountRequest {
                        external_id: String::new(),
                        name: "Sem código".into(),
                        measured_value: None,
                        discount_percentage: None,
                        weight_kg: decimal("900"),
                    });
                }),
            ),
        ];

        for (label, mutate) in mutations {
            let mut request = base_request(&world);
            mutate(&mut request);
            let response = usecase(&world)
                .handle(&scale_key(&world), request)
                .await
                .unwrap_or_else(|error| panic!("{label}: {error:?}"));
            assert!(!response.created, "{label}");
            assert_eq!(response.data, ticket, "{label}");
        }

        assert_eq!(world.store.tickets().len(), 1);
        assert!(world.store.actions().is_empty());
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_resend_changes_nothing_in_any_stock_status() {
        for status in [
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::Rejected,
            StockStatus::ReversalRequested,
            StockStatus::Reverted,
        ] {
            let world = World::new().linked();
            let ticket = world.ticket_in(status).await;
            let mut other = world.request();
            other.gross_weight_kg += 1;

            let same = usecase(&world)
                .handle(&scale_key(&world), world.request())
                .await
                .unwrap();
            let different = usecase(&world).handle(&scale_key(&world), other).await;

            assert!(!same.created, "{status:?}");
            assert_eq!(same.data, ticket, "{status:?}");
            assert!(
                matches!(
                    different,
                    Err(UseCaseError::Conflict {
                        code: "ticket_conflict",
                        ..
                    })
                ),
                "{status:?}"
            );
            assert_eq!(
                world.store.ticket(ticket.id()).unwrap(),
                ticket,
                "{status:?}"
            );
            assert!(world.store.actions().is_empty(), "{status:?}");
            assert!(world.store.events().is_empty(), "{status:?}");
        }
    }

    #[tokio::test]
    async fn a_resend_of_a_ticket_waiting_for_links_or_skipped_changes_nothing() {
        let waiting = World::new();
        let skipped = World::new().linked();
        let avulsa = || {
            let mut request = skipped.request();
            request.third_party = true;
            request
        };
        let first = waiting.import_request(waiting.request()).await;
        let second = skipped.import_request(avulsa()).await;
        waiting.store.forget_writes();
        skipped.store.forget_writes();

        let again = usecase(&waiting)
            .handle(&scale_key(&waiting), waiting.request())
            .await
            .unwrap();
        let avulsa_again = usecase(&skipped)
            .handle(&scale_key(&skipped), avulsa())
            .await
            .unwrap();

        assert!(!again.created && !avulsa_again.created);
        assert_eq!(again.data, first);
        assert_eq!(avulsa_again.data, second);
        assert_eq!(again.data.stock().status(), StockStatus::AwaitingLinks);
        assert_eq!(avulsa_again.data.stock().status(), StockStatus::Skipped);
        assert!(waiting.store.actions().is_empty() && skipped.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_purged_ticket_can_be_sent_again_as_a_new_one() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        world
            .store
            .update_ticket(ticket.id(), |ticket| ticket.remove().unwrap());
        crate::application::usecases::ticket::purge::PurgeTicketUseCase::new(
            world.store.clone(),
            world.sources(),
        )
        .handle(
            &owner(world.company_id),
            crate::application::usecases::ticket::purge::PurgeTicketRequest { id: ticket.id() },
        )
        .await
        .unwrap();

        let response = usecase(&world)
            .handle(&scale_key(&world), world.request())
            .await
            .unwrap();

        assert!(response.created);
        assert_ne!(response.data.id(), ticket.id());
    }
}
