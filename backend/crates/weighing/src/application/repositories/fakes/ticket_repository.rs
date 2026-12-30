use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::{Attempt, CLAIMED, Stored};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::paginate;
use super::store::{FakeAlert, FakeStore};
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::repositories::traits::ticket_repository::{
    Admission, Admit, AdmitManual, AlertBatch, AlertRequest, AlertSettlement, ApprovalFilter,
    AutoReversalDigest, AwaitingScale, CapNotice, CoveredTicket, CoveringExit, Decide, DecideMark,
    DueAlert, DueRemoval, DueScale, DuplicateMatch, Duplicates, ExitChoice, ManualChoices,
    ManualSlot, NearestExits, OriginFilter, PossibleDuplicate, PresenceVerdict, Recorded, RedoView,
    RedoWrite, ReversalCap, ScaleEvent, ScaleReviewSummary, StockAnswer, TicketAliases,
    TicketFilter, TicketKey, TicketRepository,
};
use crate::application::usecases::ticket::month_of;
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::entities::participant_alias::{ParticipantAlias, ParticipantAliasRecord};
use crate::enterprise::entities::product_alias::{ProductAlias, ProductAliasRecord};
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::scale_redo::{RedoCandidate, ScaleRedo};
use crate::enterprise::entities::scale_removal::ScaleRemoval;
use crate::enterprise::entities::ticket::{PresenceStep, Ticket};
use crate::enterprise::value_objects::awaiting_alert::{
    AlertContext, AlertReason, AlertStatus, Placement, catch_up_due, catch_up_summary_gap_start,
    ceiling_window_start, place,
};
use crate::enterprise::value_objects::deletion_reason::DeletionReasonCode;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::manual_discount::ManualDiscountKind;
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::scale_review::{
    RedoMatch, RedoStatus, ScaleChangeStatus, ScaleRemovalStatus, ScaleReview,
};
use crate::enterprise::value_objects::stock_status::StockStatus;
use shared_kernel::events::{MissingProducer, MissingProduct};

struct FakeBatch {
    scale: DueScale,
    alerts: Arc<Mutex<Vec<FakeAlert>>>,
    actions: Arc<Mutex<Vec<ActionPerformed>>>,
    events: Arc<Mutex<Vec<EventEnvelope>>>,
}

#[async_trait]
impl AlertBatch for FakeBatch {
    fn scale(&self) -> &DueScale {
        &self.scale
    }

    async fn settle(self: Box<Self>, settlement: AlertSettlement) -> Result<(), RepositoryError> {
        let at = settlement.at;
        let mut alerts = self.alerts.lock().unwrap();
        for alert in alerts.iter_mut() {
            if alert.status != AlertStatus::Held {
                continue;
            }
            if settlement.dropped.contains(&alert.ticket_id) {
                alert.status = AlertStatus::Dropped;
                alert.settled_at = at;
            } else if settlement.sent.contains(&alert.ticket_id) {
                alert.status = AlertStatus::Sent;
                alert.settled_at = at;
            } else if settlement.postponed.contains(&alert.ticket_id) {
                alert.due_at = settlement.postponed_to;
            }
        }
        self.actions
            .lock()
            .unwrap()
            .extend(settlement.actions.iter().cloned());
        self.events
            .lock()
            .unwrap()
            .extend(settlement.events.iter().cloned());
        Ok(())
    }
}

fn conflict() -> RepositoryError {
    RepositoryError::Conflict("weighing.tickets".to_string())
}

impl FakeStore {
    fn record_alert(&self, alert: &AlertRequest) {
        let mut alerts = self.alerts.lock().unwrap();
        if alerts
            .iter()
            .any(|stored| stored.ticket_id == alert.ticket_id)
        {
            return;
        }
        let immediate_in_window = alerts
            .iter()
            .filter(|stored| {
                stored.scale_id == alert.scale_id
                    && stored.reason == AlertReason::Immediate
                    && stored.settled_at > Some(ceiling_window_start(alert.now))
            })
            .count() as i64;
        let open_batch = |stored: &FakeAlert| {
            stored.scale_id == alert.scale_id
                && stored.catch_up_id.is_some()
                && stored.catch_up_id == alert.catch_up_id
                && stored.status == AlertStatus::Held
                && stored.due_at > Some(alert.now)
        };
        let open_batch_since = alerts
            .iter()
            .filter(|stored| open_batch(stored))
            .map(|s| s.created_at)
            .min();
        let placement = place(
            alert.now,
            alert.catch_up_id.as_deref(),
            AlertContext {
                immediate_in_window,
                open_batch_since,
            },
        );
        let mut row = FakeAlert {
            ticket_id: alert.ticket_id,
            scale_id: alert.scale_id,
            status: AlertStatus::Sent,
            reason: AlertReason::Immediate,
            catch_up_id: None,
            due_at: None,
            created_at: alert.now,
            settled_at: Some(alert.now),
        };
        match placement {
            Placement::Send => self.events.lock().unwrap().push(alert.event.clone()),
            Placement::Hold {
                reason,
                catch_up_id,
                due_at,
            } => {
                row.status = AlertStatus::Held;
                row.reason = reason;
                row.catch_up_id = catch_up_id.clone();
                row.due_at = Some(due_at);
                row.settled_at = None;
                if catch_up_id.is_some() {
                    let due = catch_up_due(alert.now, open_batch_since);
                    for stored in alerts.iter_mut().filter(|stored| open_batch(stored)) {
                        stored.due_at = Some(due);
                    }
                }
            }
        }
        alerts.push(row);
    }

    fn due_alert(&self, ticket: &Ticket, row: &FakeAlert) -> DueAlert {
        let missing_product = ticket.product().and_then(|product| {
            self.product_alias(product.alias_id())
                .filter(|alias| alias.product_id().is_none())
                .map(|alias| MissingProduct {
                    code: alias.external_id().to_string(),
                    name: product.name().map(str::to_string),
                })
        });
        let missing_producer = match self.participant_alias_of(ticket, PartnerType::Producer) {
            None if ticket.participant(PartnerType::Producer).is_none() => {
                Some(MissingProducer { code: None })
            }
            Some(alias) if !alias.link().is_linked() => Some(MissingProducer {
                code: Some(alias.external_id().to_string()),
            }),
            _ => None,
        };
        DueAlert {
            ticket_id: ticket.id(),
            scale_code: ticket.scale_code().to_string(),
            second_weighing_at: ticket.second_weighing_at(),
            producer_name: ticket
                .participant(PartnerType::Producer)
                .and_then(|participant| participant.name())
                .map(str::to_string),
            reason: row.reason,
            catch_up_id: row.catch_up_id.clone(),
            due_at: row.due_at.unwrap_or(row.created_at),
            created_at: row.created_at,
            awaiting: ticket.stock().status() == StockStatus::AwaitingLinks
                && !ticket.is_removed()
                && !ticket.held_by_scale_removal(),
            missing_product,
            missing_producer,
        }
    }

    fn product_alias_of(&self, ticket: &Ticket) -> Option<ProductAlias> {
        ticket
            .product()
            .and_then(|product| self.product_alias(product.alias_id()))
    }

    fn participant_alias_of(
        &self,
        ticket: &Ticket,
        partner_type: PartnerType,
    ) -> Option<ParticipantAlias> {
        ticket
            .participant(partner_type)
            .and_then(|participant| self.participant_alias(participant.alias_id()))
    }

    fn may_redo(&self, old: &Ticket, new: &Ticket, around: DateTime<Utc>) -> bool {
        let producer = |ticket: &Ticket| {
            ticket
                .participant(PartnerType::Producer)
                .map(|participant| participant.alias_id())
        };
        let product = |ticket: &Ticket| ticket.product().map(|product| product.alias_id());
        new.company_id() == old.company_id()
            && new.scale_id() == old.scale_id()
            && new.direction() == old.direction()
            && new.id() != old.id()
            && (new.created_at() - around).num_seconds().abs() <= 48 * 3600
            && producer(new) == producer(old)
            && product(new) == product(old)
            && !self.redos().iter().any(|redo| {
                redo.new_ticket_id() == new.id()
                    && (redo.is_open() || redo.old_ticket_id() == old.id())
            })
    }

    fn old_one_in_review(&self, new_id: Uuid) -> Option<Ticket> {
        let new = self.ticket(new_id)?;
        let redos = self.redos();
        self.tickets().into_iter().find(|old| {
            let in_stock = matches!(
                old.stock().status(),
                StockStatus::Requested | StockStatus::Posted | StockStatus::ReversalRequested
            );
            let Some(removal) = old.pending_scale_removal().filter(|removal| {
                matches!(
                    removal.status(),
                    ScaleRemovalStatus::Open
                        | ScaleRemovalStatus::Reverting
                        | ScaleRemovalStatus::InReview
                )
            }) else {
                return false;
            };
            let pair = redos
                .iter()
                .find(|redo| redo.old_ticket_id() == old.id() && redo.is_open());
            let around = removal
                .removed_at_scale_at()
                .unwrap_or(removal.detected_at());
            in_stock
                && !old.is_removed()
                && match pair {
                    Some(pair) => pair.new_ticket_id() == new.id(),
                    None => self.may_redo(old, &new, around),
                }
        })
    }

    fn free_to_enter(&self) -> Vec<TicketKey> {
        let mut keys = self.awaiting_open_month();
        keys.retain(|key| self.old_one_in_review(key.id).is_none());
        keys
    }

    fn awaiting_open_month(&self) -> Vec<TicketKey> {
        self.tickets()
            .iter()
            .filter(|ticket| ticket.awaits_open_month() && !ticket.held_by_scale_removal())
            .map(|ticket| TicketKey {
                company_id: ticket.company_id(),
                id: ticket.id(),
                second_weighing_at: ticket.second_weighing_at(),
            })
            .collect()
    }

    fn matches(&self, ticket: &Ticket, filter: &TicketFilter) -> bool {
        let participant_aliases: Vec<(PartnerType, ParticipantAlias)> = ticket
            .participants()
            .iter()
            .filter_map(|participant| {
                self.participant_alias(participant.alias_id())
                    .map(|alias| (participant.partner_type(), alias))
            })
            .collect();
        let product_alias = self.product_alias_of(ticket);
        let manual_scale = self.is_manual_scale(ticket.scale_id());
        filter
            .scale_id
            .is_none_or(|id| ticket.scale_id() == id && !manual_scale)
            && filter.origin.is_none_or(|origin| match origin {
                OriginFilter::Scale => !manual_scale,
                OriginFilter::Manual => manual_scale,
            })
            && filter.period.contains(ticket.second_weighing_at())
            && filter
                .scale_code
                .as_deref()
                .is_none_or(|code| ticket.scale_code() == code)
            && filter
                .direction
                .is_none_or(|direction| ticket.direction() == direction)
            && filter
                .third_party
                .is_none_or(|third_party| ticket.third_party() == third_party)
            && filter
                .corrected
                .is_none_or(|corrected| ticket.is_corrected() == corrected)
            && filter
                .stock_status
                .is_none_or(|status| ticket.stock().status() == status)
            && filter
                .negative_balance
                .is_none_or(|negative| ticket.stock().negative_balance().is_some() == negative)
            && filter
                .removed_at_scale
                .is_none_or(|wanted| ticket.pending_scale_removal().is_some() == wanted)
            && filter
                .do_not_post
                .is_none_or(|wanted| ticket.stock().do_not_post() == wanted)
            && filter.single_discount_waiting.is_none_or(|wanted| {
                let expects_discounts = product_alias
                    .as_ref()
                    .and_then(ProductAlias::product_id)
                    .is_some_and(|id| filter.discounted_product_ids.contains(&id));
                ticket.discount_check_waits(expects_discounts) == wanted
            })
            && filter
                .weight_check_waiting
                .is_none_or(|wanted| ticket.weight_check_waits() == wanted)
            && filter
                .possible_duplicate
                .is_none_or(|wanted| ticket.waits_as_possible_duplicate() == wanted)
            && filter.manual_approval.is_none_or(|wanted| {
                let found = if ticket.waits_for_approval() {
                    ApprovalFilter::Waiting
                } else if ticket.is_refused_in_approval() {
                    ApprovalFilter::Refused
                } else {
                    ApprovalFilter::Clear
                };
                found == wanted
            })
            && filter
                .awaiting_month
                .is_none_or(|wanted| ticket.awaits_open_month() == wanted)
            && filter.scale_kept.is_none_or(|wanted| {
                ticket
                    .pending_scale_removal()
                    .is_some_and(|removal| removal.status() == ScaleRemovalStatus::Kept)
                    == wanted
            })
            && filter
                .scale_redo_target
                .is_none_or(|wanted| !ticket.held_by_scale_removal() == wanted)
            && (filter.scale_redo_target != Some(true) || !manual_scale)
            && filter.scale_review.is_none_or(|review| match review {
                ScaleReview::MonthClosed => {
                    ticket.awaits_open_month() && !ticket.held_by_scale_removal()
                }
                ScaleReview::Change => ticket
                    .pending_scale_change()
                    .is_some_and(|change| change.shows_in_review(Utc::now())),
                ScaleReview::Removal | ScaleReview::ReasonPending => ticket
                    .pending_scale_removal()
                    .is_some_and(|removal| match review {
                        ScaleReview::Removal => removal.status() == ScaleRemovalStatus::InReview,
                        ScaleReview::Change | ScaleReview::MonthClosed => false,
                        ScaleReview::ReasonPending => removal.reason().is_none(),
                    }),
            })
            && filter.product_alias_id.is_none_or(|id| {
                ticket
                    .product()
                    .is_some_and(|product| product.alias_id() == id)
            })
            && filter.participant_alias_id.is_none_or(|id| {
                ticket
                    .participants()
                    .iter()
                    .any(|participant| participant.alias_id() == id)
            })
            && filter.product_id.is_none_or(|id| {
                product_alias
                    .as_ref()
                    .is_some_and(|alias| alias.product_id() == Some(id))
            })
            && filter.partner.is_none_or(|partner| {
                participant_aliases.iter().any(|(partner_type, alias)| {
                    alias.partner_id() == Some(partner.partner_id)
                        && partner
                            .partner_type
                            .is_none_or(|wanted| wanted == *partner_type)
                })
            })
            && filter.search.as_ref().is_none_or(|search| {
                let text = search.text.to_lowercase();
                let name_matches = |name: Option<&str>, normalized: Option<&str>| {
                    name.is_some_and(|name| name.to_lowercase().contains(&text))
                        || search.name.as_ref().zip(normalized).is_some_and(
                            |(wanted, normalized)| normalized.contains(wanted.as_str()),
                        )
                };
                ticket.scale_code().to_lowercase().contains(&text)
                    || ticket.external_id().to_lowercase().contains(&text)
                    || search.plate.as_deref().is_some_and(|plate| {
                        ticket
                            .tractor_plate()
                            .into_iter()
                            .chain(ticket.trailer_plates())
                            .any(|stored| stored.as_str().contains(plate))
                    })
                    || ticket.participants().iter().any(|participant| {
                        let alias = self.participant_alias(participant.alias_id());
                        name_matches(
                            participant.name(),
                            alias.as_ref().map(|alias| alias.normalized_name().as_str()),
                        )
                    })
                    || ticket.product().is_some_and(|product| {
                        name_matches(
                            product.name(),
                            product_alias
                                .as_ref()
                                .map(|alias| alias.normalized_name().as_str()),
                        )
                    })
                    || ticket.manual().is_some_and(|manual| {
                        search.manual_number == Some(manual.number)
                            || search.document_key.as_deref().is_some_and(|key| {
                                manual
                                    .source_document
                                    .as_ref()
                                    .is_some_and(|document| document.key().contains(key))
                            })
                    })
                    || (manual_scale
                        && (product_alias.as_ref().is_some_and(|alias| {
                            alias
                                .product_id()
                                .is_some_and(|id| search.product_ids.contains(&id))
                        }) || participant_aliases.iter().any(|(_, alias)| {
                            alias
                                .partner_id()
                                .is_some_and(|id| search.partner_ids.contains(&id))
                        })))
            })
    }

    fn manual_product_alias(
        &self,
        scale: &Scale,
        company_id: Uuid,
        product_id: Uuid,
    ) -> ProductAlias {
        let code = product_id.to_string();
        let mut products = self.product_aliases.lock().unwrap();
        if let Some(alias) = products
            .iter()
            .find(|alias| alias.scale_id() == scale.id() && alias.external_id() == code)
        {
            return alias.clone();
        }
        let alias = ProductAlias::restore(ProductAliasRecord {
            id: Uuid::now_v7(),
            company_id,
            scale_id: scale.id(),
            external_id: code,
            name: None,
            product_id: Some(product_id),
            no_stock: false,
            created_at: Utc::now(),
        })
        .unwrap();
        products.push(alias.clone());
        alias
    }

    fn manual_discount_aliases(
        &self,
        scale: &Scale,
        choices: &ManualChoices,
    ) -> Vec<DiscountAlias> {
        let mut stored = self.discount_aliases.lock().unwrap();
        choices
            .discounts
            .iter()
            .map(|kind| {
                if let Some(alias) = stored.iter().find(|alias| {
                    alias.scale_id() == scale.id() && alias.external_id() == kind.code()
                }) {
                    return alias.clone();
                }
                let mut alias = DiscountAlias::new(
                    choices.company_id,
                    scale.id(),
                    kind.code(),
                    Some(kind.label()),
                )
                .unwrap();
                alias
                    .mark(
                        *kind == ManualDiscountKind::Moisture,
                        *kind == ManualDiscountKind::Impurity,
                    )
                    .unwrap();
                stored.push(alias.clone());
                alias
            })
            .collect()
    }

    fn resolve_manual(&self, scale: &Scale, choices: &ManualChoices) -> TicketAliases {
        let product = choices
            .product_id
            .map(|product_id| self.manual_product_alias(scale, choices.company_id, product_id));
        let mut wanted: Vec<(PartnerType, String, Option<Uuid>, bool)> = choices
            .partners
            .iter()
            .map(|(partner_type, id)| (*partner_type, id.to_string(), Some(*id), false))
            .collect();
        if choices.own_stock {
            wanted.push((PartnerType::Producer, "own_stock".to_string(), None, true));
        }
        let mut stored = self.participant_aliases.lock().unwrap();
        let participants = wanted
            .into_iter()
            .map(|(partner_type, code, partner_id, own_stock)| {
                match stored.iter().find(|alias| {
                    alias.scale_id() == scale.id()
                        && alias.partner_type() == partner_type
                        && alias.external_id() == code
                }) {
                    Some(alias) => alias.clone(),
                    None => {
                        let alias = ParticipantAlias::restore(ParticipantAliasRecord {
                            id: Uuid::now_v7(),
                            company_id: choices.company_id,
                            scale_id: scale.id(),
                            partner_type,
                            external_id: code,
                            name: None,
                            partner_id,
                            own_stock,
                            created_at: Utc::now(),
                        })
                        .unwrap();
                        stored.push(alias.clone());
                        alias
                    }
                }
            })
            .collect();
        TicketAliases {
            product,
            participants,
            discounts: self.manual_discount_aliases(scale, choices),
        }
    }

    fn exits_with_covers(&self) -> Vec<CoveringExit> {
        let tickets = self.tickets();
        let mut exits = self.exits.lock().unwrap().clone();
        for exit in &mut exits {
            exit.covers = tickets
                .iter()
                .filter(|ticket| {
                    !ticket.is_removed()
                        && ticket.stock().mark().is_some_and(|mark| {
                            (mark.covered_by, mark.covered_by_id) == (exit.kind, exit.id)
                        })
                })
                .map(|ticket| CoveredTicket {
                    ticket_id: ticket.id(),
                    scale_code: ticket.scale_code().to_string(),
                    weight_grams: ticket.final_weight_grams(),
                    removed_at_scale: ticket.held_by_scale_removal(),
                    load_key: ticket.load_key(),
                })
                .collect();
        }
        exits
    }

    fn links_complete(&self, ticket: &Ticket) -> bool {
        self.product_alias_of(ticket)
            .is_some_and(|alias| alias.product_id().is_some())
            && self
                .participant_alias_of(ticket, PartnerType::Producer)
                .is_some_and(|alias| alias.link().is_linked())
    }

    fn store_ticket(&self, ticket: &Ticket) -> Result<(), RepositoryError> {
        let mut tickets = self.tickets.lock().unwrap();
        let Some(index) = tickets.iter().position(|stored| {
            stored.id() == ticket.id() && stored.company_id() == ticket.company_id()
        }) else {
            return Err(conflict());
        };
        if tickets[index].version() != ticket.version() {
            return Err(conflict());
        }
        tickets[index] = ticket.with_next_version();
        Ok(())
    }

    fn resolve(&self, candidates: &TicketAliases) -> TicketAliases {
        let mut resolved = TicketAliases::default();
        if let Some(candidate) = &candidates.product {
            let mut aliases = self.product_aliases.lock().unwrap();
            let stored = match aliases.iter_mut().find(|alias| {
                alias.scale_id() == candidate.scale_id()
                    && alias.external_id() == candidate.external_id()
            }) {
                Some(alias) => {
                    if let Some(name) = candidate.name() {
                        alias.rename(name).unwrap();
                    }
                    alias.clone()
                }
                None => {
                    aliases.push(candidate.clone());
                    candidate.clone()
                }
            };
            resolved.product = Some(stored);
        }
        for candidate in &candidates.participants {
            let mut aliases = self.participant_aliases.lock().unwrap();
            let stored = match aliases.iter_mut().find(|alias| {
                alias.scale_id() == candidate.scale_id()
                    && alias.partner_type() == candidate.partner_type()
                    && alias.external_id() == candidate.external_id()
            }) {
                Some(alias) => {
                    if let Some(name) = candidate.name() {
                        alias.rename(name).unwrap();
                    }
                    alias.clone()
                }
                None => {
                    aliases.push(candidate.clone());
                    candidate.clone()
                }
            };
            resolved.participants.push(stored);
        }
        for candidate in &candidates.discounts {
            let mut aliases = self.discount_aliases.lock().unwrap();
            let stored = match aliases.iter_mut().find(|alias| {
                alias.scale_id() == candidate.scale_id()
                    && alias.external_id() == candidate.external_id()
            }) {
                Some(alias) => {
                    if let Some(name) = candidate.name() {
                        alias.rename(name).unwrap();
                    }
                    alias.clone()
                }
                None => {
                    aliases.push(candidate.clone());
                    candidate.clone()
                }
            };
            resolved.discounts.push(stored);
        }
        resolved
    }
}

#[async_trait]
impl TicketRepository for FakeStore {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Ticket>, RepositoryError> {
        Ok(TicketRepository::find_any(self, company_id, id)
            .await?
            .filter(|ticket| !ticket.is_removed()))
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Ticket>, RepositoryError> {
        Ok(self
            .ticket(id)
            .filter(|ticket| ticket.company_id() == company_id))
    }

    async fn find_by_external_id(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &str,
    ) -> Result<Option<Ticket>, RepositoryError> {
        Ok(self.tickets().into_iter().find(|ticket| {
            ticket.company_id() == company_id
                && ticket.scale_id() == scale_id
                && ticket.external_id() == external_id
        }))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TicketFilter,
        page: &PageRequest,
    ) -> Result<Page<Ticket>, RepositoryError> {
        let mut tickets: Vec<Ticket> = self
            .tickets()
            .into_iter()
            .filter(|ticket| {
                ticket.company_id() == company_id && ticket.is_removed() == filter.removed
            })
            .filter(|ticket| self.matches(ticket, filter))
            .collect();
        tickets.sort_by_key(|ticket| std::cmp::Reverse((ticket.second_weighing_at(), ticket.id())));
        if let Some(review) = filter.scale_review {
            tickets.sort_by_key(|ticket| {
                let detected = match review {
                    ScaleReview::Change => ticket
                        .pending_scale_change()
                        .map(|change| change.detected_at()),
                    ScaleReview::MonthClosed => None,
                    ScaleReview::Removal | ScaleReview::ReasonPending => ticket
                        .pending_scale_removal()
                        .map(|removal| removal.detected_at()),
                };
                (detected, ticket.id())
            });
        }
        Ok(paginate(tickets, page))
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        Ok(self
            .attempts
            .lock()
            .unwrap()
            .iter()
            .find(|(saved, _)| {
                (saved.company_id, saved.caller_id, saved.key)
                    == (attempt.company_id, attempt.caller_id, attempt.key)
            })
            .map(|(saved, record_id)| Stored {
                request_hash: saved.request_hash.clone(),
                record_id: *record_id,
            }))
    }

    async fn register_manual(
        &self,
        choices: &ManualChoices,
        claim: Option<(&Attempt, Uuid)>,
        admit: &AdmitManual<'_>,
    ) -> Result<Ticket, RepositoryError> {
        if let Some((attempt, _)) = claim
            && self.find_attempt(attempt).await?.is_some()
        {
            return Err(RepositoryError::Conflict(CLAIMED.to_string()));
        }
        let scale = match ScaleRepository::manual(self, choices.company_id).await? {
            Some(scale) => scale,
            None => {
                let scale = Scale::new_manual(choices.company_id, choices.user_id);
                self.scales.lock().unwrap().push(scale.clone());
                scale
            }
        };
        let number = {
            let counters = self.manual_counters.lock().unwrap();
            counters.get(&choices.company_id).copied().unwrap_or(0) + 1
        };
        let aliases = self.resolve_manual(&scale, choices);
        let admission = admit(&ManualSlot {
            scale: &scale,
            number,
            aliases: &aliases,
        })
        .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
        self.manual_counters
            .lock()
            .unwrap()
            .insert(choices.company_id, number);
        self.attempts
            .lock()
            .unwrap()
            .extend(claim.map(|(attempt, ticket_id)| (attempt.clone(), ticket_id)));
        self.tickets.lock().unwrap().push(admission.ticket.clone());
        self.record(&admission.action, &admission.events);
        Ok(admission.ticket)
    }

    async fn manual_aliases(
        &self,
        choices: &ManualChoices,
    ) -> Result<TicketAliases, RepositoryError> {
        let scale = match ScaleRepository::manual(self, choices.company_id).await? {
            Some(scale) => scale,
            None => {
                let scale = Scale::new_manual(choices.company_id, choices.user_id);
                self.scales.lock().unwrap().push(scale.clone());
                scale
            }
        };
        Ok(self.resolve_manual(&scale, choices))
    }

    async fn duplicates(
        &self,
        company_id: Uuid,
        direction: Direction,
        plate: &Plate,
        day: NaiveDate,
    ) -> Result<Duplicates, RepositoryError> {
        let mut found: Vec<Ticket> = self
            .tickets
            .lock()
            .unwrap()
            .iter()
            .filter(|ticket| {
                ticket.company_id() == company_id
                    && !ticket.is_removed()
                    && ticket.direction() == direction
                    && ticket.tractor_plate() == Some(plate)
                    && ticket
                        .second_weighing_at()
                        .with_timezone(&chrono_tz::America::Sao_Paulo)
                        .date_naive()
                        == day
            })
            .cloned()
            .collect();
        found.sort_by_key(|ticket| (ticket.second_weighing_at(), ticket.id()));
        Ok(Duplicates {
            count: found.len() as i64,
            matches: found
                .iter()
                .take(5)
                .map(|ticket| DuplicateMatch {
                    id: ticket.id(),
                    code: ticket.scale_code().to_string(),
                    manual: self.is_manual_scale(ticket.scale_id()),
                    second_weighing_at: ticket.second_weighing_at(),
                })
                .collect(),
        })
    }

    async fn register(
        &self,
        candidates: &TicketAliases,
        admit: &Admit<'_>,
    ) -> Result<Ticket, RepositoryError> {
        let snapshot = (
            self.product_aliases.lock().unwrap().clone(),
            self.participant_aliases.lock().unwrap().clone(),
            self.discount_aliases.lock().unwrap().clone(),
        );
        let rollback = || {
            *self.product_aliases.lock().unwrap() = snapshot.0.clone();
            *self.participant_aliases.lock().unwrap() = snapshot.1.clone();
            *self.discount_aliases.lock().unwrap() = snapshot.2.clone();
        };
        let mut resolved = self.resolve(candidates);
        if let Some(change) = self.aliases_on_write.lock().unwrap().take() {
            change(&mut resolved);
        }
        let admission = match admit(&resolved) {
            Ok(admission) => admission,
            Err(error) => {
                rollback();
                return Err(RepositoryError::Unexpected(Box::new(error)));
            }
        };
        let mut tickets = self.tickets.lock().unwrap();
        if tickets.iter().any(|stored| {
            stored.id() == admission.ticket.id()
                || (stored.scale_id() == admission.ticket.scale_id()
                    && stored.external_id() == admission.ticket.external_id())
        }) {
            drop(tickets);
            rollback();
            return Err(RepositoryError::Conflict(
                "tickets_external_id_key".to_string(),
            ));
        }
        if let Some(event) = &admission.scale_event
            && let Err(error) = self.insert_event(event)
        {
            drop(tickets);
            rollback();
            return Err(error);
        }
        tickets.push(admission.ticket.clone());
        drop(tickets);
        self.record(&admission.action, &admission.events);
        if let Some(alert) = &admission.alert {
            self.record_alert(alert);
        }
        Ok(admission.ticket)
    }

    async fn resend(
        &self,
        candidates: &TicketAliases,
        apply: &Admit<'_>,
    ) -> Result<Ticket, RepositoryError> {
        let snapshot = (
            self.product_aliases.lock().unwrap().clone(),
            self.participant_aliases.lock().unwrap().clone(),
            self.discount_aliases.lock().unwrap().clone(),
        );
        let rollback = || {
            *self.product_aliases.lock().unwrap() = snapshot.0.clone();
            *self.participant_aliases.lock().unwrap() = snapshot.1.clone();
            *self.discount_aliases.lock().unwrap() = snapshot.2.clone();
        };
        let mut resolved = self.resolve(candidates);
        if let Some(change) = self.aliases_on_write.lock().unwrap().take() {
            change(&mut resolved);
        }
        let admission = match apply(&resolved) {
            Ok(admission) => admission,
            Err(error) => {
                rollback();
                return Err(RepositoryError::Unexpected(Box::new(error)));
            }
        };
        if let Some(event) = &admission.scale_event
            && let Err(error) = self.insert_event(event)
        {
            rollback();
            return Err(error);
        }
        if let Err(error) = self.store_ticket(&admission.ticket) {
            self.scale_events
                .lock()
                .unwrap()
                .retain(|stored| Some(stored) != admission.scale_event.as_ref());
            rollback();
            return Err(error);
        }
        self.record(&admission.action, &admission.events);
        if let Some(alert) = &admission.alert {
            self.record_alert(alert);
        }
        Ok(admission.ticket)
    }

    async fn possible_duplicates(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<PossibleDuplicate>, RepositoryError> {
        let (removed, compared): (Vec<Ticket>, Vec<Ticket>) = self
            .tickets()
            .into_iter()
            .filter(|ticket| ticket.company_id() == company_id && ticket.load_key().is_some())
            .partition(Ticket::is_removed);
        let matched = |ticket: &Ticket, manual: &Ticket| {
            let same_load = |other: &&Ticket| other.load_key() == ticket.load_key();
            let duplicates = removed
                .iter()
                .filter(same_load)
                .filter(|other| other.manual().is_none() && other.waits_as_possible_duplicate())
                .filter(|other| other.deleted_at() > Some(manual.created_at()))
                .filter(|other| {
                    other.pending_scale_removal().is_none_or(|removal| {
                        removal
                            .reason()
                            .is_some_and(|reason| reason.code() == DeletionReasonCode::Duplicate)
                    })
                })
                .count();
            let typed = compared
                .iter()
                .filter(same_load)
                .filter(|other| other.manual().is_some() && other.stock().status().in_stock())
                .filter(|other| other.created_at() >= manual.created_at())
                .count();
            ticket.manual().is_none() && duplicates >= typed
        };
        let dismissed =
            |ticket: &Ticket| ticket.stock().posted_anyway_for() == ticket.load_key().as_deref();
        Ok(compared
            .iter()
            .filter(|ticket| ticket_ids.contains(&ticket.id()))
            .flat_map(|ticket| {
                compared
                    .iter()
                    .filter(move |other| {
                        if other.id() == ticket.id() || other.load_key() != ticket.load_key() {
                            return false;
                        }
                        match (ticket.manual().is_some(), other.manual().is_some()) {
                            (true, true) => return false,
                            (false, false) => {}
                            _ => {
                                let status = ticket.stock().status();
                                return !matches!(
                                    status,
                                    StockStatus::Skipped
                                        | StockStatus::Posted
                                        | StockStatus::ReversalRequested
                                ) && other.stock().status().in_stock()
                                    && !dismissed(ticket)
                                    && !matched(ticket, other);
                            }
                        }
                        let (unmarked, wanted) = if ticket.stock().do_not_post() {
                            (*other, other.stock().status().in_stock())
                        } else {
                            let status = ticket.stock().status();
                            (ticket, status != StockStatus::Skipped)
                        };
                        other.stock().do_not_post() != ticket.stock().do_not_post()
                            && wanted
                            && !dismissed(unmarked)
                    })
                    .map(move |other| PossibleDuplicate {
                        ticket_id: ticket.id(),
                        other_id: other.id(),
                        other_code: other.scale_code().to_string(),
                        other_do_not_post: other.stock().do_not_post(),
                        other_removed_at_scale: other.held_by_scale_removal(),
                    })
            })
            .collect())
    }

    async fn covered_ticket(
        &self,
        _company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(Uuid, String)>, RepositoryError> {
        Ok(self.covered.lock().unwrap().get(&id).cloned())
    }

    async fn covering_exits(
        &self,
        _company_id: Uuid,
        product_id: Uuid,
        near: DateTime<Utc>,
    ) -> Result<NearestExits, RepositoryError> {
        let mut exits = self.exits_with_covers();
        exits.retain(|exit| exit.product_id == product_id);
        exits.sort_by_key(|exit| ((exit.occurred_at - near).abs(), exit.id));
        Ok(NearestExits {
            exits,
            has_more: false,
        })
    }

    async fn exits_by_ids(
        &self,
        _company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CoveringExit>, RepositoryError> {
        let mut exits = self.exits_with_covers();
        exits.retain(|exit| ids.contains(&exit.id));
        Ok(exits)
    }

    async fn mark_do_not_post(
        &self,
        choice: &ExitChoice,
        decide: &DecideMark<'_>,
    ) -> Result<Ticket, UseCaseError> {
        let exits = self.exits_with_covers();
        let write = decide(
            exits
                .iter()
                .find(|exit| (exit.kind, exit.id) == (choice.kind, choice.id)),
        )?;
        self.store_ticket(&write.ticket)?;
        if let Some(moved) = &write.moved_from {
            self.store_ticket(moved)?;
        }
        for recorded in &write.records {
            self.record(&recorded.action, &recorded.events);
        }
        Ok(write.ticket)
    }

    async fn find_event(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        event_id: &str,
    ) -> Result<Option<ScaleEvent>, RepositoryError> {
        Ok(self.scale_events().into_iter().find(|event| {
            event.scale_id == scale_id
                && event.event_id == event_id
                && self
                    .ticket(event.ticket_id)
                    .is_some_and(|ticket| ticket.company_id() == company_id)
        }))
    }

    async fn record_event(
        &self,
        event: &ScaleEvent,
        ticket: Option<&Ticket>,
    ) -> Result<(), RepositoryError> {
        self.insert_event(event)?;
        if let Some(ticket) = ticket
            && let Err(error) = self.store_ticket(ticket)
        {
            self.scale_events
                .lock()
                .unwrap()
                .retain(|stored| stored != event);
            return Err(error);
        }
        Ok(())
    }

    async fn save(
        &self,
        ticket: &Ticket,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<Option<Ticket>, RepositoryError> {
        if self.failing_saves.lock().unwrap().contains(&ticket.id()) {
            return Err(RepositoryError::Unexpected("the database failed".into()));
        }
        self.store_ticket(ticket)?;
        self.record(action, events);
        Ok(None)
    }

    async fn report_presence(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &str,
        decide: &Decide<'_>,
    ) -> Result<Option<PresenceVerdict>, UseCaseError> {
        let Some(ticket) =
            TicketRepository::find_by_external_id(self, company_id, scale_id, external_id).await?
        else {
            return Ok(None);
        };
        let verdict = decide(&ticket)?;
        if matches!(verdict.step, PresenceStep::Ignored | PresenceStep::Limited) {
            return Ok(Some(verdict));
        }
        let opened = match &verdict.step {
            PresenceStep::Opened { .. } | PresenceStep::DeletedAgain { .. } => true,
            PresenceStep::Returned { after, .. } => !after.is_returned(),
            _ => false,
        };
        self.update_ticket(ticket.id(), |stored| {
            stored.apply_presence(&verdict.step);
            if opened {
                *stored = stored.with_next_version();
            }
        });
        self.update_scale(scale_id, |scale| {
            scale.accept_first_presence_for_test(Utc::now())
        });
        if let Some(action) = &verdict.action {
            self.record(action, &verdict.events);
        }
        Ok(Some(verdict))
    }

    async fn save_scale_removal(
        &self,
        ticket: &Ticket,
        removal: &ScaleRemoval,
        records: &[Recorded],
    ) -> Result<Option<Ticket>, RepositoryError> {
        let pending = self
            .ticket(ticket.id())
            .and_then(|stored| stored.pending_scale_removal().map(ScaleRemoval::id));
        if pending != Some(removal.id()) {
            return Err(RepositoryError::Conflict(
                "weighing.ticket_scale_removals".to_string(),
            ));
        }
        self.store_ticket(ticket)?;
        for recorded in records {
            self.record(&recorded.action, &recorded.events);
        }
        Ok(None)
    }

    async fn save_scale_resolution(
        &self,
        ticket: &Ticket,
        removal: &ScaleRemoval,
        records: &[Recorded],
        cap_notice: Option<CapNotice>,
        reversal_cap: Option<ReversalCap>,
    ) -> Result<Option<Ticket>, RepositoryError> {
        if let Some(cap) = reversal_cap {
            let used = ScaleRepository::auto_reversal_volumes(
                self,
                ticket.company_id(),
                &[cap.scale_id],
                cap.at,
            )
            .await?
            .get(&cap.scale_id)
            .map_or(i64::MAX, |volume| volume.used_last_24h);
            if used >= cap.limit {
                return Err(RepositoryError::Conflict("weighing.scales".to_string()));
            }
        }
        if let Some(notice) = cap_notice {
            let due = self
                .scale(notice.scale_id)
                .is_some_and(|scale| scale.cap_notice_due(notice.at));
            if !due {
                return Err(RepositoryError::Conflict("weighing.scales".to_string()));
            }
        }
        TicketRepository::save_scale_removal(self, ticket, removal, records).await?;
        if let Some(notice) = cap_notice {
            self.update_scale(notice.scale_id, |scale| {
                scale.notice_cap_for_test(notice.at)
            });
        }
        Ok(None)
    }

    async fn scale_removals_due(
        &self,
        after: Option<DueRemoval>,
        limit: i64,
    ) -> Result<Vec<DueRemoval>, RepositoryError> {
        let mut due: Vec<DueRemoval> = self
            .tickets()
            .iter()
            .filter(|ticket| !ticket.is_removed())
            .filter_map(|ticket| {
                let removal = ticket.pending_scale_removal()?;
                let open =
                    removal.status() == ScaleRemovalStatus::Open && !ticket.stock_in_flight();
                (open || removal.owes_links_recheck()).then(|| DueRemoval {
                    key: TicketKey {
                        company_id: ticket.company_id(),
                        id: ticket.id(),
                        second_weighing_at: ticket.second_weighing_at(),
                    },
                    detected_at: removal.detected_at(),
                    episode_id: removal.id(),
                })
            })
            .filter(|due| {
                after.is_none_or(|after| {
                    (due.detected_at, due.episode_id) > (after.detected_at, after.episode_id)
                })
            })
            .collect();
        due.sort_by_key(|due| (due.detected_at, due.episode_id));
        Ok(due
            .into_iter()
            .take(usize::try_from(limit).unwrap_or_default())
            .collect())
    }

    async fn auto_reversals_between(
        &self,
        day: NaiveDate,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<AutoReversalDigest>, RepositoryError> {
        let summarized = self.auto_summaries.lock().unwrap().clone();
        let mut digests: Vec<AutoReversalDigest> = Vec::new();
        let mut reversed: Vec<(Uuid, DateTime<Utc>, Ticket)> = self
            .tickets()
            .into_iter()
            .flat_map(|ticket| {
                ticket
                    .scale_removals()
                    .iter()
                    .filter(|removal| removal.automatic())
                    .filter_map(|removal| removal.reversed_at())
                    .filter(|at| *at >= from && *at < to)
                    .map(|at| (ticket.scale_id(), at, ticket.clone()))
                    .collect::<Vec<_>>()
            })
            .filter(|(scale_id, ..)| !summarized.contains(&(*scale_id, day)))
            .collect();
        reversed.sort_by_key(|(scale_id, at, ticket)| (*scale_id, *at, ticket.id()));
        for (scale_id, _, ticket) in reversed {
            let entry = (ticket.id(), ticket.scale_code().to_string());
            match digests
                .iter_mut()
                .find(|digest| digest.scale_id == scale_id)
            {
                Some(digest) => digest.tickets.push(entry),
                None => {
                    let Some(scale) = self.scale(scale_id) else {
                        continue;
                    };
                    digests.push(AutoReversalDigest {
                        company_id: scale.company_id(),
                        scale_id,
                        scale_name: scale.name().to_string(),
                        responsible_user_id: scale.responsible_user_id(),
                        tickets: vec![entry],
                    });
                }
            }
        }
        Ok(digests)
    }

    async fn record_auto_reversal_summary(
        &self,
        scale_id: Uuid,
        day: NaiveDate,
        action: &ActionPerformed,
        event: &EventEnvelope,
    ) -> Result<bool, RepositoryError> {
        if self.failing_saves.lock().unwrap().contains(&scale_id) {
            return Err(RepositoryError::Unexpected("summary refused".into()));
        }
        if !self.auto_summaries.lock().unwrap().insert((scale_id, day)) {
            return Ok(false);
        }
        self.record(action, std::slice::from_ref(event));
        Ok(true)
    }

    async fn scale_review_summary(
        &self,
        company_id: Uuid,
    ) -> Result<ScaleReviewSummary, RepositoryError> {
        let pending: Vec<ScaleRemoval> = self
            .tickets()
            .iter()
            .filter(|ticket| ticket.company_id() == company_id && !ticket.is_removed())
            .filter_map(|ticket| ticket.pending_scale_removal().cloned())
            .collect();
        let changes = self
            .tickets()
            .iter()
            .filter(|ticket| ticket.company_id() == company_id && !ticket.is_removed())
            .filter(|ticket| {
                ticket
                    .pending_scale_change()
                    .is_some_and(|change| change.shows_in_review(Utc::now()))
            })
            .count() as i64;
        let in_stock_situation = |status: StockStatus| {
            self.tickets()
                .iter()
                .filter(|ticket| ticket.company_id() == company_id && !ticket.is_removed())
                .filter(|ticket| {
                    ticket.stock().status() == status
                        && !ticket.waits_as_possible_duplicate()
                        && !ticket.awaits_open_month()
                        && !ticket.waits_for_approval()
                        && !ticket.is_refused_in_approval()
                })
                .count() as i64
        };
        Ok(ScaleReviewSummary {
            removals: pending
                .iter()
                .filter(|removal| removal.status() == ScaleRemovalStatus::InReview)
                .count() as i64,
            changes,
            reasons_pending: pending
                .iter()
                .filter(|removal| removal.reason().is_none())
                .count() as i64,
            months_closed: self
                .awaiting_open_month()
                .iter()
                .filter(|key| key.company_id == company_id)
                .count() as i64,
            awaiting_links: in_stock_situation(StockStatus::AwaitingLinks),
            rejected: in_stock_situation(StockStatus::Rejected),
            possible_duplicates: self
                .tickets()
                .iter()
                .filter(|ticket| ticket.company_id() == company_id && !ticket.is_removed())
                .filter(|ticket| ticket.waits_as_possible_duplicate())
                .count() as i64,
            awaiting_approval: self
                .tickets()
                .iter()
                .filter(|ticket| ticket.company_id() == company_id && !ticket.is_removed())
                .filter(|ticket| ticket.waits_for_approval())
                .count() as i64,
        })
    }

    async fn save_scale_change_resolution(
        &self,
        ticket: &Ticket,
        records: &[Recorded],
        cap_notice: Option<CapNotice>,
        reversal_cap: Option<ReversalCap>,
    ) -> Result<Option<Ticket>, RepositoryError> {
        if let Some(cap) = reversal_cap {
            let used = ScaleRepository::auto_reversal_volumes(
                self,
                ticket.company_id(),
                &[cap.scale_id],
                cap.at,
            )
            .await?
            .get(&cap.scale_id)
            .map_or(i64::MAX, |volume| volume.used_last_24h);
            if used >= cap.limit {
                return Err(RepositoryError::Conflict("weighing.scales".to_string()));
            }
        }
        if let Some(notice) = cap_notice {
            let due = self
                .scale(notice.scale_id)
                .is_some_and(|scale| scale.cap_notice_due(notice.at));
            if !due {
                return Err(RepositoryError::Conflict("weighing.scales".to_string()));
            }
        }
        self.store_ticket(ticket)?;
        for recorded in records {
            self.record(&recorded.action, &recorded.events);
        }
        if let Some(notice) = cap_notice {
            self.update_scale(notice.scale_id, |scale| {
                scale.notice_cap_for_test(notice.at)
            });
        }
        Ok(None)
    }

    async fn scale_changes_due(
        &self,
        after: Option<DueRemoval>,
        limit: i64,
    ) -> Result<Vec<DueRemoval>, RepositoryError> {
        let mut due: Vec<DueRemoval> = self
            .tickets()
            .iter()
            .filter(|ticket| !ticket.is_removed())
            .filter_map(|ticket| {
                let change = ticket.pending_scale_change()?;
                let due = change.owes_links()
                    || change.status() == ScaleChangeStatus::Open && !ticket.stock_in_flight();
                due.then(|| DueRemoval {
                    key: TicketKey {
                        company_id: ticket.company_id(),
                        id: ticket.id(),
                        second_weighing_at: ticket.second_weighing_at(),
                    },
                    detected_at: change.detected_at(),
                    episode_id: change.id(),
                })
            })
            .filter(|due| {
                after.is_none_or(|after| {
                    (due.detected_at, due.episode_id) > (after.detected_at, after.episode_id)
                })
            })
            .collect();
        due.sort_by_key(|due| (due.detected_at, due.episode_id));
        Ok(due
            .into_iter()
            .take(usize::try_from(limit).unwrap_or_default())
            .collect())
    }

    async fn find_redos(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Vec<RedoView>, RepositoryError> {
        let mut views = Vec::new();
        for redo in self.redos() {
            if redo.old_ticket_id() != ticket_id && redo.new_ticket_id() != ticket_id {
                continue;
            }
            let (Some(old), Some(new)) = (
                self.ticket(redo.old_ticket_id())
                    .filter(|ticket| ticket.company_id() == company_id),
                self.ticket(redo.new_ticket_id())
                    .filter(|ticket| ticket.company_id() == company_id),
            ) else {
                continue;
            };
            let other = if redo.old_ticket_id() == ticket_id {
                &new
            } else {
                &old
            };
            let other_removed_at = (redo.new_ticket_id() == ticket_id)
                .then(|| {
                    old.latest_scale_removal().map(|removal| {
                        removal
                            .removed_at_scale_at()
                            .unwrap_or(removal.detected_at())
                    })
                })
                .flatten();
            views.push(RedoView {
                ticket_id,
                other_scale_code: other.scale_code().to_string(),
                difference_grams: new.final_weight_grams() - old.final_weight_grams(),
                other_removed_at,
                redo,
            });
        }
        views.sort_by_key(|view| (view.redo.suggested_at(), view.redo.id()));
        Ok(views)
    }

    async fn find_open_redos(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<RedoView>, RepositoryError> {
        let mut views = Vec::new();
        for ticket_id in ticket_ids {
            views.extend(
                TicketRepository::find_redos(self, company_id, *ticket_id)
                    .await?
                    .into_iter()
                    .filter(|view| view.redo.is_open()),
            );
        }
        Ok(views)
    }

    async fn find_redo(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ScaleRedo>, RepositoryError> {
        Ok(self.redos().into_iter().find(|redo| {
            redo.id() == id
                && self
                    .ticket(redo.old_ticket_id())
                    .is_some_and(|ticket| ticket.company_id() == company_id)
        }))
    }

    async fn redo_candidates(
        &self,
        old: &Ticket,
        around: DateTime<Utc>,
    ) -> Result<Vec<RedoCandidate>, RepositoryError> {
        let mut candidates: Vec<(DateTime<Utc>, RedoCandidate)> = self
            .tickets()
            .into_iter()
            .filter(|new| {
                !new.is_removed() && !new.held_by_scale_removal() && self.may_redo(old, new, around)
            })
            .map(|new| {
                let matched_on = [
                    (new.scale_code() == old.scale_code(), RedoMatch::ScaleCode),
                    (
                        new.tractor_plate().is_some() && new.tractor_plate() == old.tractor_plate(),
                        RedoMatch::TractorPlate,
                    ),
                    (
                        (new.first_weighing_at() - old.first_weighing_at())
                            .num_seconds()
                            .abs()
                            <= 24 * 3600,
                        RedoMatch::FirstWeighingAt,
                    ),
                ]
                .into_iter()
                .filter_map(|(matched, reason)| matched.then_some(reason))
                .collect();
                (
                    new.created_at(),
                    RedoCandidate {
                        ticket_id: new.id(),
                        scale_code: new.scale_code().to_string(),
                        final_weight_grams: new.final_weight_grams(),
                        matched_on,
                    },
                )
            })
            .collect();
        candidates.sort_by_key(|(at, candidate)| (*at, candidate.ticket_id));
        Ok(candidates
            .into_iter()
            .map(|(_, candidate)| candidate)
            .collect())
    }

    async fn redos_due(
        &self,
        since: DateTime<Utc>,
        after: Option<DueRemoval>,
        limit: i64,
    ) -> Result<Vec<DueRemoval>, RepositoryError> {
        let redos = self.redos();
        let mut due: Vec<DueRemoval> = self
            .tickets()
            .into_iter()
            .filter(|ticket| !ticket.is_removed())
            .filter(|ticket| {
                !redos
                    .iter()
                    .any(|redo| redo.old_ticket_id() == ticket.id() && redo.is_open())
            })
            .filter_map(|ticket| {
                let removal = ticket.pending_scale_removal()?;
                (removal.detected_at() >= since).then(|| DueRemoval {
                    key: TicketKey {
                        company_id: ticket.company_id(),
                        id: ticket.id(),
                        second_weighing_at: ticket.second_weighing_at(),
                    },
                    detected_at: removal.detected_at(),
                    episode_id: removal.id(),
                })
            })
            .filter(|due| {
                after.is_none_or(|after| {
                    (due.detected_at, due.episode_id) > (after.detected_at, after.episode_id)
                })
            })
            .collect();
        due.sort_by_key(|due| (due.detected_at, due.episode_id));
        Ok(due
            .into_iter()
            .take(usize::try_from(limit).unwrap_or_default())
            .collect())
    }

    async fn save_redos(
        &self,
        company_id: Uuid,
        ticket: Option<(&Ticket, &ScaleRemoval)>,
        redos: &[RedoWrite],
        records: &[Recorded],
    ) -> Result<Option<Ticket>, RepositoryError> {
        let conflict = || RepositoryError::Conflict("weighing.ticket_scale_redos".to_string());
        let mut stored = self.redos();
        for write in redos {
            let redo = &write.redo;
            let in_company = |id: Uuid| {
                self.ticket(id)
                    .is_some_and(|ticket| ticket.company_id() == company_id)
            };
            if !in_company(redo.old_ticket_id()) || !in_company(redo.new_ticket_id()) {
                return Err(conflict());
            }
            match write.read_as {
                Some(read_as) => {
                    let current = stored
                        .iter_mut()
                        .find(|current| current.id() == redo.id())
                        .filter(|current| current.status() == read_as)
                        .ok_or_else(conflict)?;
                    *current = redo.clone();
                }
                None => stored.push(redo.clone()),
            }
            let open = |pick: fn(&ScaleRedo) -> Uuid| {
                let mut ids: Vec<Uuid> = stored
                    .iter()
                    .filter(|redo| redo.status() != RedoStatus::Rejected)
                    .map(pick)
                    .collect();
                let all = ids.len();
                ids.sort();
                ids.dedup();
                ids.len() == all
            };
            if !open(ScaleRedo::old_ticket_id) || !open(ScaleRedo::new_ticket_id) {
                return Err(RepositoryError::Conflict(
                    "ticket_scale_redos_new_key".to_string(),
                ));
            }
        }
        if let Some((ticket, removal)) = ticket {
            TicketRepository::save_scale_removal(self, ticket, removal, &[]).await?;
        }
        *self.redos.lock().unwrap() = stored;
        for recorded in records {
            self.record(&recorded.action, &recorded.events);
        }
        Ok(None)
    }

    async fn answer(
        &self,
        inbox: &InboxEntry,
        change: Option<StockAnswer<'_>>,
    ) -> Result<bool, RepositoryError> {
        if !self.first_entry(inbox) {
            return Ok(false);
        }
        if let Some(change) = change {
            if let Err(error) = self.store_ticket(change.ticket) {
                self.forget_entry(inbox);
                return Err(error);
            }
            self.record(change.action, &[]);
            for recorded in change.extra {
                self.record(&recorded.action, &recorded.events);
            }
            if let Some(removal) = change.scale_removal {
                self.record(removal.action, removal.events);
            }
        }
        Ok(true)
    }

    async fn answer_reposts(
        &self,
        inbox: &InboxEntry,
        reposts: &[Admission],
    ) -> Result<bool, RepositoryError> {
        if !self.first_entry(inbox) {
            return Ok(false);
        }
        for repost in reposts {
            if let Err(error) = self.store_ticket(&repost.ticket) {
                self.forget_entry(inbox);
                return Err(error);
            }
        }
        for repost in reposts {
            self.record(&repost.action, &repost.events);
        }
        Ok(true)
    }

    async fn awaiting_complete(
        &self,
        after: Option<TicketKey>,
        limit: i64,
    ) -> Result<Vec<TicketKey>, RepositoryError> {
        let mut keys: Vec<TicketKey> = self
            .tickets()
            .iter()
            .filter(|ticket| {
                !ticket.is_removed()
                    && !ticket.held_by_scale_removal()
                    && ticket.stock().status() == StockStatus::AwaitingLinks
                    && self.links_complete(ticket)
            })
            .map(|ticket| TicketKey {
                company_id: ticket.company_id(),
                id: ticket.id(),
                second_weighing_at: ticket.second_weighing_at(),
            })
            .filter(|key| {
                after.is_none_or(|after| {
                    (key.second_weighing_at, key.id) > (after.second_weighing_at, after.id)
                })
            })
            .collect();
        keys.sort_by_key(|key| (key.second_weighing_at, key.id));
        keys.truncate(usize::try_from(limit).unwrap());
        Ok(keys)
    }

    async fn repost_due(&self, limit: i64) -> Result<Vec<TicketKey>, RepositoryError> {
        let mut keys: Vec<TicketKey> = self
            .tickets()
            .iter()
            .filter(|ticket| ticket.stock().repost_due() && !ticket.held_by_scale_removal())
            .map(|ticket| TicketKey {
                company_id: ticket.company_id(),
                id: ticket.id(),
                second_weighing_at: ticket.second_weighing_at(),
            })
            .collect();
        keys.sort_by_key(|key| (key.second_weighing_at, key.id));
        keys.truncate(usize::try_from(limit).unwrap());
        Ok(keys)
    }

    async fn clear_repost_due(&self, company_id: Uuid, id: Uuid) -> Result<(), RepositoryError> {
        if self
            .tickets()
            .iter()
            .any(|ticket| ticket.id() == id && ticket.company_id() == company_id)
        {
            self.update_ticket(id, Ticket::drop_repost_due);
        }
        Ok(())
    }

    async fn months_awaited(&self) -> Result<Vec<(Uuid, NaiveDate)>, RepositoryError> {
        let months: BTreeSet<_> = self
            .free_to_enter()
            .iter()
            .map(|key| (key.company_id, month_of(key.second_weighing_at)))
            .collect();
        Ok(months.into_iter().collect())
    }

    async fn awaiting_months(
        &self,
        months: &[(Uuid, NaiveDate)],
        after: Option<&TicketKey>,
        limit: i64,
    ) -> Result<Vec<TicketKey>, RepositoryError> {
        let mut keys = self.free_to_enter();
        keys.retain(|key| months.contains(&(key.company_id, month_of(key.second_weighing_at))));
        if let Some(after) = after {
            keys.retain(|key| {
                (key.second_weighing_at, key.id) > (after.second_weighing_at, after.id)
            });
        }
        keys.sort_by_key(|key| (key.second_weighing_at, key.id));
        keys.truncate(usize::try_from(limit).unwrap());
        Ok(keys)
    }

    async fn old_ones_in_review(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<(Uuid, String)>, RepositoryError> {
        Ok(self
            .tickets()
            .iter()
            .filter(|ticket| {
                ticket.company_id() == company_id
                    && ids.contains(&ticket.id())
                    && !ticket.is_removed()
                    && (ticket.awaits_open_month() || ticket.stock().do_not_post())
            })
            .filter_map(|ticket| {
                let old = self.old_one_in_review(ticket.id())?;
                Some((ticket.id(), old.scale_code().to_string()))
            })
            .collect())
    }

    async fn awaiting_alerts(
        &self,
        arrived_before: DateTime<Utc>,
    ) -> Result<Vec<AwaitingScale>, RepositoryError> {
        let mut groups: BTreeMap<(Uuid, Uuid), Vec<Uuid>> = BTreeMap::new();
        for ticket in self.tickets() {
            if ticket.is_removed()
                || ticket.held_by_scale_removal()
                || ticket.stock().status() != StockStatus::AwaitingLinks
                || ticket.created_at() > arrived_before
                || ticket
                    .stock()
                    .alerted_at()
                    .is_some_and(|alerted_at| alerted_at > arrived_before)
            {
                continue;
            }
            groups
                .entry((ticket.company_id(), ticket.scale_id()))
                .or_default()
                .push(ticket.id());
        }
        Ok(groups
            .into_iter()
            .filter_map(|((company_id, scale_id), mut ticket_ids)| {
                let scale = self.scale(scale_id)?;
                ticket_ids.sort();
                Some(AwaitingScale {
                    company_id,
                    scale_id,
                    scale_name: scale.name().to_string(),
                    responsible_user_id: scale.responsible_user_id(),
                    ticket_ids,
                })
            })
            .collect())
    }

    async fn begin_alert_dispatch(
        &self,
        now: DateTime<Utc>,
        tried_scales: &mut Vec<Uuid>,
    ) -> Result<Option<Box<dyn AlertBatch>>, RepositoryError> {
        let rows: Vec<FakeAlert> = self
            .alerts
            .lock()
            .unwrap()
            .iter()
            .filter(|row| {
                row.status == AlertStatus::Held
                    && row.due_at <= Some(now)
                    && !tried_scales.contains(&row.scale_id)
            })
            .cloned()
            .collect();
        let Some(scale_id) = rows
            .iter()
            .min_by_key(|row| row.due_at)
            .map(|row| row.scale_id)
        else {
            return Ok(None);
        };
        tried_scales.push(scale_id);
        let Some(scale) = self.scale(scale_id) else {
            return Ok(None);
        };
        let mut alerts: Vec<DueAlert> = rows
            .iter()
            .filter(|row| row.scale_id == scale_id)
            .filter_map(|row| Some(self.due_alert(&self.ticket(row.ticket_id)?, row)))
            .collect();
        alerts.sort_by_key(|alert| (alert.second_weighing_at, alert.ticket_id));
        Ok(Some(Box::new(FakeBatch {
            scale: DueScale {
                company_id: scale.company_id(),
                scale_id,
                scale_name: scale.name().to_string(),
                responsible_user_id: scale.responsible_user_id(),
                alerts,
                last_catch_up_summary_at: self
                    .alerts
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|row| {
                        row.scale_id == scale_id
                            && row.reason == AlertReason::CatchUp
                            && row.status == AlertStatus::Sent
                            && row
                                .settled_at
                                .is_some_and(|at| at > catch_up_summary_gap_start(now))
                    })
                    .filter_map(|row| row.settled_at)
                    .max(),
            },
            alerts: self.alerts.clone(),
            actions: self.actions.clone(),
            events: self.events.clone(),
        })))
    }

    async fn mark_alerted(
        &self,
        ticket_ids: &[Uuid],
        at: DateTime<Utc>,
        action: &ActionPerformed,
        event: &EventEnvelope,
    ) -> Result<(), RepositoryError> {
        for ticket in self.tickets.lock().unwrap().iter_mut() {
            if ticket_ids.contains(&ticket.id())
                && ticket.stock().status() == StockStatus::AwaitingLinks
            {
                ticket.mark_alerted(at);
                *ticket = ticket.with_next_version();
            }
        }
        self.record(action, std::slice::from_ref(event));
        Ok(())
    }
}
