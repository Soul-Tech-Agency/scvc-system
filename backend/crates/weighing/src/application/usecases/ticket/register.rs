use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::{ActionPerformed, ScaleReviewKind};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::awaiting_alert::{Clock, alert_request, system_clock};
use super::decide_manual::APPROVE_MANUAL_PERMISSION;
use super::{
    TicketAliasMap, TicketLabels, TicketSources, personal_fields, review_notice,
    scale_change_action, scale_change_json, stock_requested, ticket_json,
};
use crate::application::repositories::traits::ticket_repository::{
    Admission, ScaleEvent, TicketAliases, TicketRepository,
};
use crate::application::usecases::{conflict, unique};
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::entities::product_alias::ProductAlias;
use crate::enterprise::entities::scale::{Scale, ScaleKind};
use crate::enterprise::entities::ticket::{
    Discount, LastVersion, Participant, ParticipantChange, Ticket, TicketChanges, TicketDraft,
    TicketProduct,
};
use crate::enterprise::value_objects::awaiting_alert::AwaitingAlertMode;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::scale_review::ScaleChangeStatus;
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::enterprise::value_objects::text::EVENT_ID;
use crate::enterprise::value_objects::ticket_import::{
    CodeDraft, DiscountDraft, ImportDraft, ParticipantDraft, TicketImport,
};
use crate::enterprise::value_objects::weights::moment;

const RESENT_AFTER_REMOVAL: &str =
    "Este ticket foi removido do sistema e não pode ser recebido de novo.";
const EVENT_REUSED: &str = "Este evento da balança já foi recebido com outros dados.";
const IN_STOCK_RESEND: &str = "Desfaça o lançamento do ticket no estoque antes de reenviá-lo.";
const HELD_OUT_OF_STOCK: &str =
    "A alteração feita na balança espera a decisão de uma pessoa em Balança: para revisar.";
const CHANGED_IN_THE_FUTURE: &str =
    "A data da alteração na balança está adiantada. Acerte a data e a hora do Windows.";
const CLOCK_TOLERANCE: chrono::Duration = chrono::Duration::minutes(5);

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
    pub event_id: Option<String>,
    pub catch_up_id: Option<String>,
    pub changed_at_scale_at: Option<DateTime<Utc>>,
}

pub struct RegisterTicketResponse {
    pub data: Ticket,
    pub created: bool,
    pub labels: TicketLabels,
}

pub struct RegisterTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
    alert_mode: AwaitingAlertMode,
    clock: Clock,
}

struct AlertSetup<'a> {
    mode: AwaitingAlertMode,
    now: DateTime<Utc>,
    scale: &'a Scale,
    catch_up_id: Option<&'a str>,
    changed_at_scale_at: Option<DateTime<Utc>>,
}

fn held(ticket: &Ticket) -> DomainError {
    let message = if ticket.stock().status().in_stock() {
        IN_STOCK_RESEND
    } else {
        HELD_OUT_OF_STOCK
    };
    DomainError::Rule {
        code: "ticket_in_stock",
        message: message.to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn hold_change(
    actor: &Actor,
    ticket: &Ticket,
    import: &TicketImport,
    fingerprint: &str,
    event_id: Option<&str>,
    aliases: &TicketAliases,
    previous: &TicketAliasMap,
    date_harvest: Option<Option<Uuid>>,
    setup: &AlertSetup<'_>,
) -> Result<Admission, DomainError> {
    let mut next = ticket.clone();
    let wrote = next.hold_scale_change(
        fingerprint,
        event_id,
        resent_changes(ticket, import, aliases, previous)?,
        date_harvest,
        setup.changed_at_scale_at,
        setup.now,
    )?;
    if !wrote {
        return Err(held(ticket));
    }
    let events = if next.notify_scale_change_review(setup.now) {
        vec![review_notice(
            actor,
            setup.scale,
            &next,
            ScaleReviewKind::Change,
        )]
    } else {
        Vec::new()
    };
    let map = TicketAliasMap::from_aliases(aliases);
    let mut after = ticket_json(&next);
    after["scale_change"] = next
        .pending_scale_change()
        .map_or(serde_json::Value::Null, scale_change_json);
    let action = ActionPerformed::new(
        actor,
        if next.pending_scale_change().is_some() {
            "weighing.ticket.scale_change_detected"
        } else {
            "weighing.ticket.update"
        },
        "ticket",
        next.id(),
    )
    .before(ticket_json(ticket))
    .after(after)
    .personal_fields(personal_fields(&[ticket, &next]))
    .subject_ids(unique(
        previous
            .partner_ids(ticket)
            .into_iter()
            .chain(map.partner_ids(&next)),
    ));
    Ok(Admission {
        ticket: next,
        action,
        events,
        scale_event: None,
        alert: None,
    })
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

type TicketBody = (Option<TicketProduct>, Vec<Participant>, Vec<Discount>);

fn body(import: &TicketImport, aliases: &TicketAliases) -> Result<TicketBody, DomainError> {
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
    Ok((product, participants, discounts))
}

fn admit(
    actor: &Actor,
    import: &TicketImport,
    fingerprint: &str,
    event_id: Option<&str>,
    aliases: &TicketAliases,
    setup: &AlertSetup<'_>,
) -> Result<Admission, DomainError> {
    let (product, participants, discounts) = body(import, aliases)?;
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
    let scale_event = event_id.map(|event_id| scale_event(&ticket, event_id, fingerprint));
    let alert = alert_request(
        actor,
        setup.mode,
        setup.now,
        setup.scale,
        &ticket,
        &map,
        setup.catch_up_id,
    );
    Ok(Admission {
        ticket,
        action,
        events,
        scale_event,
        alert,
    })
}

/// Which version at hand the scale sent last, whatever driver and carrier it had.
fn last_version(ticket: &Ticket, import: &TicketImport, previous: &TicketAliasMap) -> LastVersion {
    let now = current_import(ticket, previous);
    let transport = |role: PartnerType| {
        [
            import.participant(role),
            now.as_ref().and_then(|now| now.participant(role)),
            None,
        ]
    };
    let was_sent = |version: &TicketImport| {
        transport(PartnerType::Driver).into_iter().any(|driver| {
            transport(PartnerType::Carrier).into_iter().any(|carrier| {
                ticket.was_last_sent_as(&version.with_transport(driver, carrier).fingerprint())
            })
        })
    };
    if was_sent(import) {
        LastVersion::AsSent
    } else if now.as_ref().is_some_and(was_sent) {
        LastVersion::AsTheTicket
    } else {
        LastVersion::Unknown
    }
}

/// A driver or a carrier a person chose or took off stays, whatever comes with it.
fn resent_changes(
    ticket: &Ticket,
    import: &TicketImport,
    aliases: &TicketAliases,
    previous: &TicketAliasMap,
) -> Result<TicketChanges, DomainError> {
    let (product, participants, discounts) = body(import, aliases)?;
    let mut types: Vec<PartnerType> = Vec::new();
    for participant in ticket.participants().iter().chain(&participants) {
        let partner_type = participant.partner_type();
        if !types.contains(&partner_type) && !ticket.transport_set_by_hand(partner_type) {
            types.push(partner_type);
        }
    }
    let sent = TicketChanges {
        scale_code: Some(import.scale_code().to_string()),
        direction: Some(import.direction()),
        tare_weight_kg: Some(import.tare_weight_kg()),
        gross_weight_kg: Some(import.gross_weight_kg()),
        first_weighing_at: Some(import.first_weighing_at()),
        second_weighing_at: Some(import.second_weighing_at()),
        tractor_plate: Some(import.tractor_plate().cloned()),
        trailer_plates: Some(import.trailer_plates().to_vec()),
        product: Some(product),
        participants: types
            .into_iter()
            .map(|partner_type| ParticipantChange {
                partner_type,
                participant: participants
                    .iter()
                    .find(|participant| participant.partner_type() == partner_type)
                    .cloned(),
            })
            .collect(),
        discounts: Some(discounts),
        third_party: Some(import.third_party()),
    };
    ticket.news_of(sent, last_version(ticket, import, previous))
}

fn keep(failure: &Mutex<Option<DomainError>>, error: &DomainError) {
    if let Ok(mut failure) = failure.lock() {
        *failure = Some(match error {
            DomainError::Invalid { field, message } => DomainError::Invalid {
                field,
                message: message.clone(),
            },
            DomainError::Rule { code, message } => DomainError::Rule {
                code,
                message: message.clone(),
            },
        });
    }
}

fn domain_error(error: DomainError) -> UseCaseError {
    match error {
        DomainError::Rule {
            code: "ticket_in_stock",
            message,
        } => conflict("ticket_in_stock", &message),
        error => error.into(),
    }
}

/// The codes as the ticket and its history already know them.
fn provisional(candidates: &TicketAliases, known: &TicketAliasMap) -> TicketAliases {
    TicketAliases {
        product: candidates.product.as_ref().map(|candidate| {
            known
                .products
                .values()
                .find(|alias| alias.external_id() == candidate.external_id())
                .unwrap_or(candidate)
                .clone()
        }),
        participants: candidates
            .participants
            .iter()
            .map(|candidate| {
                known
                    .participants
                    .values()
                    .find(|alias| {
                        alias.partner_type() == candidate.partner_type()
                            && alias.external_id() == candidate.external_id()
                    })
                    .unwrap_or(candidate)
                    .clone()
            })
            .collect(),
        discounts: candidates
            .discounts
            .iter()
            .map(|candidate| {
                known
                    .discounts
                    .values()
                    .find(|alias| alias.external_id() == candidate.external_id())
                    .unwrap_or(candidate)
                    .clone()
            })
            .collect(),
    }
}

fn scale_event(ticket: &Ticket, event_id: &str, fingerprint: &str) -> ScaleEvent {
    ScaleEvent {
        scale_id: ticket.scale_id(),
        event_id: event_id.to_string(),
        ticket_id: ticket.id(),
        fingerprint: fingerprint.to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn amend(
    actor: &Actor,
    ticket: &Ticket,
    import: &TicketImport,
    fingerprint: &str,
    event_id: Option<&str>,
    aliases: &TicketAliases,
    previous: &TicketAliasMap,
    setup: &AlertSetup<'_>,
) -> Result<Admission, DomainError> {
    let mut next = ticket.clone();
    let moves = next
        .resend_at(
            fingerprint,
            resent_changes(ticket, import, aliases, previous)?,
            setup.now,
        )?
        .ok_or_else(|| DomainError::Rule {
            code: "ticket_unchanged",
            message: "O reenvio não altera nenhum campo do ticket.".to_string(),
        })?;
    let map = TicketAliasMap::from_aliases(aliases);
    let mut events = Vec::new();
    if (moves || next.waits_as_possible_duplicate())
        && !next.was_ever_posted()
        && let Some(request) = next.restock(&map.links(&next))
    {
        events.push(stock_requested(actor, &next, request));
    }
    let action = ActionPerformed::new(actor, "weighing.ticket.update", "ticket", next.id())
        .before(ticket_json(ticket))
        .after(ticket_json(&next))
        .personal_fields(personal_fields(&[ticket, &next]))
        .subject_ids(unique(
            previous
                .partner_ids(ticket)
                .into_iter()
                .chain(map.partner_ids(&next)),
        ));
    let entered = ticket.stock().status() != StockStatus::AwaitingLinks;
    let alert = alert_request(
        actor,
        setup.mode,
        setup.now,
        setup.scale,
        &next,
        &map,
        setup.catch_up_id,
    )
    .filter(|_| moves && entered);
    Ok(Admission {
        scale_event: event_id.map(|event_id| scale_event(&next, event_id, fingerprint)),
        ticket: next,
        action,
        events,
        alert,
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
            alert_mode: AwaitingAlertMode::Hourly,
            clock: system_clock(),
        }
    }

    pub fn with_alert_mode(mut self, alert_mode: AwaitingAlertMode) -> Self {
        self.alert_mode = alert_mode;
        self
    }

    #[cfg(test)]
    pub fn with_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    /// A ticket sent as the scale's enters the stock with no approval, so a person who sends one
    /// must be able to approve.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTicketRequest,
    ) -> Result<RegisterTicketResponse, UseCaseError> {
        actor.require("ticket:create")?;
        if actor.user_id().is_some() {
            actor.require(APPROVE_MANUAL_PERMISSION)?;
        }

        let catch_up_id = request.catch_up_id.clone();
        let now = (self.clock)();
        let changed_at_scale_at = request.changed_at_scale_at;
        if changed_at_scale_at.is_some_and(|at| at > now + CLOCK_TOLERANCE) {
            return Err(DomainError::Invalid {
                field: "changed_at_scale_at",
                message: CHANGED_IN_THE_FUTURE.to_string(),
            }
            .into());
        }
        let event_id = request
            .event_id
            .as_deref()
            .map(|event_id| EVENT_ID.required(event_id))
            .transpose()?;
        let event_id = event_id.as_deref();
        let import = TicketImport::new(draft(request)?)?;
        let company_id = actor.company_id();
        let scale = self
            .sources
            .scales
            .find_by_id(company_id, import.scale_id())
            .await?
            .filter(|scale| scale.kind() == ScaleKind::Scale)
            .ok_or(UseCaseError::NotFound("scale"))?;
        let setup = AlertSetup {
            mode: self.alert_mode,
            now,
            scale: &scale,
            catch_up_id: catch_up_id.as_deref(),
            changed_at_scale_at,
        };

        if let Some(repeated) = self.repeated(company_id, &import, event_id).await? {
            return self.respond(repeated, false).await;
        }
        if let Some(existing) = self.existing(company_id, &import).await? {
            return self
                .respond(
                    self.resend(actor, existing, &import, event_id, &setup)
                        .await?,
                    false,
                )
                .await;
        }

        let candidates = candidates(company_id, &import)?;
        let fingerprint = import.fingerprint();
        let failure = Mutex::new(None);
        let admission = |aliases: &TicketAliases| {
            admit(actor, &import, &fingerprint, event_id, aliases, &setup)
                .inspect_err(|error| keep(&failure, error))
        };
        let result = self
            .ticket_repository
            .register(&candidates, &admission)
            .await;
        match (result, failure.into_inner().ok().flatten()) {
            (Ok(ticket), _) => self.respond(ticket, true).await,
            (Err(_), Some(error)) => Err(domain_error(error)),
            (Err(RepositoryError::Conflict(constraint)), None) => {
                if let Some(repeated) = self.repeated(company_id, &import, event_id).await? {
                    return self.respond(repeated, false).await;
                }
                match self.existing(company_id, &import).await? {
                    Some(existing) => {
                        self.respond(
                            self.resend(actor, existing, &import, event_id, &setup)
                                .await?,
                            false,
                        )
                        .await
                    }
                    None => Err(RepositoryError::Conflict(constraint).into()),
                }
            }
            (Err(error), None) => Err(error.into()),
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

    async fn repeated(
        &self,
        company_id: Uuid,
        import: &TicketImport,
        event_id: Option<&str>,
    ) -> Result<Option<Ticket>, UseCaseError> {
        let Some(event_id) = event_id else {
            return Ok(None);
        };
        let Some(event) = self
            .ticket_repository
            .find_event(company_id, import.scale_id(), event_id)
            .await?
        else {
            return Ok(None);
        };
        if event.fingerprint != import.fingerprint() {
            return Err(conflict("event_id_reused", EVENT_REUSED));
        }
        let ticket = self
            .ticket_repository
            .find_any(company_id, event.ticket_id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))?;
        if ticket.is_removed() {
            return Err(conflict("ticket_conflict", RESENT_AFTER_REMOVAL));
        }
        Ok(Some(ticket))
    }

    /// Nothing to apply. A change still waiting is outdated: the scale went back on it.
    async fn unchanged(
        &self,
        actor: &Actor,
        ticket: Ticket,
        import: &TicketImport,
        event_id: Option<&str>,
    ) -> Result<Ticket, UseCaseError> {
        let Some(id) = event_id else {
            return Ok(ticket);
        };
        let fingerprint = import.fingerprint();
        let company_id = ticket.company_id();
        let mut last = ticket.clone();
        let marked = last.mark_last_sent(&fingerprint);
        if ticket
            .pending_scale_change()
            .is_some_and(|change| change.status() == ScaleChangeStatus::Reverting)
        {
            return Err(domain_error(held(&ticket)));
        }
        let result = if let Some(superseded) = last.supersede_scale_change() {
            let aliases =
                TicketAliasMap::load(&self.sources.aliases, company_id, &[&ticket]).await?;
            let apply = |_: &TicketAliases| -> Result<Admission, DomainError> {
                Ok(Admission {
                    action: scale_change_action(
                        actor,
                        "weighing.ticket.scale_change_superseded",
                        &ticket,
                        ticket.pending_scale_change(),
                        &superseded,
                        &aliases,
                    ),
                    scale_event: Some(scale_event(&last, id, &fingerprint)),
                    ticket: last.clone(),
                    events: Vec::new(),
                    alert: None,
                })
            };
            self.ticket_repository
                .resend(&candidates(company_id, import)?, &apply)
                .await
        } else {
            self.ticket_repository
                .record_event(
                    &scale_event(&ticket, id, &fingerprint),
                    marked.then_some(&last),
                )
                .await
                .map(|()| ticket)
        };
        match result {
            Ok(ticket) => Ok(ticket),
            Err(RepositoryError::Conflict(constraint)) => self
                .repeated(company_id, import, event_id)
                .await?
                .ok_or_else(|| RepositoryError::Conflict(constraint).into()),
            Err(error) => Err(error.into()),
        }
    }

    async fn resend(
        &self,
        actor: &Actor,
        ticket: Ticket,
        import: &TicketImport,
        event_id: Option<&str>,
        setup: &AlertSetup<'_>,
    ) -> Result<Ticket, UseCaseError> {
        if ticket.is_removed() {
            return Err(conflict("ticket_conflict", RESENT_AFTER_REMOVAL));
        }
        let fingerprint = import.fingerprint();
        let sent = match event_id {
            Some(_) => {
                ticket.pending_scale_change().is_none() && ticket.was_last_sent_as(&fingerprint)
            }
            None => ticket.was_sent_as(&fingerprint),
        };
        if sent {
            return self.unchanged(actor, ticket, import, event_id).await;
        }
        let previous =
            TicketAliasMap::load(&self.sources.aliases, ticket.company_id(), &[&ticket]).await?;
        if current_import(&ticket, &previous)
            .is_some_and(|current| current.fingerprint() == fingerprint)
        {
            return self.unchanged(actor, ticket, import, event_id).await;
        }
        let candidates = candidates(actor.company_id(), import)?;
        let changes = resent_changes(
            &ticket,
            import,
            &provisional(&candidates, &previous),
            &previous,
        )?;
        match ticket.clone().resend_at(&fingerprint, changes, setup.now) {
            Ok(Some(_)) => {}
            Ok(None) => return self.unchanged(actor, ticket, import, event_id).await,
            Err(DomainError::Rule {
                code: "ticket_in_stock",
                ..
            }) => {
                return self
                    .hold(
                        actor,
                        ticket,
                        import,
                        event_id,
                        &previous,
                        &candidates,
                        setup,
                    )
                    .await;
            }
            Err(error) => return Err(domain_error(error)),
        }
        let failure = Mutex::new(None);
        let apply = |aliases: &TicketAliases| {
            amend(
                actor,
                &ticket,
                import,
                &fingerprint,
                event_id,
                aliases,
                &previous,
                setup,
            )
            .inspect_err(|error| keep(&failure, error))
        };
        let result = self.ticket_repository.resend(&candidates, &apply).await;
        match (result, failure.into_inner().ok().flatten()) {
            (Ok(ticket), _) => Ok(ticket),
            (Err(_), Some(error)) => Err(domain_error(error)),
            (Err(RepositoryError::Conflict(constraint)), None) if event_id.is_some() => self
                .repeated(ticket.company_id(), import, event_id)
                .await?
                .ok_or_else(|| RepositoryError::Conflict(constraint).into()),
            (Err(error), None) => Err(error.into()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn hold(
        &self,
        actor: &Actor,
        ticket: Ticket,
        import: &TicketImport,
        event_id: Option<&str>,
        previous: &TicketAliasMap,
        candidates: &TicketAliases,
        setup: &AlertSetup<'_>,
    ) -> Result<Ticket, UseCaseError> {
        let fingerprint = import.fingerprint();
        let date_harvest = self.date_harvest(&ticket, import, previous).await;
        let failure = Mutex::new(None);
        let apply = |aliases: &TicketAliases| {
            hold_change(
                actor,
                &ticket,
                import,
                &fingerprint,
                event_id,
                aliases,
                previous,
                date_harvest,
                setup,
            )
            .inspect_err(|error| keep(&failure, error))
        };
        let result = self.ticket_repository.resend(candidates, &apply).await;
        match (result, failure.into_inner().ok().flatten()) {
            (Ok(saved), _) if saved.pending_scale_change().is_none() => Ok(saved),
            (Ok(saved), _) => Err(domain_error(held(&saved))),
            (Err(_), Some(error)) => Err(domain_error(error)),
            (Err(error), None) => Err(error.into()),
        }
    }

    async fn date_harvest(
        &self,
        ticket: &Ticket,
        import: &TicketImport,
        previous: &TicketAliasMap,
    ) -> Option<Option<Uuid>> {
        let at = moment(import.second_weighing_at());
        if at == ticket.second_weighing_at() {
            return None;
        }
        let product_id = previous.links(ticket).product_id?;
        match self
            .sources
            .harvests
            .harvest_at(ticket.company_id(), product_id, at)
            .await
        {
            Ok(harvest) => harvest,
            Err(error) => {
                tracing::warn!(
                    ticket_id = %ticket.id(),
                    %error,
                    "the harvest of the new weighing date could not be read; the change is reviewed"
                );
                None
            }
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
    use shared_kernel::events::{TicketScaleRemovalToReview, TicketStockRequested};
    use shared_kernel::value_objects::TicketStockKind;

    use super::*;
    use crate::application::usecases::fixtures::{
        World, decimal, integration, member, moment, owner,
    };
    use crate::application::usecases::ticket::decide_scale_change::{
        DecideScaleChangeRequest, DecideScaleChangeUseCase, ScaleChangeDecision,
    };
    use crate::application::usecases::ticket::update::{UpdateTicketRequest, UpdateTicketUseCase};
    use crate::enterprise::entities::ticket::{POSSIBLE_DUPLICATE, TicketLinks};
    use crate::enterprise::entities::ticket_change::FieldValue;
    use crate::enterprise::value_objects::participant_link::ParticipantLink;
    use crate::enterprise::value_objects::scale_review::{ReviewReason, ScaleChangeStatus};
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
        assert_eq!(requested[0].owner_id, Some(world.magno));
        assert_eq!(requested[0].harvest_id, None);
        assert_eq!(requested[0].quantity_grams, 17_460_000);
        assert_eq!(requested[0].occurred_at, ticket.second_weighing_at());
        assert_eq!(ticket.stock().weight_grams(), Some(17_460_000));
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.register");
        assert_eq!(action.subject_ids, [world.magno]);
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
        request.participants[0].name = "Magno Antônio".to_string();

        let ticket = world.import_request(request).await;

        let alias = world.alias_of(PartnerType::Producer, "15");
        assert_eq!(alias.name(), Some("Magno Antônio"));
        assert_eq!(alias.partner_id(), Some(world.magno));
        assert_eq!(
            ticket.participant(PartnerType::Producer).unwrap().name(),
            Some("Magno Antônio")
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
        assert_eq!(alias.name(), Some("Magno"));
        assert_eq!(alias.normalized_name().as_str(), "magno");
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
    async fn a_resend_of_a_whole_discount_is_identical_but_a_new_fraction_updates_the_ticket() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let mut with_zeros = world.request();
        with_zeros.discounts[0].weight_kg = decimal("540.000");
        let mut with_fraction = world.request();
        with_fraction.discounts[0].weight_kg = decimal("540.5");

        let resent = usecase(&world)
            .handle(&scale_key(&world), with_zeros)
            .await
            .unwrap();
        assert_eq!(resent.data, ticket);
        assert!(world.store.actions().is_empty());

        let updated = usecase(&world)
            .handle(&scale_key(&world), with_fraction)
            .await
            .unwrap()
            .data;

        assert_eq!(updated.discounts()[0].weight_kg().to_string(), "540.5");
        assert_eq!(updated.corrections()[0].fields(), ["discounts"]);
        assert_eq!(
            world
                .store
                .ticket(ticket.id())
                .unwrap()
                .discount_weight_grams(),
            540_500
        );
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
    async fn a_resend_with_other_weights_updates_a_rejected_ticket_marked_by_the_scale() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let key = scale_key(&world);
        let mut other_weight = world.request();
        other_weight.gross_weight_kg = 33_100;

        let response = usecase(&world).handle(&key, other_weight).await.unwrap();

        let updated = response.data;
        assert!(!response.created);
        assert_eq!(updated.id(), ticket.id());
        assert_eq!(updated.gross_weight_kg(), 33_100);
        assert_eq!(updated.stock().status(), StockStatus::Rejected);
        assert!(updated.is_corrected());
        let correction = &updated.corrections()[0];
        assert_eq!(correction.user_id(), None);
        assert_eq!(correction.reason(), "Corrigido pela balança");
        assert_eq!(correction.fields(), ["gross_weight_kg"]);
        assert_eq!(
            world.store.ticket(ticket.id()).unwrap(),
            updated.with_next_version()
        );
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "weighing.ticket.update");
        assert_eq!(actions[0].before.as_ref().unwrap(), &ticket_json(&ticket));
        assert_eq!(actions[0].after.as_ref().unwrap(), &ticket_json(&updated));
        assert_eq!(actions[0].subject_ids, [world.magno]);
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_resend_of_a_ticket_waiting_for_links_checks_the_stock_again() {
        let world = World::new();
        let ticket = world.import_request(world.request()).await;
        assert_eq!(ticket.stock().status(), StockStatus::AwaitingLinks);
        world.store.forget_writes();
        let mut request = world.request();
        request.tare_weight_kg = 14_000;

        let updated = usecase(&world)
            .handle(&scale_key(&world), request)
            .await
            .unwrap()
            .data;

        assert_eq!(updated.net_weight_kg(), 19_000);
        assert_eq!(updated.stock().status(), StockStatus::AwaitingLinks);
        assert_eq!(updated.corrections()[0].fields(), ["tare_weight_kg"]);
    }

    #[tokio::test]
    async fn a_resend_breaking_a_rule_of_register_is_invalid_and_changes_nothing() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let aliases = world.store.discount_aliases();
        let mut above_net = world.request();
        above_net.discounts[0].weight_kg = decimal("18001");
        above_net.discounts[0].external_id = "9".into();
        let mut too_precise = world.request();
        too_precise.discounts[0].weight_kg = decimal("540.0001");

        for request in [above_net, too_precise] {
            assert!(matches!(
                usecase(&world).handle(&scale_key(&world), request).await,
                Err(UseCaseError::Domain(DomainError::Invalid { .. }))
            ));
        }
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert_eq!(world.store.discount_aliases(), aliases);
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_resend_that_moves_the_stock_of_a_ticket_in_the_stock_is_held_as_a_change_and_answers_409()
     {
        for status in [
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::ReversalRequested,
        ] {
            let world = World::new().linked();
            let ticket = world.ticket_in(status).await;
            let mut other = world.request();
            other.gross_weight_kg += 1;
            other.product.as_mut().unwrap().external_id = "4".into();

            match usecase(&world).handle(&scale_key(&world), other).await {
                Err(UseCaseError::Conflict { code, message }) => {
                    assert_eq!(code, "ticket_in_stock", "{status:?}");
                    assert_eq!(
                        message,
                        "Desfaça o lançamento do ticket no estoque antes de reenviá-lo."
                    );
                }
                other => panic!(
                    "{status:?}: expected ticket_in_stock, got {:?}",
                    other.err()
                ),
            }
            let held = world.store.ticket(ticket.id()).unwrap();
            assert_eq!(
                held.gross_weight_kg(),
                ticket.gross_weight_kg(),
                "{status:?}"
            );
            assert_eq!(held.product(), ticket.product(), "{status:?}");
            assert_eq!(held.stock(), ticket.stock(), "{status:?}");
            assert_eq!(held.corrections(), ticket.corrections(), "{status:?}");
            let fields: Vec<_> = held
                .pending_scale_change()
                .unwrap()
                .changes()
                .iter()
                .map(|change| change.field.clone())
                .collect();
            assert_eq!(fields, ["gross_weight_kg", "product"], "{status:?}");
            let actions: Vec<_> = world
                .store
                .actions()
                .into_iter()
                .map(|action| action.action)
                .collect();
            assert_eq!(
                actions,
                ["weighing.ticket.scale_change_detected"],
                "{status:?}"
            );
            let notices = world.store.published::<TicketScaleRemovalToReview>();
            assert_eq!(notices.len(), 1, "{status:?}");
            assert_eq!(notices[0].kind, ScaleReviewKind::Change, "{status:?}");
            assert_eq!(world.store.events().len(), 1, "{status:?}");
        }
    }

    #[tokio::test]
    async fn the_refused_resend_keeps_waiting_for_a_person_after_a_user_reverts_the_ticket() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let mut other = world.request();
        other.gross_weight_kg = 33_100;
        assert!(
            usecase(&world)
                .handle(&scale_key(&world), world.request())
                .await
                .is_ok()
        );
        assert!(
            usecase(&world)
                .handle(&scale_key(&world), other)
                .await
                .is_err()
        );
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.revert().unwrap();
            ticket.record_reversed();
        });
        let mut other = world.request();
        other.gross_weight_kg = 33_100;

        let refused = usecase(&world).handle(&scale_key(&world), other).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Conflict {
                code: "ticket_in_stock",
                ..
            })
        ));
        let stored = world.store.ticket(ticket.id()).unwrap();
        assert_eq!(stored.gross_weight_kg(), 33_000);
        assert!(stored.pending_scale_change().is_some());
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_resend_of_fields_that_do_not_move_the_stock_updates_the_ticket_in_any_status() {
        for status in [
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::Rejected,
            StockStatus::ReversalRequested,
            StockStatus::Reverted,
        ] {
            let world = World::new().linked();
            let ticket = world.ticket_in(status).await;
            let mut request = world.request();
            request.tractor_plate = Some("XYZ9A87".into());
            request.scale_code = "48299".into();
            request.first_weighing_at = moment("2026-10-13T14:10:00-03:00");

            let updated = usecase(&world)
                .handle(&scale_key(&world), request)
                .await
                .unwrap_or_else(|error| panic!("{status:?}: {error:?}"))
                .data;

            assert_eq!(updated.tractor_plate().unwrap().as_str(), "XYZ9A87");
            assert_eq!(updated.scale_code(), "48299");
            assert_eq!(updated.stock(), ticket.stock(), "{status:?}");
            assert_eq!(
                updated.corrections()[0].fields(),
                ["scale_code", "first_weighing_at", "tractor_plate"]
            );
            assert!(world.store.events().is_empty(), "{status:?}");
        }
    }

    #[tokio::test]
    async fn a_resend_that_only_renames_or_changes_a_percentage_updates_a_posted_ticket() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let mut request = world.request();
        request.participants[0].name = "Magno Renomeado".into();
        request.product.as_mut().unwrap().name = "SOJA GRAO".into();
        request.discounts[0].discount_percentage = Some(decimal("4"));
        request.discounts[0].measured_value = Some(decimal("19"));

        let response = usecase(&world)
            .handle(&scale_key(&world), request)
            .await
            .unwrap();

        let updated = response.data;
        assert!(!response.created);
        assert_eq!(
            updated.participant(PartnerType::Producer).unwrap().name(),
            Some("Magno Renomeado")
        );
        assert_eq!(
            updated.discounts()[0].discount_percentage(),
            Some(decimal("4"))
        );
        assert_eq!(updated.stock(), ticket.stock());
        assert_eq!(
            updated.corrections()[0].fields(),
            ["product", "participants.producer", "discounts"]
        );
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_resend_whose_codes_resolve_to_other_aliases_in_the_write_is_a_conflict() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let rival =
            ProductAlias::new(world.company_id, world.scale.id(), "3", Some("SOJA")).unwrap();
        world
            .store
            .change_aliases_on_write(move |aliases| aliases.product = Some(rival));
        let mut request = world.request();
        request.scale_code = "48299".into();

        match usecase(&world).handle(&scale_key(&world), request).await {
            Err(UseCaseError::Conflict { code, .. }) => assert_eq!(code, "ticket_in_stock"),
            other => panic!("expected ticket_in_stock, got {:?}", other.err()),
        }
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_register_whose_codes_do_not_resolve_in_the_write_is_invalid() {
        let world = World::new().linked();
        world
            .store
            .change_aliases_on_write(|aliases| aliases.product = None);

        match usecase(&world)
            .handle(&scale_key(&world), world.request())
            .await
        {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                assert_eq!(field, "aliases")
            }
            other => panic!("expected an invalid aliases error, got {:?}", other.err()),
        }
        assert!(world.store.tickets().is_empty());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_scale_change_to_a_ticket_corrected_by_hand_waits_and_the_correction_stays() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &member(world.company_id, &["ticket:update"]),
                UpdateTicketRequest {
                    gross_weight_kg: Some(32_000),
                    ..UpdateTicketRequest::new(ticket.id(), "Peso conferido no papel")
                },
            )
            .await
            .unwrap();
        let mut third = world.request();
        third.gross_weight_kg = 33_100;

        assert_in_stock(usecase(&world).handle(&scale_key(&world), third).await);

        let held = world.store.ticket(ticket.id()).unwrap();
        assert_eq!(held.gross_weight_kg(), 32_000);
        assert_eq!(held.corrections().len(), 1);
        let change = held.pending_scale_change().unwrap();
        assert_eq!(change.changes()[0].before, FieldValue::Kilograms(32_000));
        assert_eq!(change.changes()[0].after, FieldValue::Kilograms(33_100));

        world.store.update_ticket(ticket.id(), |ticket| {
            ticket
                .send_scale_change_to_review(&[], Vec::new(), Utc::now())
                .unwrap();
        });
        let accepted = accept_change(&world, &ticket).await;

        assert_eq!(accepted.gross_weight_kg(), 33_100);
        let corrections = accepted.corrections();
        assert_eq!(corrections.len(), 2);
        assert_eq!(corrections[0].reason(), "Peso conferido no papel");
        assert!(corrections[0].user_id().is_some());
        assert_eq!(corrections[1].fields(), ["gross_weight_kg"]);
    }

    #[tokio::test]
    async fn a_plate_corrected_by_hand_on_a_ticket_never_posted_waits_and_the_rest_enters() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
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
        let mut request = world.request();
        request.tractor_plate = Some("DEF4G56".into());
        request.scale_code = "48299".into();

        assert_in_stock(usecase(&world).handle(&scale_key(&world), request).await);

        let held = world.store.ticket(ticket.id()).unwrap();
        assert_eq!(held.tractor_plate().unwrap().as_str(), "XYZ9A87");
        assert_eq!(held.scale_code(), "48299");
        let changes = held.pending_scale_change().unwrap().changes();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].field, "tractor_plate");

        world.store.update_ticket(ticket.id(), |ticket| {
            ticket
                .send_scale_change_to_review(&[], Vec::new(), Utc::now())
                .unwrap();
        });
        let accepted = accept_change(&world, &ticket).await;
        assert_eq!(accepted.tractor_plate().unwrap().as_str(), "DEF4G56");
    }

    #[tokio::test]
    async fn accepting_applies_the_plates_corrected_by_hand_with_the_new_weight() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &member(world.company_id, &["ticket:update"]),
                UpdateTicketRequest {
                    tractor_plate: Some(Some("XYZ9A87".to_string())),
                    trailer_plates: Some(vec!["AAA1A11".to_string()]),
                    ..UpdateTicketRequest::new(ticket.id(), "Placas digitadas erradas")
                },
            )
            .await
            .unwrap();
        let mut request = world.request();
        request.tractor_plate = Some("DEF4G56".into());
        request.trailer_plates = vec!["BBB2B22".into(), "CCC3C33".into()];
        request.gross_weight_kg = 33_100;

        assert_in_stock(usecase(&world).handle(&scale_key(&world), request).await);

        world.store.update_ticket(ticket.id(), |ticket| {
            ticket
                .send_scale_change_to_review(&[], Vec::new(), Utc::now())
                .unwrap();
        });
        let accepted = accept_change(&world, &ticket).await;
        assert_eq!(accepted.tractor_plate().unwrap().as_str(), "DEF4G56");
        assert_eq!(
            accepted
                .trailer_plates()
                .iter()
                .map(|plate| plate.as_str())
                .collect::<Vec<_>>(),
            ["BBB2B22", "CCC3C33"]
        );
        assert_eq!(accepted.gross_weight_kg(), 33_100);
    }

    #[tokio::test]
    async fn a_resend_of_the_last_version_sent_keeps_a_later_hand_correction() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let second = || {
            let mut request = world.request();
            request.gross_weight_kg = 33_100;
            request
        };
        usecase(&world)
            .handle(&scale_key(&world), second())
            .await
            .unwrap();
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
        world.store.forget_writes();

        for request in [second(), world.request()] {
            let response = usecase(&world)
                .handle(&scale_key(&world), request)
                .await
                .unwrap();
            assert_eq!(response.data, corrected);
        }
        assert_eq!(corrected.corrections().len(), 2);
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_resend_needs_ticket_create_and_stays_in_its_company() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let mut other = world.request();
        other.gross_weight_kg = 33_100;
        let mut again = world.request();
        again.gross_weight_kg = 33_100;

        assert!(matches!(
            usecase(&world)
                .handle(&integration(world.company_id, &["ticket:read"]), other)
                .await,
            Err(UseCaseError::Forbidden("ticket:create"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(uuid::Uuid::now_v7(), &["ticket:create"]),
                    again
                )
                .await,
            Err(UseCaseError::NotFound("scale"))
        ));
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(world.store.actions().is_empty());
    }

    async fn accept_change(world: &World, ticket: &Ticket) -> Ticket {
        DecideScaleChangeUseCase::new(
            world.store.clone(),
            world.sources(),
            ScaleChangeDecision::Apply,
        )
        .handle(
            &owner(world.company_id),
            DecideScaleChangeRequest {
                id: ticket.id(),
                reason: "Conferido no papel".to_string(),
            },
        )
        .await
        .unwrap()
        .data
    }

    fn assert_in_stock<T>(result: Result<T, UseCaseError>) {
        assert!(matches!(
            result,
            Err(UseCaseError::Conflict {
                code: "ticket_in_stock",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_third_party_ticket_the_scale_unmarks_goes_to_the_stock_only_once_a_person_accepts() {
        let world = World::new().linked();
        let mut avulsa = world.request();
        avulsa.third_party = true;
        let ticket = world.import_request(avulsa).await;
        assert_eq!(ticket.stock().status(), StockStatus::Skipped);
        world.store.forget_writes();

        assert_in_stock(
            usecase(&world)
                .handle(&scale_key(&world), world.request())
                .await,
        );

        let held = world.store.ticket(ticket.id()).unwrap();
        assert!(held.third_party());
        assert_eq!(held.stock().status(), StockStatus::Skipped);
        let change = held.pending_scale_change().unwrap();
        assert_eq!(change.status(), ScaleChangeStatus::InReview);
        assert_eq!(change.reasons(), [ReviewReason::ThirdPartyChange]);
        assert!(world.store.published::<TicketStockRequested>().is_empty());

        let accepted = accept_change(&world, &ticket).await;

        assert!(!accepted.third_party());
        assert_eq!(accepted.stock().status(), StockStatus::Requested);
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].quantity_grams, 17_460_000);
    }

    #[tokio::test]
    async fn a_ticket_the_scale_marks_as_third_party_is_skipped_only_once_a_person_accepts() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let mut avulsa = world.request();
        avulsa.third_party = true;

        assert_in_stock(usecase(&world).handle(&scale_key(&world), avulsa).await);

        let held = world.store.ticket(ticket.id()).unwrap();
        assert!(!held.third_party());
        assert_eq!(held.stock().status(), StockStatus::Rejected);

        let accepted = accept_change(&world, &ticket).await;

        assert!(accepted.third_party());
        assert_eq!(accepted.stock().status(), StockStatus::Skipped);
        assert_eq!(accepted.stock().rejection(), None);
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    #[tokio::test]
    async fn a_plate_from_the_scale_never_posts_a_ticket_that_was_posted_before() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;
        let links = TicketLinks {
            product_id: Some(world.soybean),
            producer: ParticipantLink::OwnStock,
            ..TicketLinks::default()
        };
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.repost(None, &links).unwrap().unwrap();
            ticket.record_rejected(POSSIBLE_DUPLICATE);
        });
        let mut request = world.request();
        request.tractor_plate = Some("XYZ9A87".into());

        let updated = usecase(&world)
            .handle(&scale_key(&world), request)
            .await
            .unwrap()
            .data;

        assert_eq!(updated.tractor_plate().unwrap().as_str(), "XYZ9A87");
        assert!(updated.waits_as_possible_duplicate());
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    #[tokio::test]
    async fn a_resend_of_a_removed_ticket_is_a_conflict() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        world
            .store
            .update_ticket(ticket.id(), |ticket| ticket.remove_for_test());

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
    async fn a_person_sends_a_ticket_as_the_scale_only_with_the_approver_s_permission() {
        let world = World::new().linked();
        let clerk = member(world.company_id, &["ticket:create", "manual_ticket:create"]);

        let refused = usecase(&world).handle(&clerk, world.request()).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden(APPROVE_MANUAL_PERMISSION))
        ));
        assert!(world.store.tickets().is_empty());
        assert!(world.store.actions().is_empty());
        for (sent, who) in [
            scale_key(&world),
            owner(world.company_id),
            member(
                world.company_id,
                &["ticket:create", APPROVE_MANUAL_PERMISSION],
            ),
        ]
        .iter()
        .enumerate()
        {
            let mut request = world.request();
            request.external_id = format!("77{sent}");
            let response = usecase(&world).handle(who, request).await.unwrap();
            assert_eq!(response.data.stock().status(), StockStatus::Requested);
        }
    }

    #[tokio::test]
    async fn a_person_does_not_change_a_ticket_of_the_scale_by_sending_it_again() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        let heavier = || {
            let mut request = world.request();
            request.gross_weight_kg = 33_100;
            request
        };

        let refused = usecase(&world)
            .handle(&member(world.company_id, &["ticket:create"]), heavier())
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden(APPROVE_MANUAL_PERMISSION))
        ));
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert!(world.store.actions().is_empty());

        let resent = usecase(&world)
            .handle(&scale_key(&world), heavier())
            .await
            .unwrap();
        assert!(!resent.created);
        assert_eq!(resent.data.gross_weight_kg(), 33_100);
    }

    #[tokio::test]
    async fn the_response_brings_the_names_of_the_links() {
        let world = World::new().linked();

        let response = usecase(&world)
            .handle(&scale_key(&world), world.request())
            .await
            .unwrap();

        assert_eq!(
            response.labels.partner_name(world.magno),
            Some("Magno Antonio da Silva")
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
    async fn a_resend_differing_in_any_field_updates_the_ticket() {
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
                Box::new(|r| r.participants[0].name = "Magno A.".into()),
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
        ];

        for (label, mutate) in mutations {
            let world = World::new().linked();
            let ticket = world.import_request(base_request(&world)).await;
            world.store.update_ticket(ticket.id(), |ticket| {
                ticket.record_rejected("insufficient_stock");
            });
            world.store.forget_writes();
            let mut request = base_request(&world);
            mutate(&mut request);
            let resend = || {
                let mut request = base_request(&world);
                mutate(&mut request);
                request
            };

            let updated = usecase(&world)
                .handle(&scale_key(&world), request)
                .await
                .unwrap_or_else(|error| panic!("{label}: {error:?}"))
                .data;
            let again = usecase(&world)
                .handle(&scale_key(&world), resend())
                .await
                .unwrap_or_else(|error| panic!("{label}: {error:?}"))
                .data;

            assert_ne!(updated, ticket, "{label}");
            assert_eq!(updated.corrections().len(), 1, "{label}");
            assert_eq!(updated.corrections()[0].user_id(), None, "{label}");
            assert_eq!(again, world.store.ticket(ticket.id()).unwrap(), "{label}");
            assert_eq!(world.store.actions().len(), 1, "{label}");
            assert_eq!(world.store.tickets().len(), 1, "{label}");
        }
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

    fn event(world: &World, event_id: &str) -> RegisterTicketRequest {
        RegisterTicketRequest {
            event_id: Some(event_id.to_string()),
            ..world.request()
        }
    }

    async fn send(
        world: &World,
        request: RegisterTicketRequest,
    ) -> Result<RegisterTicketResponse, UseCaseError> {
        usecase(world).handle(&scale_key(world), request).await
    }

    async fn rejected_with_event(world: &World, event_id: &str) -> Ticket {
        let ticket = send(world, event(world, event_id)).await.unwrap().data;
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        world.store.forget_writes();
        world.store.ticket(ticket.id()).unwrap()
    }

    async fn correct_plate_by_hand(world: &World, ticket_id: Uuid) -> Ticket {
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &member(world.company_id, &["ticket:update"]),
                UpdateTicketRequest {
                    tractor_plate: Some(Some("XYZ9A87".to_string())),
                    ..UpdateTicketRequest::new(ticket_id, "Placa digitada errada")
                },
            )
            .await
            .unwrap();
        world.store.forget_writes();
        world.store.ticket(ticket_id).unwrap()
    }

    fn event_ids(world: &World) -> Vec<String> {
        world
            .store
            .scale_events()
            .into_iter()
            .map(|event| event.event_id)
            .collect()
    }

    #[tokio::test]
    async fn a_repeated_event_returns_the_ticket_as_it_is_now_and_writes_nothing() {
        let world = World::new().linked();
        let created = send(&world, event(&world, "e-1")).await.unwrap();
        assert!(created.created);
        world.store.forget_writes();

        let repeated = send(&world, event(&world, "e-1")).await.unwrap();

        assert!(!repeated.created);
        assert_eq!(
            repeated.data,
            world.store.ticket(created.data.id()).unwrap()
        );
        assert!(world.store.actions().is_empty());
        assert!(world.store.events().is_empty());
        assert_eq!(event_ids(&world), ["e-1"]);
        assert_eq!(world.store.scale_events()[0].ticket_id, created.data.id());
    }

    #[tokio::test]
    async fn a_repeated_event_keeps_a_later_hand_correction() {
        let world = World::new().linked();
        let ticket = rejected_with_event(&world, "e-1").await;
        let corrected = correct_plate_by_hand(&world, ticket.id()).await;

        let response = send(&world, event(&world, "e-1")).await.unwrap();

        assert_eq!(response.data, corrected);
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), corrected);
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_new_event_with_another_discount_weight_updates_the_ticket_marked_by_the_scale() {
        let world = World::new().linked();
        let ticket = rejected_with_event(&world, "e-1").await;
        let mut other = event(&world, "e-2");
        other.discounts[0].weight_kg = decimal("540.5");

        let response = send(&world, other).await.unwrap();

        let updated = response.data;
        assert!(!response.created);
        assert_eq!(updated.id(), ticket.id());
        assert_eq!(updated.discounts()[0].weight_kg(), decimal("540.5"));
        let correction = &updated.corrections()[0];
        assert_eq!(correction.user_id(), None);
        assert_eq!(correction.reason(), "Corrigido pela balança");
        assert_eq!(correction.fields(), ["discounts"]);
        assert_eq!(world.store.actions().len(), 1);
        assert_eq!(event_ids(&world), ["e-1", "e-2"]);
    }

    #[tokio::test]
    async fn an_event_refused_for_the_stock_is_kept_only_once_a_person_decides() {
        let world = World::new().linked();
        let ticket = send(&world, event(&world, "e-1")).await.unwrap().data;
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_posted(Uuid::now_v7(), None);
        });
        let heavier = || {
            let mut other = event(&world, "e-2");
            other.gross_weight_kg = 33_100;
            other
        };

        assert_in_stock(send(&world, heavier()).await);
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.revert().unwrap();
            ticket.record_reversed();
        });
        assert_in_stock(send(&world, heavier()).await);
        assert_eq!(event_ids(&world), ["e-1"]);

        world.store.update_ticket(ticket.id(), |ticket| {
            ticket
                .send_scale_change_to_review(&[], Vec::new(), Utc::now())
                .unwrap();
        });
        accept_change(&world, &ticket).await;
        let updated = send(&world, heavier()).await.unwrap().data;

        assert_eq!(updated.gross_weight_kg(), 33_100);
        assert_eq!(event_ids(&world), ["e-1", "e-2"]);
    }

    #[tokio::test]
    async fn an_invalid_event_is_not_kept_and_a_corrected_send_with_its_id_applies() {
        let world = World::new().linked();
        let ticket = rejected_with_event(&world, "e-1").await;
        let mut above_net = event(&world, "e-2");
        above_net.discounts[0].weight_kg = decimal("18001");

        assert!(matches!(
            send(&world, above_net).await,
            Err(UseCaseError::Domain(DomainError::Invalid { .. }))
        ));
        assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        assert_eq!(event_ids(&world), ["e-1"]);
        let mut fixed = event(&world, "e-2");
        fixed.discounts[0].weight_kg = decimal("600");

        let updated = send(&world, fixed).await.unwrap().data;

        assert_eq!(updated.discounts()[0].weight_kg(), decimal("600"));
        assert_eq!(event_ids(&world), ["e-1", "e-2"]);
    }

    #[tokio::test]
    async fn an_event_id_sent_again_with_other_data_is_refused_and_changes_nothing() {
        let world = World::new().linked();
        let ticket = rejected_with_event(&world, "e-1").await;
        let mut other_weight = event(&world, "e-1");
        other_weight.gross_weight_kg = 33_100;
        let mut other_ticket = event(&world, "e-1");
        other_ticket.external_id = "9002".to_string();

        for request in [other_weight, other_ticket] {
            match send(&world, request).await {
                Err(UseCaseError::Conflict { code, message }) => {
                    assert_eq!(code, "event_id_reused");
                    assert_eq!(
                        message,
                        "Este evento da balança já foi recebido com outros dados."
                    );
                }
                other => panic!("expected event_id_reused, got {:?}", other.err()),
            }
        }
        assert_eq!(world.store.tickets(), [ticket]);
        assert!(world.store.actions().is_empty());
        assert_eq!(event_ids(&world), ["e-1"]);
    }

    #[tokio::test]
    async fn a_new_event_repeating_the_last_version_keeps_a_hand_correction() {
        let world = World::new().linked();
        let ticket = rejected_with_event(&world, "e-1").await;
        let mut second = event(&world, "e-2");
        second.gross_weight_kg = 33_100;
        send(&world, second).await.unwrap();
        let corrected = correct_plate_by_hand(&world, ticket.id()).await;
        let mut repeat = event(&world, "e-4");
        repeat.gross_weight_kg = 33_100;

        let response = send(&world, repeat).await.unwrap();

        assert_eq!(response.data, corrected);
        assert!(world.store.actions().is_empty());
        assert_eq!(event_ids(&world), ["e-1", "e-2", "e-4"]);
    }

    #[tokio::test]
    async fn a_new_event_that_moves_the_stock_waits_after_a_hand_correction() {
        let world = World::new().linked();
        let ticket = rejected_with_event(&world, "e-1").await;
        correct_plate_by_hand(&world, ticket.id()).await;
        let mut other = event(&world, "e-4");
        other.gross_weight_kg = 33_100;

        assert_in_stock(send(&world, other).await);

        let held = world.store.ticket(ticket.id()).unwrap();
        assert_eq!(held.gross_weight_kg(), 33_000);
        assert_eq!(held.tractor_plate().unwrap().as_str(), "XYZ9A87");
        assert_eq!(held.corrections().len(), 1);
        let waiting: Vec<&str> = held
            .pending_scale_change()
            .unwrap()
            .changes()
            .iter()
            .map(|change| change.field.as_str())
            .collect();
        assert_eq!(waiting, ["gross_weight_kg"]);
        assert_eq!(event_ids(&world), ["e-1"]);
    }

    #[tokio::test]
    async fn a_new_event_equal_to_the_first_version_but_not_the_last_is_applied() {
        let world = World::new().linked();
        let ticket = rejected_with_event(&world, "e-1").await;
        let mut second = event(&world, "e-2");
        second.gross_weight_kg = 33_100;
        send(&world, second).await.unwrap();

        let back = send(&world, event(&world, "e-3")).await.unwrap().data;

        assert_eq!(back.id(), ticket.id());
        assert_eq!(back.gross_weight_kg(), 33_000);
        assert_eq!(back.corrections().len(), 2);
        let without_event = send(&world, world.request()).await.unwrap().data;
        assert_eq!(without_event, world.store.ticket(ticket.id()).unwrap());
        assert_eq!(event_ids(&world), ["e-1", "e-2", "e-3"]);
    }

    #[tokio::test]
    async fn an_event_id_is_unique_per_scale() {
        let world = World::new().linked();
        let other =
            crate::application::usecases::fixtures::scale(world.company_id, "Balança da filial");
        world.store.add_scale(other.clone());
        send(&world, event(&world, "e-1")).await.unwrap();
        let mut request = event(&world, "e-1");
        request.scale_id = other.id();

        let response = send(&world, request).await.unwrap();

        assert!(response.created);
        assert_eq!(world.store.tickets().len(), 2);
        assert_eq!(event_ids(&world), ["e-1", "e-1"]);
    }

    #[tokio::test]
    async fn an_event_id_is_trimmed_and_refused_blank_with_control_characters_or_too_long() {
        let world = World::new().linked();
        for event_id in ["   ", "e\u{7}1", &"e".repeat(201)] {
            match send(&world, event(&world, event_id)).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                    assert_eq!(field, "event_id");
                }
                other => panic!("expected invalid event_id, got {:?}", other.err()),
            }
        }
        assert!(world.store.tickets().is_empty());

        send(&world, event(&world, &"e".repeat(200))).await.unwrap();
        send(&world, event(&world, "  e-1 \t")).await.unwrap();

        assert_eq!(event_ids(&world), ["e".repeat(200), "e-1".to_string()]);
    }

    #[tokio::test]
    async fn any_event_of_a_removed_ticket_is_a_conflict() {
        let world = World::new().linked();
        let ticket = rejected_with_event(&world, "e-1").await;
        world
            .store
            .update_ticket(ticket.id(), |ticket| ticket.remove_for_test());

        for event_id in ["e-1", "e-9"] {
            assert!(matches!(
                send(&world, event(&world, event_id)).await,
                Err(UseCaseError::Conflict {
                    code: "ticket_conflict",
                    ..
                })
            ));
        }
    }

    #[tokio::test]
    async fn an_event_needs_ticket_create_and_stays_in_its_company() {
        let world = World::new().linked();
        let ticket = rejected_with_event(&world, "e-1").await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(world.company_id, &["ticket:read"]),
                    event(&world, "e-1")
                )
                .await,
            Err(UseCaseError::Forbidden("ticket:create"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(uuid::Uuid::now_v7(), &["ticket:create"]),
                    event(&world, "e-1")
                )
                .await,
            Err(UseCaseError::NotFound("scale"))
        ));
        assert_eq!(world.store.tickets(), [ticket]);
        assert_eq!(event_ids(&world), ["e-1"]);
    }

    #[tokio::test]
    async fn a_new_event_matching_a_hand_correction_never_waits_and_going_back_on_it_does() {
        let world = World::new().linked();
        let ticket = rejected_with_event(&world, "e-1").await;
        correct_plate_by_hand(&world, ticket.id()).await;
        send(
            &world,
            RegisterTicketRequest {
                tractor_plate: Some("XYZ9A87".to_string()),
                ..event(&world, "e-2")
            },
        )
        .await
        .unwrap();

        let matched = world.store.ticket(ticket.id()).unwrap();
        assert!(matched.pending_scale_change().is_none());
        assert_eq!(event_ids(&world), ["e-1", "e-2"]);

        for _ in 0..2 {
            assert_in_stock(send(&world, event(&world, "e-3")).await);
        }

        let held = world.store.ticket(ticket.id()).unwrap();
        assert_eq!(held.tractor_plate().unwrap().as_str(), "XYZ9A87");
        assert_eq!(held.corrections().len(), 1);
        assert_eq!(held.scale_changes().len(), 1);
        assert_eq!(
            held.pending_scale_change().unwrap().changes()[0].field,
            "tractor_plate"
        );
        let mut behind = event(&world, "e-4");
        behind.external_id = "9002".to_string();
        assert!(send(&world, behind).await.unwrap().created);

        world.store.update_ticket(ticket.id(), |ticket| {
            ticket
                .send_scale_change_to_review(&[], Vec::new(), Utc::now())
                .unwrap();
        });
        accept_change(&world, &ticket).await;
        let back = send(&world, event(&world, "e-3")).await.unwrap().data;

        assert_eq!(back.tractor_plate().unwrap().as_str(), "ABC1D23");
        assert_eq!(back.corrections().len(), 2);
        assert_eq!(event_ids(&world), ["e-1", "e-2", "e-4", "e-3"]);
    }
}
