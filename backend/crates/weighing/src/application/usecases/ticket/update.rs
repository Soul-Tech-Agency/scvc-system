use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::register_manual::{ManualDiscountChoice, manual_discounts};
use super::{
    TicketAliasMap, TicketLabels, TicketSources, ensure_harvest_open, personal_fields,
    stock_requested, ticket_json,
};
use crate::application::repositories::traits::ticket_repository::{
    ManualChoices, TicketAliases, TicketRepository,
};
use crate::application::usecases::{rule, unique};
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::entities::ticket::{
    Discount, Participant, ParticipantChange, Ticket, TicketChanges, TicketProduct,
};
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::discount_values::{DiscountWeight, weight_field};
use crate::enterprise::value_objects::manual_ticket::{
    MANUAL_OWN_STOCK_CODE, SourceDocument, WEIGHT_CONFIRMATION_MESSAGE,
    WEIGHT_CONFIRMATION_REQUIRED, check_manual_gross, check_not_future, manual_trailer_plates,
    needs_weight_confirmation,
};
use crate::enterprise::value_objects::participant_link::ParticipantLink;
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::reason::Reason;
use crate::enterprise::value_objects::weights::moment;

pub struct ParticipantChoice {
    pub partner_type: PartnerType,
    pub alias_id: Option<Uuid>,
}

pub struct DiscountChoice {
    pub alias_id: Option<Uuid>,
    pub kind_id: Option<Uuid>,
    pub measured_value: Option<Decimal>,
    pub discount_percentage: Option<Decimal>,
    pub weight_kg: Decimal,
}

pub struct UpdateTicketRequest {
    pub id: Uuid,
    pub reason: String,
    pub scale_code: Option<String>,
    pub direction: Option<String>,
    pub tare_weight_kg: Option<i32>,
    pub gross_weight_kg: Option<i32>,
    pub first_weighing_at: Option<DateTime<Utc>>,
    pub second_weighing_at: Option<DateTime<Utc>>,
    pub tractor_plate: Option<Option<String>>,
    pub trailer_plates: Option<Vec<String>>,
    pub product: Option<Option<Uuid>>,
    pub participants: Vec<ParticipantChoice>,
    pub discounts: Option<Vec<DiscountChoice>>,
    pub third_party: Option<bool>,
    pub product_id: Option<Uuid>,
    pub partners: Option<Vec<(PartnerType, Option<Uuid>)>>,
    pub own_stock: Option<bool>,
    pub source_document: Option<Option<String>>,
    pub weight_confirmed: Option<bool>,
}

pub struct UpdateTicketResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct UpdateTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

impl UpdateTicketUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateTicketRequest,
    ) -> Result<UpdateTicketResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        let mut ticket = self
            .ticket_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        let reason = Reason::new(&request.reason)?;
        let previous = ticket.clone();
        let moves_stock = if ticket.manual().is_some() {
            let (changes, source_document) = self
                .manual_changes(actor, user_id, &ticket, request)
                .await?;
            ticket.correct_manual(user_id, reason, changes, source_document)?
        } else {
            refuse_manual_fields(&request)?;
            let changes = self.changes(&ticket, request).await?;
            ticket.correct(user_id, reason, changes)?
        };

        let aliases = TicketAliasMap::load(
            &self.sources.aliases,
            actor.company_id(),
            &[&previous, &ticket],
        )
        .await?;
        let mut events = Vec::new();
        if moves_stock && let Some(request) = ticket.restock(&aliases.links(&ticket)) {
            events.push(stock_requested(actor, &ticket, request));
        }
        let action = ActionPerformed::new(actor, "weighing.ticket.update", "ticket", ticket.id())
            .before(ticket_json(&previous))
            .after(ticket_json(&ticket))
            .personal_fields(personal_fields(&[&previous, &ticket]))
            .subject_ids(unique(
                aliases
                    .partner_ids(&previous)
                    .into_iter()
                    .chain(aliases.partner_ids(&ticket)),
            ));
        self.ticket_repository
            .save(&ticket, &action, &events)
            .await
            .map_err(|error| match error {
                RepositoryError::Conflict(constraint)
                    if ticket.manual().is_some() && constraint == DISCOUNT_KIND_FKEY =>
                {
                    UseCaseError::NotFound("manual_discount_kind")
                }
                error => error.into(),
            })?;

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&ticket]).await?;
        Ok(UpdateTicketResponse {
            data: ticket,
            labels,
        })
    }

    async fn manual_changes(
        &self,
        actor: &Actor,
        user_id: Uuid,
        ticket: &Ticket,
        request: UpdateTicketRequest,
    ) -> Result<(TicketChanges, Option<Option<SourceDocument>>), UseCaseError> {
        refuse_scale_fields(&request)?;
        ticket.ensure_not_held_by_scale_removal()?;
        let tractor_plate = match &request.tractor_plate {
            None => None,
            Some(None) => Some(None),
            Some(Some(plate)) => Some(Plate::parse("tractor_plate", plate)?),
        };
        let trailer_plates = request
            .trailer_plates
            .as_deref()
            .map(manual_trailer_plates)
            .transpose()?;
        let source_document = request
            .source_document
            .as_ref()
            .map(|document| SourceDocument::parse(document.as_deref()))
            .transpose()?;
        let now = Utc::now();
        if let Some(gross) = request
            .gross_weight_kg
            .filter(|gross| *gross != ticket.gross_weight_kg())
        {
            check_manual_gross(gross)?;
            if needs_weight_confirmation(gross, request.weight_confirmed.unwrap_or(false)) {
                return Err(UseCaseError::FieldRule {
                    code: WEIGHT_CONFIRMATION_REQUIRED,
                    field: "gross_weight_kg",
                    message: WEIGHT_CONFIRMATION_MESSAGE.to_string(),
                });
            }
        }
        if let Some(at) = request.second_weighing_at {
            check_not_future("second_weighing_at", at, now)?;
        }
        if let Some(at) = request.first_weighing_at {
            check_not_future("first_weighing_at", at, now)?;
        }

        let company_id = actor.company_id();
        let current = TicketAliasMap::load(&self.sources.aliases, company_id, &[ticket]).await?;
        let producer = manual_producer(
            current.links(ticket).producer,
            &request.partners,
            request.own_stock,
        )?;
        if let Some(product_id) = request.product_id {
            let product = self
                .sources
                .products
                .find(company_id, &[product_id])
                .await?
                .into_iter()
                .find(|product| product.id == product_id)
                .ok_or(UseCaseError::NotFound("product"))?;
            if !product.measured_in_kilograms {
                return Err(rule(
                    "product_not_in_kilograms",
                    "O ticket só aceita produto medido em quilos.",
                ));
            }
        }
        let discounts = match &request.discounts {
            None => None,
            Some(choices) => Some(self.manual_discounts(ticket, choices).await?),
        };
        self.check_closed_harvest(company_id, ticket, &current, &request)
            .await?;
        let roles: Vec<(PartnerType, Option<Uuid>)> = request
            .partners
            .unwrap_or_default()
            .into_iter()
            .filter(|(partner_type, _)| *partner_type != PartnerType::Producer)
            .chain(producer.map(|link| (PartnerType::Producer, link.partner_id())))
            .collect();
        for partner_id in roles.iter().filter_map(|(_, id)| *id) {
            if !self.sources.partners.exists(company_id, partner_id).await? {
                return Err(UseCaseError::NotFound("partner"));
            }
        }
        let choices = ManualChoices {
            company_id,
            user_id,
            product_id: request.product_id,
            partners: roles
                .iter()
                .filter_map(|(partner_type, id)| id.map(|id| (*partner_type, id)))
                .collect(),
            own_stock: producer.is_some_and(|link| link.own_stock()),
            discount_kind_ids: Vec::new(),
        };
        let aliases = if choices.product_id.is_some() || !roles.is_empty() {
            self.ticket_repository.manual_aliases(&choices).await?
        } else {
            TicketAliases::default()
        };
        let product = match request.product_id {
            None => None,
            Some(product_id) => Some(Some(TicketProduct::new(
                None,
                aliases
                    .product
                    .as_ref()
                    .filter(|alias| alias.product_id() == Some(product_id))
                    .ok_or(UseCaseError::NotFound("product"))?
                    .id(),
            )?)),
        };
        let mut participants = Vec::new();
        for (partner_type, partner_id) in roles {
            let own_stock = partner_type == PartnerType::Producer
                && producer.is_some_and(|link| link.own_stock());
            let participant = if own_stock {
                Some(MANUAL_OWN_STOCK_CODE.to_string())
            } else {
                partner_id.map(|id| id.to_string())
            }
            .map(|code| -> Result<Participant, UseCaseError> {
                let alias = aliases
                    .participant(partner_type, &code)
                    .filter(|alias| match partner_id.filter(|_| !own_stock) {
                        Some(id) => alias.partner_id() == Some(id),
                        None => alias.own_stock(),
                    })
                    .ok_or(UseCaseError::NotFound("partner"))?;
                Ok(Participant::new(partner_type, None, alias.id())?)
            })
            .transpose()?;
            participants.push(ParticipantChange {
                partner_type,
                participant,
            });
        }

        Ok((
            TicketChanges {
                scale_code: None,
                direction: request
                    .direction
                    .map(|direction| direction.parse::<Direction>())
                    .transpose()?,
                tare_weight_kg: request.tare_weight_kg,
                gross_weight_kg: request.gross_weight_kg,
                first_weighing_at: request.first_weighing_at,
                second_weighing_at: request.second_weighing_at,
                tractor_plate,
                trailer_plates,
                product,
                participants,
                discounts,
                third_party: None,
            },
            source_document,
        ))
    }

    async fn check_closed_harvest(
        &self,
        company_id: Uuid,
        ticket: &Ticket,
        current: &TicketAliasMap,
        request: &UpdateTicketRequest,
    ) -> Result<(), UseCaseError> {
        let current_product = current.links(ticket).product_id;
        let product_id = request.product_id.or(current_product);
        let at = request
            .second_weighing_at
            .map_or(ticket.second_weighing_at(), moment);
        let direction = request
            .direction
            .as_deref()
            .map(str::parse::<Direction>)
            .transpose()?;
        let changes_the_lock = at != ticket.second_weighing_at()
            || product_id != current_product
            || direction.is_some_and(|direction| direction != ticket.direction());
        let Some(product_id) = product_id.filter(|_| changes_the_lock) else {
            return Ok(());
        };
        ensure_harvest_open(
            self.sources.closed_harvests.as_ref(),
            company_id,
            product_id,
            ticket.stock().harvest_id(),
            at,
        )
        .await
    }

    async fn changes(
        &self,
        ticket: &Ticket,
        request: UpdateTicketRequest,
    ) -> Result<TicketChanges, UseCaseError> {
        let tractor_plate = match request.tractor_plate {
            None => None,
            Some(None) => Some(None),
            Some(Some(plate)) => Some(Plate::parse("tractor_plate", &plate)?),
        };
        let trailer_plates = match request.trailer_plates {
            None => None,
            Some(plates) => {
                let mut parsed = Vec::new();
                for plate in &plates {
                    parsed.extend(Plate::parse("trailer_plates", plate)?);
                }
                Some(parsed)
            }
        };
        let product = match request.product {
            None => None,
            Some(None) => Some(None),
            Some(Some(alias_id)) => Some(Some(self.product(ticket, alias_id).await?)),
        };
        let mut participants = Vec::new();
        for choice in request.participants {
            let participant = match choice.alias_id {
                None => None,
                Some(alias_id) => Some(
                    self.participant(ticket, choice.partner_type, alias_id)
                        .await?,
                ),
            };
            participants.push(ParticipantChange {
                partner_type: choice.partner_type,
                participant,
            });
        }
        let discounts = match request.discounts {
            None => None,
            Some(choices) => Some(self.discounts(ticket, choices).await?),
        };

        Ok(TicketChanges {
            scale_code: request.scale_code,
            direction: request
                .direction
                .map(|direction| direction.parse::<Direction>())
                .transpose()?,
            tare_weight_kg: request.tare_weight_kg,
            gross_weight_kg: request.gross_weight_kg,
            first_weighing_at: request.first_weighing_at,
            second_weighing_at: request.second_weighing_at,
            tractor_plate,
            trailer_plates,
            product,
            participants,
            discounts,
            third_party: request.third_party,
        })
    }

    async fn product(
        &self,
        ticket: &Ticket,
        alias_id: Uuid,
    ) -> Result<TicketProduct, UseCaseError> {
        if let Some(current) = ticket
            .product()
            .filter(|product| product.alias_id() == alias_id)
        {
            return Ok(current.clone());
        }
        let alias = self
            .sources
            .aliases
            .products
            .find_by_id(ticket.company_id(), alias_id)
            .await?
            .filter(|alias| alias.scale_id() == ticket.scale_id())
            .ok_or(UseCaseError::NotFound("product_alias"))?;
        Ok(TicketProduct::new(alias.name(), alias.id())?)
    }

    async fn participant(
        &self,
        ticket: &Ticket,
        partner_type: PartnerType,
        alias_id: Uuid,
    ) -> Result<Participant, UseCaseError> {
        if let Some(current) = ticket
            .participant(partner_type)
            .filter(|participant| participant.alias_id() == alias_id)
        {
            return Ok(current.clone());
        }
        let alias = self
            .sources
            .aliases
            .participants
            .find_by_id(ticket.company_id(), alias_id)
            .await?
            .filter(|alias| {
                alias.scale_id() == ticket.scale_id() && alias.partner_type() == partner_type
            })
            .ok_or(UseCaseError::NotFound("participant_alias"))?;
        Ok(Participant::new(partner_type, alias.name(), alias.id())?)
    }

    async fn manual_discounts(
        &self,
        ticket: &Ticket,
        choices: &[DiscountChoice],
    ) -> Result<Vec<Discount>, UseCaseError> {
        let choices = choices
            .iter()
            .map(|choice| {
                Ok(ManualDiscountChoice {
                    kind_id: choice
                        .kind_id
                        .ok_or_else(|| invalid("discounts", CHOOSE_KIND))?,
                    measured_value: choice.measured_value,
                    discount_percentage: choice.discount_percentage,
                    weight_kg: choice.weight_kg,
                })
            })
            .collect::<Result<Vec<_>, UseCaseError>>()?;
        let parsed = manual_discounts(&choices)?;
        let ids = unique(parsed.iter().map(Discount::alias_id));
        let kinds: HashMap<Uuid, DiscountAlias> = if ids.is_empty() {
            HashMap::new()
        } else {
            self.sources
                .aliases
                .discounts
                .find_many(ticket.company_id(), &ids)
                .await?
                .into_iter()
                .filter(|kind| kind.scale_id() == ticket.scale_id())
                .map(|kind| (kind.id(), kind))
                .collect()
        };
        parsed
            .into_iter()
            .map(|discount| {
                let kind = kinds
                    .get(&discount.alias_id())
                    .ok_or(UseCaseError::NotFound("manual_discount_kind"))?;
                let moisture = ticket
                    .discounts()
                    .iter()
                    .find(|kept| kept.alias_id() == kind.id())
                    .and_then(Discount::moisture)
                    .unwrap_or(kind.moisture());
                Ok(Discount::new(
                    kind.name(),
                    kind.id(),
                    discount.measured_value(),
                    discount.discount_percentage(),
                    DiscountWeight::from_grams(discount.weight_grams())?,
                )?
                .with_moisture(Some(moisture)))
            })
            .collect()
    }

    async fn discounts(
        &self,
        ticket: &Ticket,
        choices: Vec<DiscountChoice>,
    ) -> Result<Vec<Discount>, UseCaseError> {
        if choices.iter().any(|choice| choice.kind_id.is_some()) {
            return Err(invalid("discounts", MANUAL_ONLY));
        }
        let choices = choices
            .into_iter()
            .map(|choice| {
                choice
                    .alias_id
                    .map(|alias_id| (alias_id, choice))
                    .ok_or_else(|| invalid("discounts", CHOOSE_CODE))
            })
            .collect::<Result<Vec<_>, UseCaseError>>()?;
        let ids = unique(choices.iter().map(|(alias_id, _)| *alias_id));
        let aliases: HashMap<Uuid, DiscountAlias> = if ids.is_empty() {
            HashMap::new()
        } else {
            self.sources
                .aliases
                .discounts
                .find_many(ticket.company_id(), &ids)
                .await?
                .into_iter()
                .filter(|alias| alias.scale_id() == ticket.scale_id())
                .map(|alias| (alias.id(), alias))
                .collect()
        };
        choices
            .into_iter()
            .enumerate()
            .map(|(index, (alias_id, choice))| {
                let alias = aliases
                    .get(&alias_id)
                    .ok_or(UseCaseError::NotFound("discount_alias"))?;
                let weight = DiscountWeight::from_kg(choice.weight_kg, weight_field(index))?;
                let name = ticket
                    .discounts()
                    .iter()
                    .find(|discount| discount.alias_id() == alias.id())
                    .map_or(alias.name(), Discount::name);
                Ok(Discount::new(
                    name,
                    alias.id(),
                    choice.measured_value,
                    choice.discount_percentage,
                    weight,
                )?
                .with_moisture(Some(alias.moisture())))
            })
            .collect()
    }
}

const REGISTRY_CHOICES: &str = "Escolha o produto e os participantes do cadastro.";
const MANUAL_ONLY: &str = "Este campo é só do ticket manual.";
const CHOOSE_KIND: &str = "Escolha o tipo de desconto.";
const CHOOSE_CODE: &str = "Escolha o código do desconto.";
const DISCOUNT_KIND_FKEY: &str = "ticket_discounts_alias_id_fkey";

fn invalid(field: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field,
        message: message.to_string(),
    })
}

fn refuse_scale_fields(request: &UpdateTicketRequest) -> Result<(), UseCaseError> {
    if request.scale_code.is_some() {
        return Err(invalid("scale_code", "O número do ticket manual não muda."));
    }
    if request.third_party.is_some() {
        return Err(invalid(
            "third_party",
            "Ticket manual não é pesagem avulsa.",
        ));
    }
    if request.product.is_some() {
        return Err(invalid("product", REGISTRY_CHOICES));
    }
    if !request.participants.is_empty() {
        return Err(invalid("participants", REGISTRY_CHOICES));
    }
    if request
        .discounts
        .iter()
        .flatten()
        .any(|choice| choice.alias_id.is_some())
    {
        return Err(invalid("discounts", REGISTRY_CHOICES));
    }
    Ok(())
}

fn refuse_manual_fields(request: &UpdateTicketRequest) -> Result<(), UseCaseError> {
    let fields = [
        ("product_id", request.product_id.is_some()),
        ("partners", request.partners.is_some()),
        ("own_stock", request.own_stock.is_some()),
        ("source_document", request.source_document.is_some()),
        ("weight_confirmed", request.weight_confirmed.is_some()),
    ];
    match fields.into_iter().find(|(_, sent)| *sent) {
        Some((field, _)) => Err(invalid(field, MANUAL_ONLY)),
        None => Ok(()),
    }
}

/// The producer a manual correction leaves, when it touches it: a partner
/// or the company's own stock, never both and never neither. `None` when
/// the correction leaves the producer as it is.
fn manual_producer(
    current: ParticipantLink,
    partners: &Option<Vec<(PartnerType, Option<Uuid>)>>,
    own_stock: Option<bool>,
) -> Result<Option<ParticipantLink>, UseCaseError> {
    let chosen = partners.as_ref().and_then(|partners| {
        partners
            .iter()
            .find(|(partner_type, _)| *partner_type == PartnerType::Producer)
            .map(|(_, id)| *id)
    });
    if chosen.is_none() && own_stock.is_none() {
        return Ok(None);
    }
    let partner = match chosen {
        Some(partner) => partner,
        None if own_stock == Some(true) => None,
        None => current.partner_id(),
    };
    let own = match own_stock {
        Some(own) => own,
        None => chosen.flatten().is_none() && current.own_stock(),
    };
    match (partner, own) {
        (Some(id), false) => Ok(Some(ParticipantLink::Partner(id))),
        (None, true) => Ok(Some(ParticipantLink::OwnStock)),
        _ => Err(invalid(
            "partners.producer",
            "Escolha o produtor ou o estoque da companhia.",
        )),
    }
}

#[cfg(test)]
impl UpdateTicketRequest {
    pub fn new(id: Uuid, reason: &str) -> Self {
        Self {
            id,
            reason: reason.to_string(),
            scale_code: None,
            direction: None,
            tare_weight_kg: None,
            gross_weight_kg: None,
            first_weighing_at: None,
            second_weighing_at: None,
            tractor_plate: None,
            trailer_plates: None,
            product: None,
            participants: Vec::new(),
            discounts: None,
            third_party: None,
            product_id: None,
            partners: None,
            own_stock: None,
            source_document: None,
            weight_confirmed: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::TicketStockRequested;
    use shared_kernel::{DomainError, events::Event};

    use super::*;
    use crate::application::usecases::fixtures::{
        World, decimal, integration, member, moment, owner,
    };
    use crate::enterprise::entities::participant_alias::ParticipantAlias;
    use crate::enterprise::entities::product_alias::ProductAlias;
    use crate::enterprise::value_objects::participant_link::ParticipantLink;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn clerk(world: &World) -> Actor {
        member(world.company_id, &["ticket:update"])
    }

    fn usecase(world: &World) -> UpdateTicketUseCase {
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
    }

    async fn correct(
        world: &World,
        request: UpdateTicketRequest,
    ) -> Result<UpdateTicketResponse, UseCaseError> {
        usecase(world).handle(&clerk(world), request).await
    }

    fn assert_unchanged(world: &World, ticket: &Ticket) {
        assert_eq!(world.store.ticket(ticket.id()).as_ref(), Some(ticket));
        assert!(world.store.actions().is_empty());
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn correcting_the_plate_of_a_posted_ticket_changes_the_ticket_but_not_the_stock() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let actor = clerk(&world);

        let corrected = usecase(&world)
            .handle(
                &actor,
                UpdateTicketRequest {
                    tractor_plate: Some(Some("xyz-9a87".to_string())),
                    ..UpdateTicketRequest::new(ticket.id(), "Placa digitada errada")
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(corrected.tractor_plate().unwrap().as_str(), "XYZ9A87");
        assert_eq!(corrected.stock(), ticket.stock());
        let correction = &corrected.corrections()[0];
        assert_eq!(correction.user_id(), actor.user_id());
        assert_eq!(correction.reason(), "Placa digitada errada");
        assert_eq!(correction.fields(), ["tractor_plate"]);
        assert!(correction.corrected_at() >= ticket.created_at());
        assert!(world.store.events().is_empty());
        assert_eq!(
            world.store.ticket(ticket.id()).unwrap().corrections().len(),
            1
        );
    }

    #[tokio::test]
    async fn a_missing_or_short_reason_is_invalid_and_changes_nothing() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        for reason in ["", "  ab "] {
            assert!(matches!(
                correct(
                    &world,
                    UpdateTicketRequest {
                        tractor_plate: Some(None),
                        ..UpdateTicketRequest::new(ticket.id(), reason)
                    },
                )
                .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "reason",
                    ..
                }))
            ));
        }
        assert_unchanged(&world, &ticket);
    }

    #[tokio::test]
    async fn the_gross_weight_of_a_posted_ticket_is_refused_until_it_is_reverted() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        match correct(
            &world,
            UpdateTicketRequest {
                gross_weight_kg: Some(34_000),
                ..UpdateTicketRequest::new(ticket.id(), "Peso digitado errado")
            },
        )
        .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "ticket_in_stock");
                assert_eq!(
                    message,
                    "Desfaça o lançamento do ticket no estoque antes de corrigir este campo."
                );
            }
            other => panic!("expected ticket_in_stock, got {:?}", other.err()),
        }
        assert_unchanged(&world, &ticket);
    }

    #[tokio::test]
    async fn a_reverted_ticket_takes_the_new_gross_weight_and_stays_reverted() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;

        let corrected = correct(
            &world,
            UpdateTicketRequest {
                gross_weight_kg: Some(34_000),
                ..UpdateTicketRequest::new(ticket.id(), "Peso digitado errado")
            },
        )
        .await
        .unwrap()
        .data;

        assert_eq!(corrected.net_weight_kg(), 19_000);
        assert_eq!(corrected.stock().status(), StockStatus::Reverted);
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn picking_the_right_linked_producer_sends_an_awaiting_ticket_to_the_stock_at_once() {
        let world = World::new();
        let wrong = world.import(&owner(world.company_id)).await;
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(Some(world.soybean)).unwrap()
            });
        let mut right = ParticipantAlias::new(
            world.company_id,
            world.scale.id(),
            PartnerType::Producer,
            "87",
            Some("Marco Antonio"),
        )
        .unwrap();
        right.relink(ParticipantLink::Partner(world.marco)).unwrap();
        world.store.add_participant_alias(right.clone());
        world.store.forget_writes();

        let corrected = correct(
            &world,
            UpdateTicketRequest {
                participants: vec![ParticipantChoice {
                    partner_type: PartnerType::Producer,
                    alias_id: Some(right.id()),
                }],
                ..UpdateTicketRequest::new(wrong.id(), "Operador escolheu o código 15")
            },
        )
        .await
        .unwrap()
        .data;

        assert_eq!(corrected.stock().status(), StockStatus::Requested);
        let producer = corrected.participant(PartnerType::Producer).unwrap();
        assert_eq!(producer.name(), Some("Marco Antonio"));
        assert_eq!(producer.alias_id(), right.id());
        assert_eq!(
            corrected.corrections()[0].fields(),
            ["participants.producer"]
        );
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].owner_id, Some(world.marco));
        let action = &world.store.actions()[0];
        assert_eq!(action.subject_ids, [world.marco]);
    }

    #[tokio::test]
    async fn an_alias_of_another_scale_or_role_is_not_found() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;
        let elsewhere = ParticipantAlias::new(
            world.company_id,
            Uuid::now_v7(),
            PartnerType::Producer,
            "87",
            Some("Marco Antonio"),
        )
        .unwrap();
        let driver = world.alias_of(PartnerType::Driver, "7");
        world.store.add_participant_alias(elsewhere.clone());

        for (partner_type, alias_id) in [
            (PartnerType::Producer, elsewhere.id()),
            (PartnerType::Producer, driver.id()),
        ] {
            assert!(matches!(
                correct(
                    &world,
                    UpdateTicketRequest {
                        participants: vec![ParticipantChoice {
                            partner_type,
                            alias_id: Some(alias_id),
                        }],
                        ..UpdateTicketRequest::new(ticket.id(), "Produtor errado")
                    },
                )
                .await,
                Err(UseCaseError::NotFound("participant_alias"))
            ));
        }
        assert!(matches!(
            correct(
                &world,
                UpdateTicketRequest {
                    product: Some(Some(Uuid::now_v7())),
                    ..UpdateTicketRequest::new(ticket.id(), "Produto errado")
                },
            )
            .await,
            Err(UseCaseError::NotFound("product_alias"))
        ));
        assert!(matches!(
            correct(
                &world,
                UpdateTicketRequest {
                    discounts: Some(vec![DiscountChoice {
                        alias_id: Some(Uuid::now_v7()),
                        kind_id: None,
                        measured_value: None,
                        discount_percentage: None,
                        weight_kg: decimal("10"),
                    }]),
                    ..UpdateTicketRequest::new(ticket.id(), "Desconto errado")
                },
            )
            .await,
            Err(UseCaseError::NotFound("discount_alias"))
        ));
        assert_unchanged(&world, &ticket);
    }

    #[tokio::test]
    async fn a_correction_that_breaks_a_rule_of_the_register_is_invalid() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;
        let umidade = ticket.discounts()[0].alias_id();
        let cases = [
            (
                UpdateTicketRequest {
                    gross_weight_kg: Some(14_000),
                    ..UpdateTicketRequest::new(ticket.id(), "Peso errado")
                },
                "gross_weight_kg",
            ),
            (
                UpdateTicketRequest {
                    second_weighing_at: Some(moment("2026-10-13T14:00:00-03:00")),
                    ..UpdateTicketRequest::new(ticket.id(), "Hora errada")
                },
                "second_weighing_at",
            ),
            (
                UpdateTicketRequest {
                    discounts: Some(vec![DiscountChoice {
                        alias_id: Some(umidade),
                        kind_id: None,
                        measured_value: Some(decimal("30")),
                        discount_percentage: None,
                        weight_kg: decimal("18000.001"),
                    }]),
                    ..UpdateTicketRequest::new(ticket.id(), "Desconto errado")
                },
                "discounts",
            ),
            (
                UpdateTicketRequest {
                    trailer_plates: Some(vec!["A".repeat(201)]),
                    ..UpdateTicketRequest::new(ticket.id(), "Placa errada")
                },
                "trailer_plates",
            ),
        ];

        for (request, field) in cases {
            match correct(&world, request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field: actual, .. })) => {
                    assert_eq!(actual, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
        assert_unchanged(&world, &ticket);
    }

    #[tokio::test]
    async fn corrected_plates_are_normalized_and_the_ones_left_empty_are_absent() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        let corrected = correct(
            &world,
            UpdateTicketRequest {
                tractor_plate: Some(Some(" - . ".to_string())),
                trailer_plates: Some(vec![
                    "def.4g56".to_string(),
                    " ".to_string(),
                    "ghi-7j89".to_string(),
                ]),
                ..UpdateTicketRequest::new(ticket.id(), "Placas conferidas")
            },
        )
        .await
        .unwrap()
        .data;

        assert!(corrected.tractor_plate().is_none());
        assert_eq!(
            corrected
                .trailer_plates()
                .iter()
                .map(Plate::as_str)
                .collect::<Vec<_>>(),
            ["DEF4G56", "GHI7J89"]
        );
        assert_eq!(
            corrected.corrections()[0].fields(),
            ["tractor_plate", "trailer_plates"]
        );
    }

    #[tokio::test]
    async fn a_request_that_changes_nothing_records_no_correction() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let producer = ticket
            .participant(PartnerType::Producer)
            .unwrap()
            .alias_id();

        assert!(matches!(
            correct(
                &world,
                UpdateTicketRequest {
                    tractor_plate: Some(Some("ABC1D23".to_string())),
                    gross_weight_kg: Some(33_000),
                    participants: vec![ParticipantChoice {
                        partner_type: PartnerType::Producer,
                        alias_id: Some(producer),
                    }],
                    ..UpdateTicketRequest::new(ticket.id(), "Nada a mudar")
                },
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "ticket_unchanged",
                ..
            }))
        ));
        assert_unchanged(&world, &ticket);
    }

    #[tokio::test]
    async fn an_integration_key_never_corrects_a_ticket() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(world.company_id, &["ticket:update"]),
                    UpdateTicketRequest {
                        tractor_plate: Some(None),
                        ..UpdateTicketRequest::new(ticket.id(), "Placa errada")
                    },
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert_unchanged(&world, &ticket);
    }

    #[tokio::test]
    async fn requires_ticket_update() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["ticket:read"]),
                    UpdateTicketRequest {
                        tractor_plate: Some(None),
                        ..UpdateTicketRequest::new(ticket.id(), "Placa errada")
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("ticket:update"))
        ));
    }

    #[tokio::test]
    async fn a_removed_ticket_or_one_of_another_company_is_not_found() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let request = || UpdateTicketRequest {
            tractor_plate: Some(None),
            ..UpdateTicketRequest::new(ticket.id(), "Placa errada")
        };

        assert!(matches!(
            usecase(&world)
                .handle(&member(Uuid::now_v7(), &["ticket:update"]), request())
                .await,
            Err(UseCaseError::NotFound("ticket"))
        ));
        world
            .store
            .update_ticket(ticket.id(), |ticket| ticket.remove().unwrap());
        assert!(matches!(
            correct(&world, request()).await,
            Err(UseCaseError::NotFound("ticket"))
        ));
    }

    #[tokio::test]
    async fn the_audit_has_the_whole_ticket_before_and_after_with_its_personal_data() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;

        correct(
            &world,
            UpdateTicketRequest {
                trailer_plates: Some(vec!["DEF4G56".to_string(), "GHI7J89".to_string()]),
                gross_weight_kg: Some(33_500),
                ..UpdateTicketRequest::new(ticket.id(), "Faltou a segunda carreta")
            },
        )
        .await
        .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.update");
        assert_eq!(action.entity, "ticket");
        assert_eq!(action.entity_id, ticket.id());
        let before = action.before.as_ref().unwrap();
        let after = action.after.as_ref().unwrap();
        assert_eq!(before["gross_weight_kg"], 33_000);
        assert_eq!(after["gross_weight_kg"], 33_500);
        assert_eq!(after["trailer_plates"][1], "GHI7J89");
        assert_eq!(
            after["corrections"][0]["reason"],
            "Faltou a segunda carreta"
        );
        assert_eq!(before["discounts"][0]["moisture"], false);
        assert_eq!(after["discounts"][0]["moisture"], false);
        for field in [
            "/tractor_plate",
            "/trailer_plates/0",
            "/trailer_plates/1",
            "/participants/0/name",
            "/participants/1/name",
            "/corrections/0/reason",
        ] {
            assert!(
                action.personal_fields.contains(&field.to_string()),
                "{field}"
            );
        }
        assert_eq!(action.subject_ids, [world.marco]);
    }

    #[tokio::test]
    async fn marking_a_posted_ticket_as_third_party_is_refused() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        assert!(matches!(
            correct(
                &world,
                UpdateTicketRequest {
                    third_party: Some(true),
                    ..UpdateTicketRequest::new(ticket.id(), "Caminhão de terceiro")
                },
            )
            .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "ticket_in_stock",
                ..
            }))
        ));
        assert_unchanged(&world, &ticket);
    }

    #[tokio::test]
    async fn marking_a_reverted_or_rejected_ticket_as_third_party_skips_it() {
        for status in [StockStatus::Reverted, StockStatus::Rejected] {
            let world = World::new().linked();
            let ticket = world.ticket_in(status).await;

            let marked = correct(
                &world,
                UpdateTicketRequest {
                    third_party: Some(true),
                    ..UpdateTicketRequest::new(ticket.id(), "Caminhão de terceiro")
                },
            )
            .await
            .unwrap()
            .data;

            assert!(marked.third_party());
            assert_eq!(marked.stock().status(), StockStatus::Skipped);
            assert_eq!(marked.stock().rejection(), None);
            assert!(marked.is_corrected());
            let action = world.store.actions().pop().unwrap();
            assert_eq!(action.before.unwrap()["third_party"], false);
            assert_eq!(action.after.unwrap()["third_party"], true);
        }
    }

    #[tokio::test]
    async fn unmarking_a_third_party_ticket_sends_it_to_the_stock_or_to_wait_for_links() {
        let linked = World::new().linked();
        let unlinked = World::new();
        for (world, expected) in [
            (&linked, StockStatus::Requested),
            (&unlinked, StockStatus::AwaitingLinks),
        ] {
            let mut request = world.request();
            request.third_party = true;
            let ticket = world.import_request(request).await;
            world.store.forget_writes();

            let unmarked = correct(
                world,
                UpdateTicketRequest {
                    third_party: Some(false),
                    ..UpdateTicketRequest::new(ticket.id(), "Não era avulsa")
                },
            )
            .await
            .unwrap()
            .data;

            assert_eq!(unmarked.stock().status(), expected);
            assert_eq!(
                world.store.published::<TicketStockRequested>().len(),
                usize::from(expected == StockStatus::Requested)
            );
            assert_eq!(world.store.actions()[0].action, "weighing.ticket.update");
        }
    }

    #[tokio::test]
    async fn a_new_discount_takes_the_alias_name_and_a_kept_one_its_own_name() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;
        let impureza =
            DiscountAlias::new(world.company_id, world.scale.id(), "2", Some("Impureza")).unwrap();
        world.store.add_discount_alias(impureza.clone());
        let umidade = ticket.discounts()[0].alias_id();

        let corrected = correct(
            &world,
            UpdateTicketRequest {
                discounts: Some(vec![
                    DiscountChoice {
                        alias_id: Some(umidade),
                        kind_id: None,
                        measured_value: Some(decimal("18")),
                        discount_percentage: Some(decimal("3")),
                        weight_kg: decimal("540"),
                    },
                    DiscountChoice {
                        alias_id: Some(impureza.id()),
                        kind_id: None,
                        measured_value: None,
                        discount_percentage: Some(decimal("1.5")),
                        weight_kg: decimal("270"),
                    },
                ]),
                ..UpdateTicketRequest::new(ticket.id(), "Faltou a impureza")
            },
        )
        .await
        .unwrap()
        .data;

        let names: Vec<Option<&str>> = corrected.discounts().iter().map(Discount::name).collect();
        assert_eq!(names, [Some("Umidade"), Some("Impureza")]);
        assert_eq!(corrected.final_weight_kg().to_string(), "17190");
        assert_eq!(corrected.stock().status(), StockStatus::Reverted);
        assert!(
            !world
                .store
                .events()
                .iter()
                .any(|event| event.event_type == TicketStockRequested::TYPE)
        );
    }

    #[tokio::test]
    async fn a_ticket_without_a_product_takes_a_linked_one_and_goes_to_the_stock() {
        let world = World::new().linked();
        let mut request = world.request();
        request.product = None;
        let ticket = world.import_request(request).await;
        assert_eq!(ticket.stock().status(), StockStatus::Skipped);
        world.store.forget_writes();

        let corrected = correct(
            &world,
            UpdateTicketRequest {
                product: Some(Some(world.product_alias_of("3").id())),
                ..UpdateTicketRequest::new(ticket.id(), "Faltou o produto")
            },
        )
        .await
        .unwrap()
        .data;

        assert_eq!(corrected.stock().status(), StockStatus::Requested);
        assert_eq!(corrected.corrections()[0].fields(), ["product"]);
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].product_id, world.soybean);
        assert_eq!(requested[0].quantity_grams, 17_460_000);
    }

    fn discounts_of(ticket: &Ticket, weight_kg: &str) -> UpdateTicketRequest {
        UpdateTicketRequest {
            discounts: Some(vec![DiscountChoice {
                alias_id: Some(ticket.discounts()[0].alias_id()),
                kind_id: None,
                measured_value: Some(decimal("18")),
                discount_percentage: Some(decimal("2.5")),
                weight_kg: decimal(weight_kg),
            }]),
            ..UpdateTicketRequest::new(ticket.id(), "Desconto digitado errado")
        }
    }

    #[tokio::test]
    async fn the_discounts_of_a_ticket_in_the_stock_are_refused_until_it_is_reverted() {
        for status in [
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::ReversalRequested,
        ] {
            let world = World::new().linked();
            let ticket = world.ticket_in(status).await;

            let result = correct(&world, discounts_of(&ticket, "450")).await;

            match result {
                Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                    assert_eq!(code, "ticket_in_stock", "{status:?}");
                    assert_eq!(
                        message,
                        "Desfaça o lançamento do ticket no estoque antes de corrigir este campo.",
                        "{status:?}"
                    );
                }
                other => panic!("expected ticket_in_stock, got {:?}", other.err()),
            }
            assert_unchanged(&world, &ticket);
        }
    }

    #[tokio::test]
    async fn a_posted_ticket_takes_a_new_analysis_with_the_same_discount_weight() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;

        let corrected = correct(&world, discounts_of(&ticket, "540"))
            .await
            .unwrap()
            .data;

        assert_eq!(
            corrected.discounts()[0].discount_percentage(),
            Some(decimal("2.5"))
        );
        assert_eq!(corrected.corrections()[0].fields(), ["discounts"]);
        assert_eq!(corrected.stock(), ticket.stock());
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    #[tokio::test]
    async fn a_reverted_ticket_takes_discounts_with_grams_and_keeps_its_status() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;

        let corrected = correct(&world, discounts_of(&ticket, "450.125"))
            .await
            .unwrap()
            .data;

        assert_eq!(corrected.discounts()[0].weight_grams(), 450_125);
        assert_eq!(corrected.final_weight_grams(), 17_549_875);
        assert_eq!(corrected.corrections()[0].fields(), ["discounts"]);
        assert_eq!(corrected.stock().status(), StockStatus::Reverted);
        assert!(world.store.published::<TicketStockRequested>().is_empty());
        let action = &world.store.actions()[0];
        assert_eq!(
            action.before.as_ref().unwrap()["discounts"][0]["weight_kg"],
            "540"
        );
        assert_eq!(
            action.after.as_ref().unwrap()["discounts"][0]["weight_kg"],
            "450.125"
        );
        assert_eq!(
            action.after.as_ref().unwrap()["final_weight_kg"],
            "17549.875"
        );
    }

    #[tokio::test]
    async fn a_corrected_discount_weight_with_more_than_three_decimals_is_invalid_on_its_entry() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;

        for text in ["450.0001", "-1"] {
            match correct(&world, discounts_of(&ticket, text)).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                    assert_eq!(field, "discounts.0.weight_kg", "{text}")
                }
                other => panic!("expected invalid weight, got {:?}", other.err()),
            }
        }
        assert_unchanged(&world, &ticket);
    }

    #[tokio::test]
    async fn new_discounts_send_a_ticket_waiting_for_links_through_the_stock_check_again() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        assert_eq!(ticket.stock().status(), StockStatus::AwaitingLinks);
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(Some(world.soybean)).unwrap()
            });
        world
            .store
            .update_participant_alias(world.alias_of(PartnerType::Producer, "15").id(), |alias| {
                alias.relink(ParticipantLink::Partner(world.marco)).unwrap()
            });
        world.store.forget_writes();

        let corrected = correct(&world, discounts_of(&ticket, "450.5"))
            .await
            .unwrap()
            .data;

        assert_eq!(corrected.stock().status(), StockStatus::Requested);
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].quantity_grams, 17_549_500);
        assert_eq!(corrected.stock().weight_grams(), Some(17_549_500));
    }

    #[tokio::test]
    async fn discounts_equal_to_the_net_weight_skip_a_ticket_out_of_the_stock() {
        let world = World::new();
        let waiting = world.import(&owner(world.company_id)).await;
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.product = None;
        let skipped = world.import_request(request).await;
        assert_eq!(waiting.stock().status(), StockStatus::AwaitingLinks);
        assert_eq!(skipped.stock().status(), StockStatus::Skipped);
        world.store.forget_writes();

        for ticket in [waiting, skipped] {
            let corrected = correct(&world, discounts_of(&ticket, "18000.000"))
                .await
                .unwrap()
                .data;

            assert_eq!(corrected.final_weight_grams(), 0);
            assert_eq!(corrected.stock().status(), StockStatus::Skipped);
        }
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    #[tokio::test]
    async fn the_new_direction_of_a_ticket_waiting_for_links_is_what_the_stock_is_asked() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        assert_eq!(ticket.stock().status(), StockStatus::AwaitingLinks);
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(Some(world.soybean)).unwrap()
            });
        world
            .store
            .update_participant_alias(world.alias_of(PartnerType::Producer, "15").id(), |alias| {
                alias.relink(ParticipantLink::Partner(world.marco)).unwrap()
            });
        world.store.forget_writes();

        let corrected = correct(
            &world,
            UpdateTicketRequest {
                direction: Some("outbound".to_string()),
                ..UpdateTicketRequest::new(ticket.id(), "Era uma saída")
            },
        )
        .await
        .unwrap()
        .data;

        assert_eq!(corrected.stock().status(), StockStatus::Requested);
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(
            requested[0].kind,
            shared_kernel::value_objects::TicketStockKind::Exit
        );
    }

    #[tokio::test]
    async fn a_third_party_ticket_corrected_in_weight_or_product_never_reaches_the_stock() {
        let world = World::new().linked();
        let mut request = world.request();
        request.third_party = true;
        let ticket = world.import_request(request).await;
        world.store.forget_writes();

        let corrected = correct(
            &world,
            UpdateTicketRequest {
                gross_weight_kg: Some(34_000),
                product: Some(Some(world.product_alias_of("3").id())),
                ..UpdateTicketRequest::new(ticket.id(), "Peso conferido")
            },
        )
        .await
        .unwrap()
        .data;

        assert_eq!(corrected.stock().status(), StockStatus::Skipped);
        assert_eq!(corrected.net_weight_kg(), 19_000);
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_code_of_another_scale_or_company_is_never_chosen() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;
        let other_scale = Uuid::now_v7();
        let other_company = Uuid::now_v7();
        let product_elsewhere = [
            ProductAlias::new(world.company_id, other_scale, "3", Some("SOJA")).unwrap(),
            ProductAlias::new(other_company, world.scale.id(), "9", Some("MILHO")).unwrap(),
        ];
        let discount_elsewhere = [
            DiscountAlias::new(world.company_id, other_scale, "1", Some("Umidade")).unwrap(),
            DiscountAlias::new(other_company, world.scale.id(), "9", Some("Quebra")).unwrap(),
        ];
        let participant_elsewhere = ParticipantAlias::new(
            other_company,
            world.scale.id(),
            PartnerType::Producer,
            "99",
            Some("Alheio"),
        )
        .unwrap();
        for alias in &product_elsewhere {
            world.store.add_product_alias(alias.clone());
        }
        for alias in &discount_elsewhere {
            world.store.add_discount_alias(alias.clone());
        }
        world
            .store
            .add_participant_alias(participant_elsewhere.clone());
        world.store.forget_writes();

        for alias in &product_elsewhere {
            assert!(matches!(
                correct(
                    &world,
                    UpdateTicketRequest {
                        product: Some(Some(alias.id())),
                        ..UpdateTicketRequest::new(ticket.id(), "Produto de fora")
                    },
                )
                .await,
                Err(UseCaseError::NotFound("product_alias"))
            ));
        }
        for alias in &discount_elsewhere {
            assert!(matches!(
                correct(
                    &world,
                    UpdateTicketRequest {
                        discounts: Some(vec![DiscountChoice {
                            alias_id: Some(alias.id()),
                            kind_id: None,
                            measured_value: None,
                            discount_percentage: None,
                            weight_kg: decimal("10"),
                        }]),
                        ..UpdateTicketRequest::new(ticket.id(), "Desconto de fora")
                    },
                )
                .await,
                Err(UseCaseError::NotFound("discount_alias"))
            ));
        }
        assert!(matches!(
            correct(
                &world,
                UpdateTicketRequest {
                    participants: vec![ParticipantChoice {
                        partner_type: PartnerType::Producer,
                        alias_id: Some(participant_elsewhere.id()),
                    }],
                    ..UpdateTicketRequest::new(ticket.id(), "Produtor de fora")
                },
            )
            .await,
            Err(UseCaseError::NotFound("participant_alias"))
        ));
        assert_unchanged(&world, &ticket);
    }

    #[tokio::test]
    async fn a_ticket_waiting_for_the_stock_takes_only_the_corrections_that_do_not_move_it() {
        for status in [StockStatus::Requested, StockStatus::ReversalRequested] {
            let world = World::new().linked();
            let ticket = world.ticket_in(status).await;

            let plate = correct(
                &world,
                UpdateTicketRequest {
                    tractor_plate: Some(Some("XYZ9A87".to_string())),
                    ..UpdateTicketRequest::new(ticket.id(), "Placa digitada errada")
                },
            )
            .await
            .unwrap()
            .data;
            let weight = correct(
                &world,
                UpdateTicketRequest {
                    gross_weight_kg: Some(34_000),
                    ..UpdateTicketRequest::new(ticket.id(), "Peso digitado errado")
                },
            )
            .await;

            assert_eq!(plate.stock(), ticket.stock(), "{status:?}");
            assert!(
                matches!(
                    weight,
                    Err(UseCaseError::Domain(DomainError::Rule {
                        code: "ticket_in_stock",
                        ..
                    }))
                ),
                "{status:?}"
            );
            let stored = world.store.ticket(ticket.id()).unwrap();
            assert_eq!(stored.corrections().len(), 1, "{status:?}");
            assert_eq!(stored.gross_weight_kg(), 33_000, "{status:?}");
            assert!(world.store.events().is_empty(), "{status:?}");
        }
    }

    #[tokio::test]
    async fn the_correction_is_signed_by_the_user_who_made_it_even_when_an_owner() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let boss = owner(world.company_id);

        let corrected = usecase(&world)
            .handle(
                &boss,
                UpdateTicketRequest {
                    scale_code: Some("48299".to_string()),
                    ..UpdateTicketRequest::new(ticket.id(), "Código digitado errado")
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(corrected.corrections()[0].user_id(), boss.user_id());
        assert_eq!(corrected.stock().status(), StockStatus::Rejected);
        assert_eq!(corrected.stock().rejection(), Some("insufficient_stock"));
        assert_eq!(world.store.actions()[0].actor, *boss.caller().kind());
    }

    #[tokio::test]
    async fn marking_a_ticket_waiting_for_links_as_third_party_skips_it_and_ends_its_alerts() {
        use crate::application::usecases::fixtures::system_caller;
        use crate::application::usecases::ticket::alert_awaiting::{
            AlertAwaitingTicketsRequest, AlertAwaitingTicketsUseCase,
        };

        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        world.store.update_ticket(ticket.id(), |stored| {
            *stored = stored
                .clone()
                .arrived_at(chrono::Utc::now() - chrono::Duration::hours(30));
        });
        let alerts = AlertAwaitingTicketsUseCase::new(world.store.clone());
        assert_eq!(
            alerts
                .handle(&system_caller(), AlertAwaitingTicketsRequest)
                .await
                .unwrap()
                .data
                .len(),
            1
        );
        world.store.update_ticket(ticket.id(), |stored| {
            *stored = stored
                .clone()
                .arrived_at(chrono::Utc::now() - chrono::Duration::hours(60));
        });
        world.store.forget_writes();

        let marked = correct(
            &world,
            UpdateTicketRequest {
                third_party: Some(true),
                ..UpdateTicketRequest::new(ticket.id(), "Caminhão de terceiro")
            },
        )
        .await
        .unwrap()
        .data;
        let after = alerts
            .handle(&system_caller(), AlertAwaitingTicketsRequest)
            .await
            .unwrap();

        assert_eq!(marked.stock().status(), StockStatus::Skipped);
        assert!(after.data.is_empty());
        assert!(world.store.events().is_empty());
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_ticket_deleted_at_the_scale_is_corrected_only_after_it_is_kept() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;
        world.detect_removal(ticket.id());
        let ticket = world.store.ticket(ticket.id()).unwrap();
        let plate = || UpdateTicketRequest {
            tractor_plate: Some(Some("xyz-9a87".to_string())),
            ..UpdateTicketRequest::new(ticket.id(), "Placa digitada errada")
        };

        assert!(matches!(
            correct(&world, plate()).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "ticket_removed_at_scale",
                ..
            }))
        ));
        assert_unchanged(&world, &ticket);

        world.give_removal_reason(ticket.id(), "test");
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket
                .keep_scale_removal(Uuid::now_v7(), chrono::Utc::now())
                .unwrap();
        });
        assert!(correct(&world, plate()).await.is_ok());
    }
}

#[cfg(test)]
mod manual_tests {
    use std::sync::Arc;

    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::closed_harvests::HarvestRef;
    use crate::application::ports::fakes::closed_harvests::FakeClosedHarvests;
    use crate::application::ports::product_catalog::CatalogProduct;
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::application::usecases::ticket::register_manual::{
        RegisterManualTicketRequest, RegisterManualTicketUseCase,
    };
    use crate::application::usecases::ticket::repost::{RepostTicketRequest, RepostTicketUseCase};
    use crate::application::usecases::ticket::repost_surplus::{
        RepostSurplusTicketsRequest, RepostSurplusTicketsUseCase,
    };
    use crate::enterprise::value_objects::stock_status::StockStatus;

    struct Setup {
        world: World,
        corn: Uuid,
    }

    fn setup() -> Setup {
        Setup {
            world: World::new(),
            corn: Uuid::now_v7(),
        }
    }

    impl Setup {
        fn sources(&self) -> TicketSources {
            TicketSources {
                products: Arc::new(self.world.products().with(
                    self.world.company_id,
                    CatalogProduct {
                        id: self.corn,
                        name: "Milho".to_string(),
                        measured_in_kilograms: true,
                        category: "grain".to_string(),
                        subcategory: Some("corn".to_string()),
                        unit: "kilogram".to_string(),
                    },
                )),
                ..self.world.sources()
            }
        }

        async fn manual(&self, gross: i32) -> Ticket {
            RegisterManualTicketUseCase::new(self.world.store.clone(), self.sources())
                .handle(
                    &owner(self.world.company_id),
                    RegisterManualTicketRequest {
                        direction: "inbound".to_string(),
                        product_id: self.world.soybean,
                        partners: vec![(PartnerType::Producer, self.world.marco)],
                        own_stock: false,
                        gross_weight_kg: gross,
                        tare_weight_kg: 15_000,
                        first_weighing_at: None,
                        second_weighing_at: "2026-10-13T09:20:00-03:00".parse().unwrap(),
                        tractor_plate: Some("ABC1D23".to_string()),
                        trailer_plates: Vec::new(),
                        harvest_id: None,
                        reason: Some("paper_ticket".to_string()),
                        reason_text: None,
                        source_document: Some("000123".to_string()),
                        weight_confirmed: gross >= 60_000,
                        discounts: Vec::new(),
                    },
                )
                .await
                .unwrap()
                .data
        }

        fn rejected(&self, ticket: &Ticket) {
            self.world.store.update_ticket(ticket.id(), |ticket| {
                ticket.record_rejected("insufficient_stock");
            });
            self.world.store.forget_writes();
        }

        fn closed_sources(&self) -> TicketSources {
            let day = |text: &str| text.parse::<chrono::NaiveDate>().unwrap();
            TicketSources {
                closed_harvests: Arc::new(
                    FakeClosedHarvests::default()
                        .with(
                            self.world.company_id,
                            self.world.soybean,
                            (day("2026-10-01"), day("2027-08-31")),
                            HarvestRef {
                                id: self.world.harvest,
                                name: "Soja 2026/27".to_string(),
                            },
                        )
                        .with(
                            self.world.company_id,
                            self.corn,
                            (day("2026-01-01"), day("2026-12-31")),
                            HarvestRef {
                                id: Uuid::now_v7(),
                                name: "Milho 2026".to_string(),
                            },
                        ),
                ),
                ..self.sources()
            }
        }

        async fn correct_in_closed(
            &self,
            request: UpdateTicketRequest,
        ) -> Result<Ticket, UseCaseError> {
            UpdateTicketUseCase::new(self.world.store.clone(), self.closed_sources())
                .handle(&member(self.world.company_id, &["ticket:update"]), request)
                .await
                .map(|response| response.data)
        }

        async fn correct(&self, request: UpdateTicketRequest) -> Result<Ticket, UseCaseError> {
            UpdateTicketUseCase::new(self.world.store.clone(), self.sources())
                .handle(&member(self.world.company_id, &["ticket:update"]), request)
                .await
                .map(|response| response.data)
        }
    }

    fn invalid_field(result: Result<Ticket, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn product_and_producer_change_through_registry_ids_while_out_of_the_stock() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);

        let corrected = s
            .correct(UpdateTicketRequest {
                product_id: Some(s.corn),
                partners: Some(vec![(PartnerType::Producer, Some(s.world.joao))]),
                ..UpdateTicketRequest::new(ticket.id(), "Produtor e produto errados")
            })
            .await
            .unwrap();

        let product = s
            .world
            .store
            .product_alias(corrected.product().unwrap().alias_id())
            .unwrap();
        assert_eq!(product.product_id(), Some(s.corn));
        assert!(product.name().is_none());
        let producer = corrected.participant(PartnerType::Producer).unwrap();
        assert!(producer.name().is_none());
        assert_eq!(
            s.world
                .store
                .participant_alias(producer.alias_id())
                .unwrap()
                .partner_id(),
            Some(s.world.joao)
        );
        assert_eq!(corrected.stock().status(), StockStatus::Rejected);
        let fields = corrected.corrections()[0].fields();
        assert!(fields.contains(&"product".to_string()), "{fields:?}");
        assert!(
            fields.contains(&"participants.producer".to_string()),
            "{fields:?}"
        );
    }

    #[tokio::test]
    async fn a_field_that_moves_the_stock_is_refused_while_the_ticket_is_in_the_stock() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        assert_eq!(ticket.stock().status(), StockStatus::Requested);

        let refused = s
            .correct(UpdateTicketRequest {
                product_id: Some(s.corn),
                ..UpdateTicketRequest::new(ticket.id(), "Produto errado")
            })
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "ticket_in_stock",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_scale_fields_are_refused_on_a_manual_ticket() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        let alias = ticket.product().unwrap().alias_id();
        let cases = [
            (
                UpdateTicketRequest {
                    scale_code: Some("M-9".to_string()),
                    ..UpdateTicketRequest::new(ticket.id(), "Número errado")
                },
                "scale_code",
            ),
            (
                UpdateTicketRequest {
                    third_party: Some(true),
                    ..UpdateTicketRequest::new(ticket.id(), "Pesagem avulsa")
                },
                "third_party",
            ),
            (
                UpdateTicketRequest {
                    product: Some(Some(alias)),
                    ..UpdateTicketRequest::new(ticket.id(), "Produto errado")
                },
                "product",
            ),
            (
                UpdateTicketRequest {
                    participants: vec![ParticipantChoice {
                        partner_type: PartnerType::Driver,
                        alias_id: None,
                    }],
                    ..UpdateTicketRequest::new(ticket.id(), "Motorista errado")
                },
                "participants",
            ),
        ];
        for (request, field) in cases {
            assert_eq!(invalid_field(s.correct(request).await), field);
        }
    }

    #[tokio::test]
    async fn the_registry_fields_are_refused_on_a_scale_ticket() {
        let s = setup();
        let ticket = s.world.import(&owner(s.world.company_id)).await;
        let cases = [
            (
                UpdateTicketRequest {
                    product_id: Some(s.corn),
                    ..UpdateTicketRequest::new(ticket.id(), "Produto errado")
                },
                "product_id",
            ),
            (
                UpdateTicketRequest {
                    partners: Some(vec![(PartnerType::Producer, Some(s.world.joao))]),
                    ..UpdateTicketRequest::new(ticket.id(), "Produtor errado")
                },
                "partners",
            ),
            (
                UpdateTicketRequest {
                    own_stock: Some(true),
                    ..UpdateTicketRequest::new(ticket.id(), "Estoque da companhia")
                },
                "own_stock",
            ),
            (
                UpdateTicketRequest {
                    source_document: Some(Some("1".to_string())),
                    ..UpdateTicketRequest::new(ticket.id(), "Documento")
                },
                "source_document",
            ),
            (
                UpdateTicketRequest {
                    weight_confirmed: Some(true),
                    ..UpdateTicketRequest::new(ticket.id(), "Peso confirmado")
                },
                "weight_confirmed",
            ),
        ];
        for (request, field) in cases {
            assert_eq!(invalid_field(s.correct(request).await), field);
        }
    }

    #[tokio::test]
    async fn a_scale_ticket_correction_choosing_a_manual_alias_is_not_found() {
        let s = setup();
        let manual = s.manual(45_000).await;
        let scale_ticket = s.world.import(&owner(s.world.company_id)).await;
        s.rejected(&scale_ticket);

        let refused = s
            .correct(UpdateTicketRequest {
                product: Some(Some(manual.product().unwrap().alias_id())),
                ..UpdateTicketRequest::new(scale_ticket.id(), "Produto errado")
            })
            .await;

        assert!(matches!(refused, Err(UseCaseError::NotFound(_))));
    }

    #[tokio::test]
    async fn a_gross_weight_from_60_tonnes_needs_the_confirmation_and_above_100_is_invalid() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        let raise = |gross: i32, confirmed: Option<bool>| UpdateTicketRequest {
            gross_weight_kg: Some(gross),
            weight_confirmed: confirmed,
            ..UpdateTicketRequest::new(ticket.id(), "Peso digitado errado")
        };

        assert!(matches!(
            s.correct(raise(60_000, None)).await,
            Err(UseCaseError::FieldRule {
                code: "weight_confirmation_required",
                field: "gross_weight_kg",
                ..
            })
        ));
        assert_eq!(
            invalid_field(s.correct(raise(100_001, Some(true))).await),
            "gross_weight_kg"
        );
        let corrected = s.correct(raise(60_000, Some(true))).await.unwrap();
        assert_eq!(corrected.gross_weight_kg(), 60_000);

        let plate_only = s
            .correct(UpdateTicketRequest {
                tractor_plate: Some(Some("XYZ9A87".to_string())),
                ..UpdateTicketRequest::new(ticket.id(), "Placa digitada errada")
            })
            .await
            .unwrap();
        assert_eq!(plate_only.tractor_plate().unwrap().as_str(), "XYZ9A87");
    }

    #[tokio::test]
    async fn a_sixth_trailer_plate_and_a_future_weighing_are_invalid() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);

        assert_eq!(
            invalid_field(
                s.correct(UpdateTicketRequest {
                    trailer_plates: Some((0..6).map(|index| format!("AAA{index}")).collect()),
                    ..UpdateTicketRequest::new(ticket.id(), "Placas")
                })
                .await
            ),
            "trailer_plates"
        );
        assert_eq!(
            invalid_field(
                s.correct(UpdateTicketRequest {
                    second_weighing_at: Some(Utc::now() + chrono::Duration::hours(1)),
                    ..UpdateTicketRequest::new(ticket.id(), "Data errada")
                })
                .await
            ),
            "second_weighing_at"
        );
    }

    #[tokio::test]
    async fn the_producer_is_a_partner_or_the_own_stock_never_both_or_neither() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);

        for request in [
            UpdateTicketRequest {
                partners: Some(vec![(PartnerType::Producer, Some(s.world.joao))]),
                own_stock: Some(true),
                ..UpdateTicketRequest::new(ticket.id(), "Produtor")
            },
            UpdateTicketRequest {
                partners: Some(vec![(PartnerType::Producer, None)]),
                ..UpdateTicketRequest::new(ticket.id(), "Produtor")
            },
        ] {
            assert_eq!(invalid_field(s.correct(request).await), "partners.producer");
        }
        let own = s
            .correct(UpdateTicketRequest {
                own_stock: Some(true),
                ..UpdateTicketRequest::new(ticket.id(), "Estoque da companhia")
            })
            .await
            .unwrap();
        let producer = own.participant(PartnerType::Producer).unwrap();
        assert!(
            s.world
                .store
                .participant_alias(producer.alias_id())
                .unwrap()
                .own_stock()
        );
    }

    #[tokio::test]
    async fn a_partner_whose_manual_link_was_purged_is_not_found() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        let alias = ticket
            .participant(PartnerType::Producer)
            .unwrap()
            .alias_id();
        let driver_choice = |id| UpdateTicketRequest {
            partners: Some(vec![(PartnerType::Driver, Some(id))]),
            ..UpdateTicketRequest::new(ticket.id(), "Motorista")
        };
        s.correct(driver_choice(s.world.joao)).await.unwrap();
        let driver = s
            .world
            .store
            .participant_aliases()
            .into_iter()
            .find(|candidate| {
                candidate.partner_type() == PartnerType::Driver
                    && candidate.id() != alias
                    && candidate.external_id() == s.world.joao.to_string()
            })
            .unwrap();
        s.world.store.update_participant_alias(driver.id(), |alias| {
            alias
                .relink(crate::enterprise::value_objects::participant_link::ParticipantLink::Unlinked)
                .unwrap();
        });

        assert!(
            s.correct(UpdateTicketRequest {
                partners: Some(vec![(PartnerType::Driver, None)]),
                ..UpdateTicketRequest::new(ticket.id(), "Sem motorista")
            })
            .await
            .is_ok()
        );
        assert!(matches!(
            s.correct(driver_choice(s.world.joao)).await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn a_correction_refuses_a_source_document_above_60_characters_and_keeps_the_ticket() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.world.store.forget_writes();

        let refused = s
            .correct(UpdateTicketRequest {
                source_document: Some(Some("1".repeat(61))),
                ..UpdateTicketRequest::new(ticket.id(), "Documento errado")
            })
            .await;
        let accepted = s
            .correct(UpdateTicketRequest {
                source_document: Some(Some("1".repeat(60))),
                ..UpdateTicketRequest::new(ticket.id(), "Documento errado")
            })
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid { field: "source_document", message }))
                if message == "Use no máximo 60 caracteres."
        ));
        assert!(accepted.is_ok());
    }

    #[tokio::test]
    async fn the_update_record_lists_the_manual_personal_fields_and_the_document_change() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.world.store.forget_writes();

        let corrected = s
            .correct(UpdateTicketRequest {
                source_document: Some(Some("NF 999".to_string())),
                ..UpdateTicketRequest::new(ticket.id(), "Documento errado")
            })
            .await
            .unwrap();

        assert_eq!(corrected.corrections()[0].fields(), ["source_document"]);
        assert_eq!(
            corrected
                .manual()
                .unwrap()
                .source_document
                .as_ref()
                .unwrap()
                .text(),
            "NF 999"
        );
        let action = &s.world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.update");
        assert_eq!(
            action.before.as_ref().unwrap()["manual"]["source_document"],
            "000123"
        );
        assert_eq!(
            action.after.as_ref().unwrap()["manual"]["source_document"],
            "NF 999"
        );
        for field in [
            "/manual/reason_text",
            "/manual/source_document",
            "/tractor_plate",
        ] {
            assert!(
                action.personal_fields.contains(&field.to_string()),
                "{field}"
            );
        }
        assert_eq!(action.subject_ids, [s.world.marco]);
    }

    fn closed(result: Result<Ticket, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Refused {
                code: "manual_ticket_harvest_closed",
                message,
                ..
            }) => message,
            other => panic!("expected a closed harvest, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_correction_of_the_date_product_or_direction_into_a_closed_harvest_is_refused() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        let ticket = s.world.store.ticket(ticket.id()).unwrap();
        s.world.store.forget_writes();
        let cases = [
            UpdateTicketRequest {
                second_weighing_at: Some("2026-10-20T09:20:00-03:00".parse().unwrap()),
                first_weighing_at: Some("2026-10-20T09:00:00-03:00".parse().unwrap()),
                ..UpdateTicketRequest::new(ticket.id(), "Data errada")
            },
            UpdateTicketRequest {
                product_id: Some(s.corn),
                ..UpdateTicketRequest::new(ticket.id(), "Produto errado")
            },
            UpdateTicketRequest {
                direction: Some("outbound".to_string()),
                ..UpdateTicketRequest::new(ticket.id(), "Sentido errado")
            },
        ];
        let mut messages = Vec::new();
        for request in cases {
            messages.push(closed(s.correct_in_closed(request).await));
        }

        assert_eq!(
            messages,
            [
                "A safra Soja 2026/27 está fechada. Um dono precisa reabrir a safra para lançar um ticket nela.",
                "A safra Milho 2026 está fechada. Um dono precisa reabrir a safra para lançar um ticket nela.",
                "A safra Soja 2026/27 está fechada. Um dono precisa reabrir a safra para lançar um ticket nela.",
            ]
        );
        assert_eq!(s.world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(s.world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_correction_that_changes_neither_date_product_nor_direction_is_not_checked() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        let ticket = s.world.store.ticket(ticket.id()).unwrap();

        let corrected = s
            .correct_in_closed(UpdateTicketRequest {
                tractor_plate: Some(Some("XYZ9A87".to_string())),
                tare_weight_kg: Some(14_000),
                ..UpdateTicketRequest::new(ticket.id(), "Placa e tara")
            })
            .await
            .unwrap();

        assert_eq!(corrected.tare_weight_kg(), 14_000);
    }

    #[tokio::test]
    async fn a_persons_repost_into_a_closed_harvest_is_refused_and_the_system_repost_passes() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        let ticket = s.world.store.ticket(ticket.id()).unwrap();
        s.world.store.forget_writes();

        let refused = RepostTicketUseCase::new(s.world.store.clone(), s.closed_sources())
            .handle(
                &member(s.world.company_id, &["ticket:update"]),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: None,
                },
            )
            .await
            .map(|response| response.data);
        assert_eq!(
            closed(refused),
            "A safra Soja 2026/27 está fechada. Um dono precisa reabrir a safra para lançar um ticket nela."
        );
        assert_eq!(s.world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(s.world.store.events().is_empty());

        let reposted = RepostSurplusTicketsUseCase::new(s.world.store.clone(), s.world.aliases())
            .handle(
                &crate::application::usecases::fixtures::system(s.world.company_id),
                RepostSurplusTicketsRequest {
                    harvest_id: s.world.harvest,
                    ticket_ids: vec![ticket.id()],
                    inbox: crate::application::usecases::fixtures::inbox("weighing.test"),
                },
            )
            .await
            .unwrap();
        assert_eq!(reposted.data.len(), 1);
        assert_eq!(
            s.world.store.ticket(ticket.id()).unwrap().stock().status(),
            StockStatus::Requested
        );
    }

    #[tokio::test]
    async fn another_companys_product_or_producer_is_not_found_on_a_manual_correction() {
        let s = setup();
        let other = World::new();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        let ticket = s.world.store.ticket(ticket.id()).unwrap();

        for request in [
            UpdateTicketRequest {
                product_id: Some(other.soybean),
                ..UpdateTicketRequest::new(ticket.id(), "Produto")
            },
            UpdateTicketRequest {
                partners: Some(vec![(PartnerType::Producer, Some(other.marco))]),
                ..UpdateTicketRequest::new(ticket.id(), "Produtor")
            },
        ] {
            assert!(matches!(
                s.correct(request).await,
                Err(UseCaseError::NotFound("product" | "partner"))
            ));
        }
        assert_eq!(s.world.store.ticket(ticket.id()).unwrap(), ticket);
    }

    #[tokio::test]
    async fn the_weight_gate_only_looks_at_a_changed_gross_weight_and_its_exact_bounds() {
        let s = setup();
        let heavy = s.manual(70_000).await;
        s.rejected(&heavy);

        let same_gross = s
            .correct(UpdateTicketRequest {
                gross_weight_kg: Some(70_000),
                tractor_plate: Some(Some("XYZ9A87".to_string())),
                ..UpdateTicketRequest::new(heavy.id(), "Placa digitada errada")
            })
            .await
            .unwrap();
        assert_eq!(same_gross.gross_weight_kg(), 70_000);

        for (gross, confirmed, accepted) in [
            (59_999, None, true),
            (100_000, Some(true), true),
            (100_000, None, false),
            (100_001, Some(true), false),
        ] {
            s.rejected(&heavy);
            let result = s
                .correct(UpdateTicketRequest {
                    gross_weight_kg: Some(gross),
                    weight_confirmed: confirmed,
                    ..UpdateTicketRequest::new(heavy.id(), "Peso digitado errado")
                })
                .await;
            assert_eq!(result.is_ok(), accepted, "{gross} {confirmed:?}");
        }
    }

    #[tokio::test]
    async fn a_correction_needs_ticket_update_and_never_reaches_another_company() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        let request = || UpdateTicketRequest {
            tractor_plate: Some(None),
            ..UpdateTicketRequest::new(ticket.id(), "Sem placa")
        };
        let usecase = UpdateTicketUseCase::new(s.world.store.clone(), s.sources());

        for actor in [
            member(s.world.company_id, &["manual_ticket:create", "ticket:read"]),
            crate::application::usecases::fixtures::integration(
                s.world.company_id,
                &["ticket:update", "manual_ticket:create"],
            ),
        ] {
            assert!(matches!(
                usecase.handle(&actor, request()).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        let stranger = member(Uuid::now_v7(), &["ticket:update"]);
        assert!(matches!(
            usecase.handle(&stranger, request()).await,
            Err(UseCaseError::NotFound(_))
        ));
        let theirs = UpdateTicketRequest {
            partners: Some(vec![(PartnerType::Carrier, Some(s.world.joao))]),
            ..UpdateTicketRequest::new(ticket.id(), "Parceiro de outra empresa")
        };
        assert!(matches!(
            usecase.handle(&stranger, theirs).await,
            Err(UseCaseError::NotFound(_))
        ));
        assert!(s.world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_corrected_product_must_exist_and_be_measured_in_kilograms() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);

        let unknown = s
            .correct(UpdateTicketRequest {
                product_id: Some(Uuid::now_v7()),
                ..UpdateTicketRequest::new(ticket.id(), "Produto errado")
            })
            .await;
        assert!(matches!(unknown, Err(UseCaseError::NotFound("product"))));
        let liquid = s
            .correct(UpdateTicketRequest {
                product_id: Some(s.world.diesel),
                ..UpdateTicketRequest::new(ticket.id(), "Produto errado")
            })
            .await;
        assert!(matches!(
            liquid,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_not_in_kilograms",
                ..
            }))
        ));
        let corn = s
            .correct(UpdateTicketRequest {
                product_id: Some(s.corn),
                ..UpdateTicketRequest::new(ticket.id(), "Produto errado")
            })
            .await
            .unwrap();
        assert_ne!(
            corn.product().unwrap().alias_id(),
            ticket.product().unwrap().alias_id()
        );
    }

    #[tokio::test]
    async fn a_correction_keeps_the_number_the_reason_and_the_creator() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);

        let corrected = s
            .correct(UpdateTicketRequest {
                tare_weight_kg: Some(14_000),
                ..UpdateTicketRequest::new(ticket.id(), "Tara digitada errada")
            })
            .await
            .unwrap();

        assert_eq!(corrected.manual(), ticket.manual());
        assert_eq!(corrected.scale_code(), "M-1");
        assert_eq!(corrected.scale_id(), ticket.scale_id());
        assert!(!corrected.third_party());
    }

    #[tokio::test]
    async fn a_correction_to_a_date_outside_every_closing_is_accepted_on_a_manual_ticket() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);

        let corrected = s
            .correct_in_closed(UpdateTicketRequest {
                second_weighing_at: Some("2026-09-15T09:20:00-03:00".parse().unwrap()),
                first_weighing_at: Some("2026-09-15T09:00:00-03:00".parse().unwrap()),
                ..UpdateTicketRequest::new(ticket.id(), "Data errada")
            })
            .await
            .unwrap();

        assert_eq!(
            corrected.second_weighing_at(),
            "2026-09-15T09:20:00-03:00"
                .parse::<DateTime<Utc>>()
                .unwrap()
        );
    }

    #[tokio::test]
    async fn the_closed_harvest_lock_never_applies_to_a_scale_ticket() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let day = |text: &str| text.parse::<chrono::NaiveDate>().unwrap();
        let sources = TicketSources {
            closed_harvests: Arc::new(FakeClosedHarvests::default().with(
                world.company_id,
                world.soybean,
                (day("2020-01-01"), day("2035-12-31")),
                HarvestRef {
                    id: world.harvest,
                    name: "Soja".to_string(),
                },
            )),
            ..world.sources()
        };
        let actor = member(world.company_id, &["ticket:update"]);

        let corrected = UpdateTicketUseCase::new(world.store.clone(), sources.clone())
            .handle(
                &actor,
                UpdateTicketRequest {
                    direction: Some("outbound".to_string()),
                    ..UpdateTicketRequest::new(ticket.id(), "Sentido errado")
                },
            )
            .await;
        assert!(corrected.is_ok(), "{:?}", corrected.err());

        let reposted = RepostTicketUseCase::new(world.store.clone(), sources)
            .handle(
                &actor,
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: None,
                },
            )
            .await;
        assert!(reposted.is_ok(), "{:?}", reposted.err());
    }

    #[tokio::test]
    async fn a_manual_repost_with_a_chosen_closed_harvest_is_refused_and_an_open_one_passes() {
        let s = setup();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        let repost = |sources: TicketSources, harvest_id: Option<Option<Uuid>>| {
            let store = s.world.store.clone();
            let actor = member(s.world.company_id, &["ticket:update"]);
            let id = ticket.id();
            async move {
                RepostTicketUseCase::new(store, sources)
                    .handle(&actor, RepostTicketRequest { id, harvest_id })
                    .await
                    .map(|response| response.data)
            }
        };

        let chosen = repost(s.closed_sources(), Some(Some(s.world.harvest))).await;
        assert!(chosen.is_err());
        assert_eq!(
            closed(chosen),
            "A safra Soja 2026/27 está fechada. Um dono precisa reabrir a safra para lançar um ticket nela."
        );
        let open = repost(s.sources(), None).await.unwrap();
        assert_eq!(open.stock().status(), StockStatus::Requested);
    }

    fn kind_choice(kind_id: Uuid, kg: &str) -> DiscountChoice {
        DiscountChoice {
            alias_id: None,
            kind_id: Some(kind_id),
            measured_value: None,
            discount_percentage: None,
            weight_kg: kg.parse().unwrap(),
        }
    }

    async fn set_moisture(world: &World, id: Uuid, moisture: bool) {
        crate::application::usecases::manual_discount_kind::update::UpdateManualDiscountKindUseCase::new(
            world.store.clone(),
        )
        .handle(
            &owner(world.company_id),
            crate::application::usecases::manual_discount_kind::update::UpdateManualDiscountKindRequest {
                id,
                name: None,
                moisture: Some(moisture),
                unit: None,
            },
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_manual_correction_keeps_the_stored_flag_of_a_kept_kind_and_a_new_kind_takes_the_current_mark()
     {
        let s = setup();
        let creator = owner(s.world.company_id);
        let umidade = crate::application::usecases::manual_discount_kind::test_kind(
            &s.world.store,
            &creator,
            "Umidade",
            true,
        )
        .await
        .id();
        let impureza = crate::application::usecases::manual_discount_kind::test_kind(
            &s.world.store,
            &creator,
            "Impureza",
            false,
        )
        .await
        .id();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        s.correct(UpdateTicketRequest {
            discounts: Some(vec![kind_choice(umidade, "100")]),
            ..UpdateTicketRequest::new(ticket.id(), "Faltou o desconto")
        })
        .await
        .unwrap();
        set_moisture(&s.world, umidade, false).await;
        set_moisture(&s.world, impureza, true).await;

        let corrected = s
            .correct(UpdateTicketRequest {
                discounts: Some(vec![
                    kind_choice(umidade, "150"),
                    kind_choice(impureza, "20"),
                ]),
                ..UpdateTicketRequest::new(ticket.id(), "Peso do desconto errado")
            })
            .await
            .unwrap();

        let discounts = corrected.discounts();
        assert_eq!(discounts[0].alias_id(), umidade);
        assert_eq!(discounts[0].moisture(), Some(true));
        assert_eq!(discounts[0].weight_grams(), 150_000);
        assert_eq!(discounts[1].moisture(), Some(true));
        assert_eq!(
            corrected.corrections().last().unwrap().fields(),
            ["discounts"]
        );
    }

    #[tokio::test]
    async fn a_manual_correction_refuses_alias_ids_unknown_kinds_and_outbound_discounts() {
        let s = setup();
        s.world.import(&owner(s.world.company_id)).await;
        let scale_code = s.world.store.discount_aliases()[0].id();
        let umidade = crate::application::usecases::manual_discount_kind::test_kind(
            &s.world.store,
            &owner(s.world.company_id),
            "Umidade",
            true,
        )
        .await
        .id();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        let before = s.world.store.ticket(ticket.id()).unwrap();

        let alias = s
            .correct(UpdateTicketRequest {
                discounts: Some(vec![DiscountChoice {
                    alias_id: Some(umidade),
                    kind_id: None,
                    measured_value: None,
                    discount_percentage: None,
                    weight_kg: Decimal::from(10),
                }]),
                ..UpdateTicketRequest::new(ticket.id(), "Faltou o desconto")
            })
            .await;
        let scale = s
            .correct(UpdateTicketRequest {
                discounts: Some(vec![kind_choice(scale_code, "10")]),
                ..UpdateTicketRequest::new(ticket.id(), "Faltou o desconto")
            })
            .await;
        let outbound = s
            .correct(UpdateTicketRequest {
                direction: Some("outbound".to_string()),
                discounts: Some(vec![kind_choice(umidade, "10")]),
                ..UpdateTicketRequest::new(ticket.id(), "Era saída")
            })
            .await;

        assert_eq!(invalid_field(alias), "discounts");
        assert!(matches!(
            scale,
            Err(UseCaseError::NotFound("manual_discount_kind"))
        ));
        assert_eq!(invalid_field(outbound), "discounts");
        assert_eq!(s.world.store.ticket(ticket.id()).unwrap(), before);
    }

    #[tokio::test]
    async fn a_scale_ticket_correction_refuses_a_kind_id() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;

        let result = UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &member(world.company_id, &["ticket:update"]),
                UpdateTicketRequest {
                    discounts: Some(vec![kind_choice(Uuid::now_v7(), "10")]),
                    ..UpdateTicketRequest::new(ticket.id(), "Desconto errado")
                },
            )
            .await
            .map(|response| response.data);

        assert_eq!(invalid_field(result), "discounts");
    }

    async fn new_kind(s: &Setup, name: &str, moisture: bool) -> Uuid {
        crate::application::usecases::manual_discount_kind::test_kind(
            &s.world.store,
            &owner(s.world.company_id),
            name,
            moisture,
        )
        .await
        .id()
    }

    async fn with_discounts(s: &Setup, kinds: &[(Uuid, &str)]) -> Ticket {
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        s.correct(UpdateTicketRequest {
            discounts: Some(
                kinds
                    .iter()
                    .map(|(kind, kg)| kind_choice(*kind, kg))
                    .collect(),
            ),
            ..UpdateTicketRequest::new(ticket.id(), "Faltou o desconto")
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn an_empty_list_takes_off_every_discount_of_a_manual_ticket() {
        let s = setup();
        let umidade = new_kind(&s, "Umidade", true).await;
        let ticket = with_discounts(&s, &[(umidade, "100")]).await;
        assert_eq!(ticket.final_weight_grams(), 30_000_000 - 100_000);

        let corrected = s
            .correct(UpdateTicketRequest {
                discounts: Some(Vec::new()),
                ..UpdateTicketRequest::new(ticket.id(), "Desconto lançado sem querer")
            })
            .await
            .unwrap();

        assert!(corrected.discounts().is_empty());
        assert_eq!(corrected.final_weight_grams(), 30_000_000);
        assert_eq!(
            corrected.corrections().last().unwrap().fields(),
            ["discounts"]
        );
    }

    #[tokio::test]
    async fn a_kind_taken_off_and_put_back_takes_the_mark_it_has_by_then() {
        let s = setup();
        let umidade = new_kind(&s, "Umidade", true).await;
        let impureza = new_kind(&s, "Impureza", false).await;
        let ticket = with_discounts(&s, &[(umidade, "100")]).await;
        set_moisture(&s.world, umidade, false).await;

        let swapped = s
            .correct(UpdateTicketRequest {
                discounts: Some(vec![kind_choice(impureza, "30")]),
                ..UpdateTicketRequest::new(ticket.id(), "Era outro desconto")
            })
            .await
            .unwrap();
        let back = s
            .correct(UpdateTicketRequest {
                discounts: Some(vec![
                    kind_choice(impureza, "30"),
                    kind_choice(umidade, "100"),
                ]),
                ..UpdateTicketRequest::new(ticket.id(), "Os dois descontos")
            })
            .await
            .unwrap();

        assert_eq!(swapped.discounts().len(), 1);
        assert_eq!(swapped.discounts()[0].moisture(), Some(false));
        assert_eq!(back.discounts()[0].alias_id(), impureza);
        assert_eq!(back.discounts()[1].alias_id(), umidade);
        assert_eq!(back.discounts()[1].moisture(), Some(false));
    }

    #[tokio::test]
    async fn a_correction_that_leaves_the_discounts_alone_keeps_their_stored_flags() {
        let s = setup();
        let umidade = new_kind(&s, "Umidade", true).await;
        let ticket = with_discounts(&s, &[(umidade, "100")]).await;
        set_moisture(&s.world, umidade, false).await;

        let corrected = s
            .correct(UpdateTicketRequest {
                tractor_plate: Some(Some("XYZ9A87".to_string())),
                ..UpdateTicketRequest::new(ticket.id(), "Placa digitada errada")
            })
            .await
            .unwrap();

        assert_eq!(corrected.discounts().len(), 1);
        assert_eq!(corrected.discounts()[0].moisture(), Some(true));
        assert_eq!(corrected.discounts()[0].weight_grams(), 100_000);
    }

    #[tokio::test]
    async fn a_correction_refuses_a_repeated_kind_and_discounts_above_the_net_weight() {
        let s = setup();
        let umidade = new_kind(&s, "Umidade", true).await;
        let impureza = new_kind(&s, "Impureza", false).await;
        let ticket = with_discounts(&s, &[(umidade, "100")]).await;
        let before = s.world.store.ticket(ticket.id()).unwrap();

        let repeated = s
            .correct(UpdateTicketRequest {
                discounts: Some(vec![kind_choice(umidade, "10"), kind_choice(umidade, "20")]),
                ..UpdateTicketRequest::new(ticket.id(), "Desconto repetido")
            })
            .await;
        let heavy = s
            .correct(UpdateTicketRequest {
                discounts: Some(vec![
                    kind_choice(umidade, "20000"),
                    kind_choice(impureza, "10000.001"),
                ]),
                ..UpdateTicketRequest::new(ticket.id(), "Descontos pesados")
            })
            .await;

        assert_eq!(invalid_field(repeated), "discounts");
        assert_eq!(invalid_field(heavy), "discounts");
        assert_eq!(s.world.store.ticket(ticket.id()).unwrap(), before);
        let exact = s
            .correct(UpdateTicketRequest {
                discounts: Some(vec![
                    kind_choice(umidade, "20000"),
                    kind_choice(impureza, "10000"),
                ]),
                ..UpdateTicketRequest::new(ticket.id(), "Descontos até o líquido")
            })
            .await
            .unwrap();
        assert_eq!(exact.final_weight_grams(), 0);
    }

    #[tokio::test]
    async fn a_correction_refuses_discount_weights_with_four_decimals_or_below_zero() {
        let s = setup();
        let umidade = new_kind(&s, "Umidade", true).await;
        let ticket = with_discounts(&s, &[(umidade, "100")]).await;

        for kg in ["1.0001", "-1"] {
            let result = s
                .correct(UpdateTicketRequest {
                    discounts: Some(vec![kind_choice(umidade, kg)]),
                    ..UpdateTicketRequest::new(ticket.id(), "Peso do desconto errado")
                })
                .await;
            assert_eq!(invalid_field(result), "discounts.0.weight_kg", "{kg}");
        }
        assert_eq!(
            s.world.store.ticket(ticket.id()).unwrap().discounts()[0].weight_grams(),
            100_000
        );
    }

    #[tokio::test]
    async fn a_kind_of_another_company_is_not_found_on_a_correction() {
        let s = setup();
        let elsewhere = crate::application::usecases::manual_discount_kind::test_kind(
            &s.world.store,
            &owner(Uuid::now_v7()),
            "Umidade",
            true,
        )
        .await
        .id();
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);

        let result = s
            .correct(UpdateTicketRequest {
                discounts: Some(vec![kind_choice(elsewhere, "10")]),
                ..UpdateTicketRequest::new(ticket.id(), "Faltou o desconto")
            })
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("manual_discount_kind"))
        ));
        assert!(
            s.world
                .store
                .ticket(ticket.id())
                .unwrap()
                .discounts()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn a_discount_naming_both_a_code_and_a_kind_is_refused_on_a_manual_ticket() {
        let s = setup();
        let umidade = new_kind(&s, "Umidade", true).await;
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);

        let result = s
            .correct(UpdateTicketRequest {
                discounts: Some(vec![DiscountChoice {
                    alias_id: Some(umidade),
                    ..kind_choice(umidade, "10")
                }]),
                ..UpdateTicketRequest::new(ticket.id(), "Faltou o desconto")
            })
            .await;

        assert_eq!(invalid_field(result), "discounts");
        assert!(
            s.world
                .store
                .ticket(ticket.id())
                .unwrap()
                .discounts()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn a_discount_with_neither_a_code_nor_a_kind_asks_for_the_right_choice() {
        let s = setup();
        let umidade = new_kind(&s, "Umidade", true).await;
        let ticket = s.manual(45_000).await;
        s.rejected(&ticket);
        let neither = DiscountChoice {
            kind_id: None,
            ..kind_choice(umidade, "10")
        };

        let manual = s
            .correct(UpdateTicketRequest {
                discounts: Some(vec![DiscountChoice {
                    kind_id: None,
                    ..kind_choice(umidade, "10")
                }]),
                ..UpdateTicketRequest::new(ticket.id(), "Faltou o desconto")
            })
            .await;
        let scale = World::new();
        let imported = scale.import(&owner(scale.company_id)).await;
        let on_scale = UpdateTicketUseCase::new(scale.store.clone(), scale.sources())
            .handle(
                &member(scale.company_id, &["ticket:update"]),
                UpdateTicketRequest {
                    discounts: Some(vec![neither]),
                    ..UpdateTicketRequest::new(imported.id(), "Faltou o desconto")
                },
            )
            .await
            .map(|response| response.data);

        match (manual, on_scale) {
            (
                Err(UseCaseError::Domain(DomainError::Invalid { message: first, .. })),
                Err(UseCaseError::Domain(DomainError::Invalid {
                    message: second, ..
                })),
            ) => {
                assert_eq!(first, "Escolha o tipo de desconto.");
                assert_eq!(second, "Escolha o código do desconto.");
            }
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_gross_weight_that_leaves_less_than_the_discounts_is_refused() {
        let s = setup();
        let umidade = new_kind(&s, "Umidade", true).await;
        let ticket = with_discounts(&s, &[(umidade, "600")]).await;

        let result = s
            .correct(UpdateTicketRequest {
                gross_weight_kg: Some(15_500),
                ..UpdateTicketRequest::new(ticket.id(), "Peso bruto errado")
            })
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid { .. }))
        ));
        assert_eq!(
            s.world
                .store
                .ticket(ticket.id())
                .unwrap()
                .final_weight_grams(),
            30_000_000 - 600_000
        );
    }

    #[tokio::test]
    async fn a_correction_of_the_discounts_records_the_kinds_and_their_flags_in_the_audit() {
        let s = setup();
        let umidade = new_kind(&s, "Umidade", true).await;
        let ticket = with_discounts(&s, &[(umidade, "100")]).await;
        set_moisture(&s.world, umidade, false).await;
        s.world.store.forget_writes();

        s.correct(UpdateTicketRequest {
            discounts: Some(vec![kind_choice(umidade, "150")]),
            ..UpdateTicketRequest::new(ticket.id(), "Peso do desconto errado")
        })
        .await
        .unwrap();

        let action = s.world.store.actions().pop().unwrap();
        assert_eq!(action.action, "weighing.ticket.update");
        let before = &action.before.as_ref().unwrap()["discounts"][0];
        let after = &action.after.as_ref().unwrap()["discounts"][0];
        assert_eq!(before["kind_id"], serde_json::json!(umidade));
        assert_eq!(before["moisture"], true);
        assert_eq!(after["kind_id"], serde_json::json!(umidade));
        assert_eq!(after["moisture"], true);
        assert_ne!(before["weight_kg"], after["weight_kg"]);
    }
}
