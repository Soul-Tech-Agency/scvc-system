pub mod alert_awaiting;
pub mod apply_stock_result;
pub mod approve_single_discount;
pub mod awaiting_alert;
pub mod check_duplicates;
pub mod check_weight;
pub mod covering_exits;
pub mod decide_manual;
pub mod decide_scale_change;
pub mod dispatch_awaiting_alerts;
#[cfg(test)]
mod do_not_post_tests;
pub mod get;
pub mod keep_scale_removal;
pub mod linked_undo;
pub mod links;
pub mod list;
pub mod list_refused;
pub mod mark_do_not_post;
#[cfg(test)]
mod mark_do_not_post_tests;
#[cfg(test)]
mod note_supplies_tests;
pub mod purge;
pub mod redo;
pub mod register;
pub mod register_manual;
pub mod remove;
pub mod report_presence;
pub mod repost;
pub mod repost_due;
pub mod repost_surplus;
pub mod request_stock;
pub mod resolve_scale_changes;
pub mod resolve_scale_removals;
pub mod revert;
pub mod revert_scale_removal;
#[cfg(test)]
mod scale_change_tests;
pub mod scale_review_summary;
pub mod set_scale_removal_reason;
pub mod summarize_auto_reversals;
pub mod undo_do_not_post;
pub mod update;
pub mod without_harvest;

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use serde_json::{Value, json};
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, TicketStockRequested, TicketStockReversalRequested,
};
use shared_kernel::text::harvest_text;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{
    Actor, Detailed, DetailedStatus, DomainError, PathMessage, PeriodScope, UseCaseError,
};
use uuid::Uuid;

use super::{rule, unique};
use crate::application::ports::closed_harvests::ClosedHarvests;
use crate::application::ports::closed_months::ClosedMonths;
use crate::application::ports::harvest_catalog::{HarvestCatalog, MovedStock};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::product_catalog::{CatalogProduct, ProductCatalog};
use crate::application::repositories::traits::discount_alias_repository::DiscountAliasRepository;
use crate::application::repositories::traits::participant_alias_repository::ParticipantAliasRepository;
use crate::application::repositories::traits::product_alias_repository::ProductAliasRepository;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::repositories::traits::ticket_repository::{
    CoveringExit, DueRemoval, HeldTicket, PossibleDuplicate, Recorded, RedoView, TicketAliases,
    TicketRepository,
};
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::entities::product_alias::ProductAlias;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::scale_change::ScaleChange;
use crate::enterprise::entities::scale_removal::ScaleRemoval;
use crate::enterprise::entities::ticket::{
    Discount, NOTE_HAS_PURCHASE, RemovalChange, StockRequest, Ticket, TicketLinks,
};
use crate::enterprise::entities::ticket_change::FieldValue;
use crate::enterprise::value_objects::deletion_reason::DeletionReason;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::do_not_post::CoveringExitKind;
use crate::enterprise::value_objects::manual_discount::ManualDiscount;
use crate::enterprise::value_objects::manual_ticket::{
    ManualApproval, ManualTicketData, SourceDocument,
};
use crate::enterprise::value_objects::participant_link::ParticipantLink;
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::residue::{ResidueAnswer, skipped_code};
use crate::enterprise::value_objects::ticket_link::{LinkAmounts, TicketLink};
use crate::enterprise::value_objects::weights::kilograms;
use shared_kernel::events::{ScaleReviewKind, TicketScaleRemovalToReview};

/// Off until `inventory` posts the grain and its residue together and reverses both: while it is
/// off no ticket says how much impurity it had.
pub const RESIDUE_ACTIVE: bool = false;

#[derive(Clone)]
pub struct AliasReaders {
    pub products: Arc<dyn ProductAliasRepository>,
    pub participants: Arc<dyn ParticipantAliasRepository>,
    pub discounts: Arc<dyn DiscountAliasRepository>,
    pub closed_months: Arc<dyn ClosedMonths>,
}

/// The last ticket a job tried in a list it goes through, `None` to start from the oldest. It lives
/// as long as the job and moves before each ticket, so a run goes on from it however the one before
/// ended.
#[derive(Debug, Default)]
pub struct LastTried(Mutex<Option<DueRemoval>>);

impl LastTried {
    pub fn get(&self) -> Option<DueRemoval> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set(&self, last: Option<DueRemoval>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = last;
    }
}

/// The first day of the month in Brasília, which the financeiro closes.
pub fn month_of(at: DateTime<Utc>) -> NaiveDate {
    let on = at
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    on - Days::new(u64::from(on.day0()))
}

/// Refuses to post a ticket that may redo one deleted at the scale, still in the stock and not
/// reviewed: the same load would count twice.
pub async fn ensure_old_one_reviewed(
    tickets: &dyn TicketRepository,
    ticket: &Ticket,
) -> Result<(), UseCaseError> {
    match tickets
        .old_ones_in_review(ticket.company_id(), &[ticket.id()])
        .await?
        .first()
    {
        Some(HeldTicket { old_code, .. }) => Err(rule(
            "old_ticket_in_review",
            &format!(
                "Este ticket pode ser o refeito do ticket {old_code}, excluído na balança e ainda no estoque. Revise o ticket {old_code} em “Para revisar”, na aba “Exclusões”, antes de relançar, para a carga não contar duas vezes."
            ),
        )),
        None => Ok(()),
    }
}

pub fn month_closed(month: NaiveDate) -> UseCaseError {
    UseCaseError::PeriodClosed {
        message: format!(
            "O mês {} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.",
            month.format("%m/%Y")
        ),
        scope: PeriodScope::Month,
        month,
        account_id: None,
    }
}

#[derive(Clone)]
pub struct TicketSources {
    pub scales: Arc<dyn ScaleRepository>,
    pub aliases: AliasReaders,
    pub partners: Arc<dyn PartnerDirectory>,
    pub products: Arc<dyn ProductCatalog>,
    pub harvests: Arc<dyn HarvestCatalog>,
    pub memberships: Arc<dyn MembershipDirectory>,
    pub closed_harvests: Arc<dyn ClosedHarvests>,
}

impl TicketSources {
    /// The products of the company's codes that usually come with discounts.
    pub async fn discounted_products(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        let linked = self.aliases.products.linked_product_ids(company_id).await?;
        Ok(self
            .products
            .find(company_id, &linked)
            .await?
            .into_iter()
            .filter(CatalogProduct::expects_discounts)
            .map(|product| product.id)
            .collect())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketAliasMap {
    products: HashMap<Uuid, ProductAlias>,
    participants: HashMap<Uuid, ParticipantAlias>,
    discounts: HashMap<Uuid, DiscountAlias>,
    closed_months: BTreeSet<NaiveDate>,
}

impl TicketAliasMap {
    pub fn from_aliases(aliases: &TicketAliases) -> Self {
        Self {
            products: aliases
                .product
                .iter()
                .map(|alias| (alias.id(), alias.clone()))
                .collect(),
            participants: aliases
                .participants
                .iter()
                .map(|alias| (alias.id(), alias.clone()))
                .collect(),
            discounts: aliases
                .discounts
                .iter()
                .map(|alias| (alias.id(), alias.clone()))
                .collect(),
            closed_months: BTreeSet::new(),
        }
    }

    pub async fn load(
        readers: &AliasReaders,
        company_id: Uuid,
        tickets: &[&Ticket],
    ) -> Result<Self, UseCaseError> {
        let history: Vec<&FieldValue> = tickets
            .iter()
            .flat_map(|ticket| change_alias_ids(ticket))
            .collect();
        let products = unique(
            tickets
                .iter()
                .filter_map(|ticket| ticket.product().map(|product| product.alias_id()))
                .chain(history.iter().filter_map(|value| match value {
                    FieldValue::Product(Some(product)) => Some(product.alias_id()),
                    _ => None,
                })),
        );
        let participants = unique(
            tickets
                .iter()
                .flat_map(|ticket| {
                    ticket
                        .participants()
                        .iter()
                        .map(|participant| participant.alias_id())
                })
                .chain(history.iter().filter_map(|value| match value {
                    FieldValue::Participant(Some(participant)) => Some(participant.alias_id()),
                    _ => None,
                })),
        );
        let discounts = unique(
            tickets
                .iter()
                .flat_map(|ticket| {
                    ticket
                        .discounts()
                        .iter()
                        .map(|discount| discount.alias_id())
                })
                .chain(history.iter().flat_map(|value| {
                    match value {
                        FieldValue::Discounts(discounts) => discounts
                            .iter()
                            .map(|discount| discount.alias_id())
                            .collect(),
                        _ => Vec::new(),
                    }
                })),
        );
        let mut map = Self::default();
        if !products.is_empty() {
            map.products = readers
                .products
                .find_many(company_id, &products)
                .await?
                .into_iter()
                .map(|alias| (alias.id(), alias))
                .collect();
        }
        if !participants.is_empty() {
            map.participants = readers
                .participants
                .find_many(company_id, &participants)
                .await?
                .into_iter()
                .map(|alias| (alias.id(), alias))
                .collect();
        }
        if !discounts.is_empty() {
            map.discounts = readers
                .discounts
                .find_many(company_id, &discounts)
                .await?
                .into_iter()
                .map(|alias| (alias.id(), alias))
                .collect();
        }
        let months: BTreeSet<NaiveDate> = tickets
            .iter()
            .flat_map(|ticket| {
                let changed = ticket
                    .pending_scale_change()
                    .and_then(ScaleChange::weighing);
                std::iter::once(ticket.second_weighing_at()).chain(changed)
            })
            .map(month_of)
            .collect();
        if !months.is_empty() {
            let months: Vec<NaiveDate> = months.into_iter().collect();
            map.closed_months = readers.closed_months.closed(company_id, &months).await?;
        }
        Ok(map)
    }

    /// The ticket's month, when it is closed in the financeiro.
    pub fn closed_month(&self, ticket: &Ticket) -> Option<NaiveDate> {
        self.closed(ticket.second_weighing_at())
    }

    /// The closed month that keeps `change` from undoing the ticket's movement: that of the
    /// movement, or the one the change moves it to.
    pub fn closed_for_change(&self, ticket: &Ticket, change: &ScaleChange) -> Option<NaiveDate> {
        if !ticket.stock().status().holds_movement() {
            return None;
        }
        self.closed_month(ticket)
            .or_else(|| change.weighing().and_then(|at| self.closed(at)))
    }

    fn closed(&self, at: DateTime<Utc>) -> Option<NaiveDate> {
        Some(month_of(at)).filter(|month| self.closed_months.contains(month))
    }

    pub fn product(&self, id: Uuid) -> Option<&ProductAlias> {
        self.products.get(&id)
    }

    pub fn participant(&self, id: Uuid) -> Option<&ParticipantAlias> {
        self.participants.get(&id)
    }

    pub fn discount(&self, id: Uuid) -> Option<&DiscountAlias> {
        self.discounts.get(&id)
    }

    fn participant_of(
        &self,
        ticket: &Ticket,
        partner_type: PartnerType,
    ) -> Option<&ParticipantAlias> {
        ticket
            .participant(partner_type)
            .and_then(|participant| self.participant(participant.alias_id()))
    }

    pub fn links(&self, ticket: &Ticket) -> TicketLinks {
        TicketLinks {
            product_id: ticket
                .product()
                .and_then(|product| self.product(product.alias_id()))
                .and_then(ProductAlias::product_id),
            producer: self
                .participant_of(ticket, PartnerType::Producer)
                .map_or(ParticipantLink::Unlinked, ParticipantAlias::link),
            customer_id: self
                .participant_of(ticket, PartnerType::Customer)
                .and_then(ParticipantAlias::partner_id),
            no_stock: ticket
                .product()
                .and_then(|product| self.product(product.alias_id()))
                .is_some_and(ProductAlias::no_stock),
            impurity_grams: self.impurity_grams(ticket, RESIDUE_ACTIVE),
        }
    }

    /// The impurity discounted from a load that came in, which becomes the company's residue.
    fn impurity_grams(&self, ticket: &Ticket, active: bool) -> Option<i64> {
        if !active || ticket.direction() != Direction::Inbound {
            return None;
        }
        let grams: i64 = ticket
            .discounts()
            .iter()
            .filter(|discount| {
                self.discount(discount.alias_id())
                    .is_some_and(DiscountAlias::impurity)
            })
            .map(Discount::weight_grams)
            .sum();
        (grams > 0).then_some(grams)
    }

    pub fn partner_ids(&self, ticket: &Ticket) -> Vec<Uuid> {
        unique(
            ticket
                .participants()
                .iter()
                .filter_map(|participant| self.participant(participant.alias_id()))
                .filter_map(ParticipantAlias::partner_id),
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketLabels {
    aliases: TicketAliasMap,
    scales: HashMap<Uuid, Scale>,
    products: HashMap<Uuid, CatalogProduct>,
    partners: HashMap<Uuid, String>,
    harvests: HashMap<Uuid, String>,
    users: HashMap<Uuid, String>,
    exits: HashMap<Uuid, CoveringExit>,
    moved: HashMap<Uuid, MovedStock>,
}

impl TicketLabels {
    pub async fn load(
        sources: &TicketSources,
        company_id: Uuid,
        tickets: &[&Ticket],
    ) -> Result<Self, UseCaseError> {
        if tickets.is_empty() {
            return Ok(Self::default());
        }
        let aliases = TicketAliasMap::load(&sources.aliases, company_id, tickets).await?;
        let scale_ids = unique(tickets.iter().map(|ticket| ticket.scale_id()));
        let scales: HashMap<Uuid, Scale> = sources
            .scales
            .find_many(company_id, &scale_ids)
            .await?
            .into_iter()
            .map(|scale| (scale.id(), scale))
            .collect();
        let negative_ids = unique(
            tickets
                .iter()
                .map(|ticket| ticket.stock())
                .filter(|stock| stock.negative_balance().is_some())
                .filter_map(|stock| stock.movement_id()),
        );
        let moved = if negative_ids.is_empty() {
            HashMap::new()
        } else {
            sources.harvests.moved(company_id, &negative_ids).await?
        };
        let product_ids = unique(
            aliases
                .products
                .values()
                .filter_map(ProductAlias::product_id)
                .chain(
                    tickets
                        .iter()
                        .filter_map(|ticket| ticket.stock().residue())
                        .map(|residue| residue.product_id()),
                )
                .chain(moved.values().map(|moved| moved.product_id)),
        );
        let partner_ids = unique(
            aliases
                .participants
                .values()
                .filter_map(ParticipantAlias::partner_id)
                .chain(moved.values().filter_map(|moved| moved.owner_id)),
        );
        let harvest_ids = unique(
            tickets
                .iter()
                .flat_map(|ticket| {
                    [
                        ticket.stock().harvest_id(),
                        ticket
                            .stock()
                            .negative_balance()
                            .and_then(|balance| balance.harvest_id()),
                    ]
                })
                .flatten(),
        );
        let user_ids = unique(
            tickets
                .iter()
                .flat_map(|ticket| {
                    ticket
                        .corrections()
                        .iter()
                        .filter_map(|correction| correction.user_id())
                })
                .chain(tickets.iter().flat_map(|ticket| {
                    ticket.scale_removals().iter().flat_map(|removal| {
                        [
                            removal.resolved_by_user_id(),
                            removal.reason_set_by_user_id(),
                        ]
                        .into_iter()
                        .flatten()
                        .chain(
                            removal
                                .events()
                                .iter()
                                .filter_map(|event| event.actor().user_id),
                        )
                    })
                }))
                .chain(tickets.iter().flat_map(|ticket| {
                    ticket
                        .scale_changes()
                        .iter()
                        .filter_map(ScaleChange::resolved_by_user_id)
                }))
                .chain(scales.values().map(Scale::responsible_user_id))
                .chain(
                    tickets
                        .iter()
                        .filter_map(|ticket| ticket.manual())
                        .flat_map(|manual| {
                            let decision = manual.approval.decision();
                            [manual.created_by_user_id]
                                .into_iter()
                                .chain(decision.map(|decision| decision.user_id))
                        }),
                )
                .chain(
                    tickets
                        .iter()
                        .filter_map(|ticket| ticket.stock().mark())
                        .map(|mark| mark.user_id),
                )
                .chain(
                    tickets
                        .iter()
                        .filter_map(|ticket| ticket.removed_by_user_id()),
                )
                .chain(
                    tickets
                        .iter()
                        .filter_map(|ticket| ticket.weight_check())
                        .map(|check| check.user_id),
                )
                .chain(
                    tickets
                        .iter()
                        .filter_map(|ticket| ticket.single_discount_approval())
                        .map(|approval| approval.user_id),
                ),
        );

        let mut labels = Self {
            aliases,
            scales,
            moved,
            ..Self::default()
        };
        if !product_ids.is_empty() {
            labels.products = sources
                .products
                .find(company_id, &product_ids)
                .await?
                .into_iter()
                .map(|product| (product.id, product))
                .collect();
        }
        if !partner_ids.is_empty() {
            labels.partners = sources.partners.names(company_id, &partner_ids).await?;
        }
        if !harvest_ids.is_empty() {
            labels.harvests = sources.harvests.names(company_id, &harvest_ids).await?;
        }
        if !user_ids.is_empty() {
            labels.users = sources.memberships.names(company_id, &user_ids).await?;
        }
        Ok(labels)
    }

    /// The codes and what each is linked to, with no name of the registry, a scale or a person.
    pub fn without_names(&self) -> Self {
        Self {
            aliases: self.aliases.clone(),
            ..Self::default()
        }
    }

    pub async fn load_redo_users(
        &mut self,
        sources: &TicketSources,
        company_id: Uuid,
        redos: &[RedoView],
    ) -> Result<(), UseCaseError> {
        let ids: Vec<Uuid> = unique(
            redos
                .iter()
                .filter_map(|view| view.redo.resolved_by_user_id())
                .filter(|id| !self.users.contains_key(id)),
        );
        if !ids.is_empty() {
            self.users
                .extend(sources.memberships.names(company_id, &ids).await?);
        }
        Ok(())
    }

    /// The exits that cover the marked ones of `tickets`, with their buyers' names,
    /// in one read for all.
    pub async fn load_exits(
        &mut self,
        sources: &TicketSources,
        repository: &dyn TicketRepository,
        company_id: Uuid,
        tickets: &[&Ticket],
    ) -> Result<(), UseCaseError> {
        let ids = unique(
            tickets
                .iter()
                .filter_map(|ticket| ticket.stock().mark())
                .map(|mark| mark.covered_by_id),
        );
        if ids.is_empty() {
            return Ok(());
        }
        let exits = repository.exits_by_ids(company_id, &ids).await?;
        let partner_ids: Vec<Uuid> = unique(
            exits
                .iter()
                .filter_map(|exit| exit.partner_id)
                .filter(|id| !self.partners.contains_key(id)),
        );
        if !partner_ids.is_empty() {
            self.partners
                .extend(sources.partners.names(company_id, &partner_ids).await?);
        }
        self.exits = exits.into_iter().map(|exit| (exit.id, exit)).collect();
        Ok(())
    }

    pub fn exit(&self, id: Uuid) -> Option<&CoveringExit> {
        self.exits.get(&id)
    }

    /// Whose balance the posting left below zero, and of which product: the ticket's codes may be
    /// linked to others since.
    pub fn negative_balance_of(&self, ticket: &Ticket) -> Option<MovedStock> {
        let movement_id = ticket.stock().movement_id()?;
        self.moved.get(&movement_id).copied()
    }

    pub fn aliases(&self) -> &TicketAliasMap {
        &self.aliases
    }

    pub fn scale(&self, id: Uuid) -> Option<&Scale> {
        self.scales.get(&id)
    }

    pub fn product(&self, id: Uuid) -> Option<&CatalogProduct> {
        self.products.get(&id)
    }

    fn linked_product(&self, ticket: &Ticket) -> Option<&CatalogProduct> {
        ticket
            .product()
            .and_then(|product| self.aliases.product(product.alias_id()))
            .and_then(ProductAlias::product_id)
            .and_then(|id| self.product(id))
    }

    /// The ticket's product usually comes with discounts, so none is checked by a person.
    pub fn expects_discounts(&self, ticket: &Ticket) -> bool {
        self.linked_product(ticket)
            .is_some_and(CatalogProduct::expects_discounts)
    }

    pub fn is_grain(&self, ticket: &Ticket) -> bool {
        self.linked_product(ticket)
            .is_some_and(CatalogProduct::is_grain)
    }

    pub fn product_name(&self, id: Uuid) -> Option<&str> {
        self.product(id).map(|product| product.name.as_str())
    }

    pub fn partner_name(&self, id: Uuid) -> Option<&str> {
        self.partners.get(&id).map(String::as_str)
    }

    pub fn harvest_name(&self, id: Uuid) -> Option<&str> {
        self.harvests.get(&id).map(String::as_str)
    }

    pub fn user_name(&self, id: Uuid) -> Option<&str> {
        self.users.get(&id).map(String::as_str)
    }
}

/// The discounts of a manual ticket, each on the alias of its kind.
pub fn manual_ticket_discounts(
    discounts: &[ManualDiscount],
    aliases: &TicketAliases,
) -> Result<Vec<Discount>, DomainError> {
    discounts
        .iter()
        .map(|discount| {
            let alias =
                aliases
                    .discount(discount.kind.code())
                    .ok_or_else(|| DomainError::Invalid {
                        field: "manual_discounts",
                        message: "Tipo de desconto não encontrado.".to_string(),
                    })?;
            Discount::new(
                Some(discount.kind.label()),
                alias.id(),
                None,
                Some(discount.percentage),
                discount.weight,
            )
        })
        .collect()
}

pub fn manual_json(manual: &ManualTicketData) -> Value {
    let mut value = json!({
        "number": manual.number,
        "reason": manual.reason.code(),
        "reason_text": manual.reason.text(),
        "source_document": manual.source_document.as_ref().map(SourceDocument::text),
        "created_by_user_id": manual.created_by_user_id,
        "via_assistant": manual.via_assistant,
    });
    if manual.approval.is_required() {
        value["approval"] = approval_json(&manual.approval);
    }
    value
}

pub fn approval_json(approval: &ManualApproval) -> Value {
    let decision = approval.decision();
    json!({
        "status": approval.as_str(),
        "decided_at": decision.map(|decision| decision.at),
        "decided_by_user_id": decision.map(|decision| decision.user_id),
        "reason": approval.refusal_reason(),
    })
}

pub fn ticket_json(ticket: &Ticket) -> Value {
    let mut value = scale_ticket_json(ticket);
    if let Some(manual) = ticket.manual() {
        value["origin"] = json!(ticket.origin().as_str());
        value["manual"] = manual_json(manual);
    }
    value
}

fn scale_ticket_json(ticket: &Ticket) -> Value {
    let stock = ticket.stock();
    json!({
        "id": ticket.id(),
        "company_id": ticket.company_id(),
        "scale_id": ticket.scale_id(),
        "external_id": ticket.external_id(),
        "scale_code": ticket.scale_code(),
        "direction": ticket.direction().as_str(),
        "tare_weight_kg": ticket.tare_weight_kg(),
        "gross_weight_kg": ticket.gross_weight_kg(),
        "net_weight_kg": ticket.net_weight_kg(),
        "final_weight_kg": ticket.final_weight_kg().to_string(),
        "first_weighing_at": ticket.first_weighing_at(),
        "second_weighing_at": ticket.second_weighing_at(),
        "tractor_plate": ticket.tractor_plate().map(Plate::as_str),
        "trailer_plates": ticket.trailer_plates().iter().map(Plate::as_str).collect::<Vec<_>>(),
        "product": ticket.product().map(|product| json!({
            "name": product.name(),
            "alias_id": product.alias_id(),
        })),
        "participants": ticket.participants().iter().map(|participant| json!({
            "partner_type": participant.partner_type().as_str(),
            "name": participant.name(),
            "alias_id": participant.alias_id(),
        })).collect::<Vec<_>>(),
        "discounts": ticket.discounts().iter().map(|discount| json!({
            "name": discount.name(),
            "alias_id": discount.alias_id(),
            "measured_value": discount.measured_value().map(|value| value.to_string()),
            "discount_percentage": discount.discount_percentage().map(|value| value.to_string()),
            "weight_kg": discount.weight_kg().to_string(),
        })).collect::<Vec<_>>(),
        "third_party": ticket.third_party(),
        "corrections": ticket.corrections().iter().map(|correction| json!({
            "corrected_at": correction.corrected_at(),
            "user_id": correction.user_id(),
            "reason": correction.reason(),
            "fields": correction.fields(),
        })).collect::<Vec<_>>(),
        "stock_status": stock.status().as_str(),
        "stock_movement_id": stock.movement_id(),
        "stock_rejection": stock.rejection(),
        "harvest_id": stock.harvest_id(),
        "stock_weight_kg": stock.weight_kg().map(|kg| kg.to_string()),
        "alerted_at": stock.alerted_at(),
        "created_at": ticket.created_at(),
        "deleted_at": ticket.deleted_at(),
    })
}

pub fn scale_removal_json(removal: &ScaleRemoval) -> Value {
    json!({
        "id": removal.id(),
        "status": removal.status().as_str(),
        "origin": removal.origin().as_str(),
        "outcome": removal.outcome().as_str(),
        "reasons": removal.reasons().iter().map(|reason| reason.as_str()).collect::<Vec<_>>(),
        "automatic": removal.automatic(),
        "detected_at": removal.detected_at(),
        "removed_at_scale_at": removal.removed_at_scale_at(),
        "kept_at": removal.kept_at(),
        "kept_by_user_id": removal.kept_by_user_id(),
        "resolved_at": removal.resolved_at(),
        "resolved_by_user_id": removal.resolved_by_user_id(),
        "reversed_at": removal.reversed_at(),
        "returned_at": removal.returned_at(),
        "reason": removal.reason().map(|reason| reason.code().as_str()),
        "reason_note": removal.reason().and_then(DeletionReason::note),
        "reason_set_at": removal.reason_set_at(),
        "reason_set_by_user_id": removal.reason_set_by_user_id(),
        "reposted_at": removal.reposted_at(),
        "links": removal
            .links()
            .iter()
            .map(|link| json!({ "kind": link.kind.as_str(), "record_id": link.record_id }))
            .collect::<Vec<_>>(),
        "created_at": removal.created_at(),
    })
}

pub const SCALE_REMOVAL_PERSONAL_FIELDS: [&str; 1] = ["/reason_note"];
const SCALE_CHANGE_PERSONAL_FIELD: &str = "/decision_reason";

pub fn scale_change_json(change: &ScaleChange) -> Value {
    json!({
        "id": change.id(),
        "status": change.status().as_str(),
        "reasons": change.reasons().iter().map(|reason| reason.as_str()).collect::<Vec<_>>(),
        "automatic": change.automatic(),
        "fields": change.changes().iter().map(|field| field.field.as_str()).collect::<Vec<_>>(),
        "detected_at": change.detected_at(),
        "changed_at_scale_at": change.changed_at_scale_at(),
        "reversal_requested_at": change.reversal_requested_at(),
        "reversed_at": change.reversed_at(),
        "applied_at": change.applied_at(),
        "resolved_at": change.resolved_at(),
        "resolved_by_user_id": change.resolved_by_user_id(),
        "decision_reason": change.decision_reason(),
        "links": change
            .links()
            .iter()
            .map(|link| json!({ "kind": link.kind.as_str(), "record_id": link.record_id }))
            .collect::<Vec<_>>(),
    })
}

pub fn scale_change_action(
    actor: &Actor,
    name: &str,
    ticket: &Ticket,
    before: Option<&ScaleChange>,
    after: &ScaleChange,
    aliases: &TicketAliasMap,
) -> ActionPerformed {
    ActionPerformed::new(actor, name, "ticket", ticket.id())
        .before(before.map_or(Value::Null, scale_change_json))
        .after(scale_change_json(after))
        .personal_fields([SCALE_CHANGE_PERSONAL_FIELD])
        .subject_ids(aliases.partner_ids(ticket))
}

/// Applies the after-values of a change episode just marked `applied` to the
/// ticket and sends it to the stock again with its pinned harvest, in one
/// record: `weighing.ticket.scale_change_applied`, with the ticket before
/// and after and the stock request.
pub fn apply_scale_change(
    actor: &Actor,
    ticket: &mut Ticket,
    change: &ScaleChange,
    aliases: &TicketAliasMap,
) -> Result<Recorded, UseCaseError> {
    let before = ticket.clone();
    let values = change.ticket_changes(|id| {
        aliases
            .participant(id)
            .and_then(|alias| alias.name().map(str::to_string))
    })?;
    ticket.apply_scale_change_values(change, values)?;
    let request = ticket.repost_scale_change(&aliases.links(ticket))?;
    let mut after = ticket_json(ticket);
    after["scale_change"] = scale_change_json(change);
    Ok(Recorded {
        action: ActionPerformed::new(
            actor,
            "weighing.ticket.scale_change_applied",
            "ticket",
            ticket.id(),
        )
        .before(ticket_json(&before))
        .after(after)
        .personal_fields(
            personal_fields(&[&before, ticket])
                .into_iter()
                .chain([format!("/scale_change{SCALE_CHANGE_PERSONAL_FIELD}")]),
        )
        .subject_ids(unique(
            aliases
                .partner_ids(&before)
                .into_iter()
                .chain(aliases.partner_ids(ticket)),
        )),
        events: request
            .map(|request| stock_requested(actor, ticket, request))
            .into_iter()
            .collect(),
    })
}

fn change_alias_ids(ticket: &Ticket) -> Vec<&FieldValue> {
    ticket
        .scale_changes()
        .iter()
        .flat_map(|change| change.changes())
        .chain(
            ticket
                .corrections()
                .iter()
                .flat_map(|correction| correction.changes().unwrap_or_default()),
        )
        .flat_map(|change| [&change.before, &change.after])
        .collect()
}

pub fn review_notice(
    actor: &Actor,
    scale: &Scale,
    ticket: &Ticket,
    kind: ScaleReviewKind,
) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &TicketScaleRemovalToReview {
            company_id: ticket.company_id(),
            scale_id: scale.id(),
            scale_name: scale.name().to_string(),
            responsible_user_id: scale.responsible_user_id(),
            ticket_id: ticket.id(),
            scale_code: ticket.scale_code().to_string(),
            kind,
        },
    )
}

pub fn scale_removal_action(
    actor: &Actor,
    name: &str,
    ticket: &Ticket,
    change: &RemovalChange,
    aliases: &TicketAliasMap,
) -> ActionPerformed {
    ActionPerformed::new(actor, name, "ticket", ticket.id())
        .before(scale_removal_json(&change.before))
        .after(scale_removal_json(&change.after))
        .personal_fields(SCALE_REMOVAL_PERSONAL_FIELDS)
        .subject_ids(aliases.partner_ids(ticket))
}

pub fn chosen_reason(
    reason: Option<&str>,
    note: Option<&str>,
) -> Result<Option<DeletionReason>, UseCaseError> {
    match reason {
        Some(reason) => Ok(Some(DeletionReason::chosen(reason, note)?)),
        None if note.is_some() => Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
            field: "reason",
            message: "Informe o motivo da exclusão.".to_string(),
        })),
        None => Ok(None),
    }
}

pub fn set_chosen_reason(
    actor: &Actor,
    ticket: &mut Ticket,
    reason: Option<DeletionReason>,
    user_id: Uuid,
    at: DateTime<Utc>,
    aliases: &TicketAliasMap,
) -> Result<Option<ActionPerformed>, UseCaseError> {
    let Some(reason) = reason else {
        return Ok(None);
    };
    Ok(ticket
        .set_scale_removal_reason(reason, user_id, at)?
        .map(|change| {
            scale_removal_action(
                actor,
                "weighing.ticket.scale_removal_reason_set",
                ticket,
                &change,
                aliases,
            )
        }))
}

pub const MANUAL_TICKET_HARVEST_CLOSED: &str = "manual_ticket_harvest_closed";

/// Refuses a manual ticket whose date (`at`, read in Brasília) falls in a
/// harvest of its product with a closing in force: the chosen harvest, or
/// the product's harvest of that date (ADR 0049 D8, Q-20 (manual) (a)).
pub async fn ensure_harvest_open(
    closed_harvests: &dyn ClosedHarvests,
    company_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    at: DateTime<Utc>,
) -> Result<(), UseCaseError> {
    let on = at
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    match closed_harvests
        .closed(company_id, product_id, harvest_id, on)
        .await?
    {
        Some(harvest) => Err(UseCaseError::Refused {
            code: MANUAL_TICKET_HARVEST_CLOSED,
            message: format!(
                "A {} está fechada. Reabra a safra para lançar um ticket nela.",
                harvest_text(&harvest.name)
            ),
            reason: None,
            harvest_id: Some(harvest.id),
        }),
        None => Ok(()),
    }
}

/// The part deducted from a contract's advance asks for the contracts too (contract-advances AC-12).
pub fn link_amounts(actor: &Actor) -> LinkAmounts {
    if actor.user_id().is_none() || !actor.has("title:read") {
        LinkAmounts::Hidden
    } else if actor.has("contract:read") {
        LinkAmounts::All
    } else {
        LinkAmounts::WithoutAdvance
    }
}

pub fn sees_balance_quantity(actor: &Actor) -> bool {
    actor.has("stock_balance:read")
}

/// Who sees the buyer and the quantities of an exit that covers a ticket: who can
/// read that exit where it lives.
pub fn sees_exit(actor: &Actor, kind: CoveringExitKind) -> bool {
    actor.has(match kind {
        CoveringExitKind::Movement => "movement:read",
        CoveringExitKind::ManualTicket => "ticket:read",
    })
}

/// A manual ticket that covers a ticket marked "Não lançar" keeps its exit in the
/// stock until the mark is undone. The repository checks it again as it saves.
pub async fn ensure_covers_no_ticket(
    tickets: &dyn TicketRepository,
    ticket: &Ticket,
) -> Result<(), UseCaseError> {
    if ticket.manual().is_none() {
        return Ok(());
    }
    match tickets
        .covered_ticket(ticket.company_id(), ticket.id())
        .await?
    {
        Some((id, code)) => Err(covers_ticket(id, &code)),
        None => Ok(()),
    }
}

/// An entry a person sends to the stock: its load is already there when the purchase of supplies of
/// its note puts it (#184). The repository holds it again as it saves. The number is for who reads
/// notes.
pub async fn ensure_note_without_supplies(
    tickets: &dyn TicketRepository,
    actor: &Actor,
    ticket: &Ticket,
) -> Result<(), UseCaseError> {
    if ticket.direction() != Direction::Inbound {
        return Ok(());
    }
    let Some(note) = tickets
        .note_with_supplies(ticket.company_id(), ticket.id())
        .await?
    else {
        return Ok(());
    };
    let note = if actor.has("invoice:read") {
        format!("A nota {}, ligada a este ticket,", note.number)
    } else {
        "Uma nota ligada a este ticket".to_string()
    };
    Err(rule(
        NOTE_HAS_PURCHASE,
        &format!(
            "{note} já tem uma compra de insumos, que dá entrada no estoque. Para o ticket entrar no estoque, desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”)."
        ),
    ))
}

fn covers_ticket(id: Uuid, code: &str) -> UseCaseError {
    Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "exit_covers_ticket",
        format!("Esta saída cobre o ticket {code}. Desfaça o “Não lançar” do ticket antes."),
    )
    .with_details(vec![
        PathMessage::new("ticket_id", id.to_string()),
        PathMessage::new("scale_code", code),
    ])
    .into()
}

fn possible_duplicate_message(others: &[PossibleDuplicate]) -> String {
    let others: Vec<String> = others
        .iter()
        .map(|other| {
            let removed = if other.other_removed_at_scale {
                " e excluído na balança"
            } else {
                ""
            };
            let code = &other.other_code;
            if other.other_do_not_post {
                format!("do ticket {code}, marcado “Não lançar”{removed}")
            } else {
                format!("do ticket {code}, do mesmo caminhão e dia, já no estoque{removed}")
            }
        })
        .collect();
    format!(
        "Possível duplicado {}. Confira antes de lançar.",
        others.join("; ")
    )
}

pub fn stock_json(ticket: &Ticket) -> Value {
    let stock = ticket.stock();
    let mut value = json!({
        "stock_status": stock.status().as_str(),
        "stock_movement_id": stock.movement_id(),
        "stock_rejection": stock.rejection(),
        "harvest_id": stock.harvest_id(),
        "without_harvest": stock.without_harvest(),
        "stock_weight_kg": stock.weight_kg().map(|kg| kg.to_string()),
        "alerted_at": stock.alerted_at(),
        "negative_balance": stock.negative_balance().is_some(),
        "negative_balance_harvest_id": stock
            .negative_balance()
            .and_then(|balance| balance.harvest_id()),
    });
    match stock.residue_answer() {
        Some(ResidueAnswer::Recorded(residue)) => {
            value["residue"] = json!({
                "movement_id": residue.movement_id(),
                "product_id": residue.product_id(),
                "weight_kg": residue.kg().to_string(),
            });
        }
        Some(ResidueAnswer::Skipped(skipped)) => {
            value["residue_skipped"] = json!(skipped_code(skipped));
        }
        None => {}
    }
    value
}

/// The stock of a ticket just undone, with what was linked to it: the kind and the number, never
/// an amount or a name.
fn undone_json(ticket: &Ticket, links: &[TicketLink]) -> Value {
    let mut value = stock_json(ticket);
    if !links.is_empty() {
        value["links"] = links
            .iter()
            .map(|link| json!({ "kind": link.kind.as_str(), "number": link.number() }))
            .collect();
    }
    value
}

pub const MARK_REASON: &str = "/do_not_post/reason";
pub const REMOVAL_REASON: &str = "/removal_reason";

/// The mark "Não lançar" as the audit keeps it, `null` without one; its reason is
/// a personal field (`MARK_REASON`).
pub fn mark_json(ticket: &Ticket) -> Value {
    let Some(mark) = ticket.stock().mark() else {
        return Value::Null;
    };
    let kg = |grams: i64| kilograms(grams).to_string();
    json!({
        "at": mark.at,
        "user_id": mark.user_id,
        "reason": mark.reason,
        "covered_by": mark.covered_by.as_str(),
        "covered_by_id": mark.covered_by_id,
        "covered_quantity_kg": mark.covered_quantity_grams.map(kg),
        "ticket_weight_kg": kg(ticket.final_weight_grams()),
        "difference_kg": ticket.covered_difference_grams().map(kg),
    })
}

fn stock_and_mark_json(ticket: &Ticket) -> Value {
    let mut value = stock_json(ticket);
    value["do_not_post"] = mark_json(ticket);
    value
}

pub const MANUAL_PERSONAL_FIELDS: [&str; 3] = [
    "/manual/reason_text",
    "/manual/source_document",
    "/manual/approval/reason",
];

pub fn personal_fields(tickets: &[&Ticket]) -> Vec<String> {
    if tickets.iter().any(|ticket| ticket.manual().is_some()) {
        return manual_ticket_personal_fields(tickets);
    }
    scale_ticket_personal_fields(tickets)
}

pub fn manual_ticket_personal_fields(tickets: &[&Ticket]) -> Vec<String> {
    MANUAL_PERSONAL_FIELDS
        .iter()
        .map(|field| field.to_string())
        .chain(scale_ticket_personal_fields(tickets))
        .collect()
}

fn scale_ticket_personal_fields(tickets: &[&Ticket]) -> Vec<String> {
    let plates = tickets
        .iter()
        .map(|ticket| ticket.trailer_plates().len())
        .max()
        .unwrap_or_default();
    let participants = tickets
        .iter()
        .map(|ticket| ticket.participants().len())
        .max()
        .unwrap_or_default();
    let corrections = tickets
        .iter()
        .map(|ticket| ticket.corrections().len())
        .max()
        .unwrap_or_default();
    std::iter::once("/tractor_plate".to_string())
        .chain((0..plates).map(|index| format!("/trailer_plates/{index}")))
        .chain((0..participants).map(|index| format!("/participants/{index}/name")))
        .chain((0..corrections).map(|index| format!("/corrections/{index}/reason")))
        .collect()
}

pub fn stock_requested(actor: &Actor, ticket: &Ticket, request: StockRequest) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &TicketStockRequested {
            impurity_grams: request.impurity_grams,
            without_harvest: ticket.stock().without_harvest(),
            ticket_id: ticket.id(),
            company_id: ticket.company_id(),
            kind: request.kind,
            product_id: request.product_id,
            owner_id: request.owner_id,
            counterparty_id: request.counterparty_id,
            harvest_id: request.harvest_id,
            quantity_grams: request.quantity_grams,
            occurred_at: request.occurred_at,
        },
    )
}

/// Asks the stock to undo the ticket's movement, with the entry of residue that came with it.
pub fn reversal_requested(actor: &Actor, ticket: &Ticket, movement_id: Uuid) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &TicketStockReversalRequested {
            residue_movement_id: ticket.stock().residue_movement_id(),
            ticket_id: ticket.id(),
            company_id: ticket.company_id(),
            movement_id,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::closed_harvests::HarvestRef;
    use crate::application::ports::fakes::closed_harvests::FakeClosedHarvests;
    use crate::application::usecases::fixtures::{World, nothing_linked, owner};
    use crate::enterprise::value_objects::ticket_link::{TicketLinkDetail, TicketLinkKind};

    #[tokio::test]
    async fn a_closed_harvest_named_safra_is_named_once() {
        let world = World::new();
        let harvest = HarvestRef {
            id: world.harvest,
            name: "Safra 26/27".to_string(),
        };
        let closed = FakeClosedHarvests::default().with(
            world.company_id,
            world.soybean,
            (NaiveDate::MIN, NaiveDate::MAX),
            harvest,
        );

        let refused = ensure_harvest_open(
            &closed,
            world.company_id,
            world.soybean,
            Some(world.harvest),
            Utc::now(),
        )
        .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Refused { ref message, .. })
                if message == "A Safra 26/27 está fechada. Reabra a safra para lançar um ticket nela."
        ));
    }

    #[tokio::test]
    async fn an_undo_records_the_kind_and_the_number_of_each_link_and_no_amount_or_name() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        let link = |kind, reference: &str| TicketLink {
            kind,
            reference: Some(reference.to_string()),
            record_id: Some(Uuid::now_v7()),
            detail: Some(TicketLinkDetail {
                title_amount_cents: Some(150_000),
                ..TicketLinkDetail::default()
            }),
            allocated: false,
        };

        let undone = undone_json(
            &ticket,
            &[
                link(TicketLinkKind::Sale, "31"),
                link(TicketLinkKind::HarvestClosing, "Soja 2025/26"),
            ],
        );

        assert_eq!(
            undone["links"],
            json!([
                { "kind": "sale", "number": "31" },
                { "kind": "harvest_closing", "number": null },
            ])
        );
        assert_eq!(undone_json(&ticket, &[]), stock_json(&ticket));
    }

    #[tokio::test]
    async fn the_audited_ticket_marks_plates_and_participant_names_as_personal() {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;

        let json = ticket_json(&ticket);
        let fields = personal_fields(&[&ticket]);

        assert_eq!(json["tractor_plate"], "ABC1D23");
        assert_eq!(json["participants"][0]["name"], "Magno");
        assert_eq!(json["discounts"][0]["measured_value"], "18");
        assert_eq!(
            fields,
            [
                "/tractor_plate",
                "/trailer_plates/0",
                "/participants/0/name",
                "/participants/1/name"
            ]
        );
        for field in &fields {
            assert!(json.pointer(field).is_some(), "{field}");
        }
    }

    #[tokio::test]
    async fn only_the_impurity_of_an_inbound_load_becomes_residue_and_only_when_switched_on() {
        let world = World::new().linked();
        let ticket = world.import(&owner(world.company_id)).await;
        let mut aliases = TicketAliasMap::load(&world.aliases(), world.company_id, &[&ticket])
            .await
            .unwrap();
        assert!(ticket.discount_weight_grams() > 0);
        assert_eq!(aliases.impurity_grams(&ticket, true), None);

        for alias in aliases.discounts.values_mut() {
            alias.mark(true, false).unwrap();
        }
        assert_eq!(aliases.impurity_grams(&ticket, true), None);

        for alias in aliases.discounts.values_mut() {
            alias.mark(false, true).unwrap();
        }
        assert_eq!(
            aliases.impurity_grams(&ticket, true),
            Some(ticket.discount_weight_grams())
        );
        assert_eq!(aliases.impurity_grams(&ticket, false), None);

        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.direction = "outbound".to_string();
        let outbound = world.import_request(request).await;
        assert_eq!(aliases.impurity_grams(&outbound, true), None);
    }

    #[tokio::test]
    async fn a_load_relaunched_after_its_impurity_was_corrected_sends_the_new_weight() {
        use crate::application::usecases::fixtures::decimal;
        use crate::application::usecases::ticket::update::{
            DiscountChoice, UpdateTicketRequest, UpdateTicketUseCase,
        };
        use crate::enterprise::value_objects::stock_status::StockStatus;

        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Reverted).await;
        let clerk = owner(world.company_id);
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &clerk,
                UpdateTicketRequest {
                    discounts: Some(vec![DiscountChoice {
                        alias_id: ticket.discounts()[0].alias_id(),
                        measured_value: None,
                        discount_percentage: Some(decimal("2.125")),
                        weight_kg: decimal("382.5"),
                    }]),
                    ..UpdateTicketRequest::new(ticket.id(), "Impureza digitada errada")
                },
            )
            .await
            .unwrap();
        let mut ticket = world.store.ticket(ticket.id()).unwrap();
        let mut aliases = TicketAliasMap::load(&world.aliases(), world.company_id, &[&ticket])
            .await
            .unwrap();
        for alias in aliases.discounts.values_mut() {
            alias.mark(false, true).unwrap();
        }
        let links = TicketLinks {
            impurity_grams: aliases.impurity_grams(&ticket, true),
            ..aliases.links(&ticket)
        };

        let request = ticket.repost(None, &links).unwrap().unwrap();

        let sent: TicketStockRequested =
            stock_requested(&clerk, &ticket, request).decode().unwrap();
        assert_eq!(sent.impurity_grams, Some(382_500));
        assert_eq!(sent.quantity_grams, 17_617_500);
    }

    #[tokio::test]
    async fn labels_bring_the_names_of_the_links_of_the_active_company() {
        let world = World::new().linked();
        let ticket = world.import(&owner(world.company_id)).await;

        let labels = TicketLabels::load(&world.sources(), world.company_id, &[&ticket])
            .await
            .unwrap();

        let product_alias = labels
            .aliases()
            .product(ticket.product().unwrap().alias_id())
            .unwrap();
        assert_eq!(
            labels.product_name(product_alias.product_id().unwrap()),
            Some("Soja")
        );
        assert_eq!(
            labels.partner_name(world.magno),
            Some("Magno Antonio da Silva")
        );
        assert_eq!(
            labels.scale(world.scale.id()).unwrap().name(),
            "Balança da matriz"
        );
        assert_eq!(
            labels.user_name(world.scale.responsible_user_id()),
            Some("Ana Souza")
        );

        let elsewhere = TicketLabels::load(&world.sources(), uuid::Uuid::now_v7(), &[&ticket])
            .await
            .unwrap();
        assert!(elsewhere.scale(world.scale.id()).is_none());
        assert!(elsewhere.partner_name(world.magno).is_none());
    }

    fn values_at(value: &Value, pointer: &str, secrets: &[&str], found: &mut Vec<String>) {
        match value {
            Value::String(text) if secrets.contains(&text.as_str()) => {
                found.push(pointer.to_string())
            }
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    values_at(item, &format!("{pointer}/{index}"), secrets, found);
                }
            }
            Value::Object(fields) => {
                for (key, item) in fields {
                    values_at(item, &format!("{pointer}/{key}"), secrets, found);
                }
            }
            _ => {}
        }
    }

    #[tokio::test]
    async fn every_plate_participant_name_and_correction_reason_of_an_audited_ticket_is_declared_personal()
     {
        use crate::application::usecases::fixtures::member;
        use crate::application::usecases::ticket::remove::{
            RemoveTicketRequest, RemoveTicketUseCase,
        };
        use crate::application::usecases::ticket::update::{
            ParticipantChoice, UpdateTicketRequest, UpdateTicketUseCase,
        };
        use crate::enterprise::entities::participant_alias::ParticipantAlias;

        let secrets = [
            "ABC1D23",
            "DEF4G56",
            "GHI7J89",
            "JKL1M23",
            "XYZ9A87",
            "Magno",
            "José",
            "Transportes Alfa",
            "Dados conferidos",
        ];
        let world = World::new().linked();
        let carrier = ParticipantAlias::new(
            world.company_id,
            world.scale.id(),
            PartnerType::Carrier,
            "30",
            Some("Transportes Alfa"),
        )
        .unwrap();
        world.store.add_participant_alias(carrier.clone());
        let ticket = world.import(&owner(world.company_id)).await;
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &member(world.company_id, &["ticket:update"]),
                UpdateTicketRequest {
                    tractor_plate: Some(Some("xyz-9a87".to_string())),
                    trailer_plates: Some(vec![
                        "DEF4G56".to_string(),
                        "ghi7j89".to_string(),
                        "jkl 1m23".to_string(),
                    ]),
                    participants: vec![
                        ParticipantChoice {
                            partner_type: PartnerType::Carrier,
                            alias_id: Some(carrier.id()),
                        },
                        ParticipantChoice {
                            partner_type: PartnerType::Driver,
                            alias_id: None,
                        },
                    ],
                    ..UpdateTicketRequest::new(ticket.id(), "Dados conferidos")
                },
            )
            .await
            .unwrap();
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        RemoveTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &member(world.company_id, &["ticket:delete"]),
                RemoveTicketRequest {
                    id: ticket.id(),
                    reason: "Ticket duplicado".to_string(),
                },
            )
            .await
            .unwrap();

        let actions = world.store.actions();
        let names: Vec<&str> = actions
            .iter()
            .map(|action| action.action.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "weighing.ticket.register",
                "weighing.ticket.update",
                "weighing.ticket.remove"
            ]
        );
        for action in &actions {
            let mut declared = action.personal_fields.clone();
            declared.sort();
            declared.dedup();
            assert_eq!(
                declared.len(),
                action.personal_fields.len(),
                "{}",
                action.action
            );
            let mut found = Vec::new();
            for state in [&action.before, &action.after].into_iter().flatten() {
                values_at(state, "", &secrets, &mut found);
            }
            assert!(!found.is_empty(), "{}", action.action);
            for pointer in &found {
                assert!(
                    action.personal_fields.contains(pointer),
                    "{}: {pointer} holds personal data and is not declared",
                    action.action
                );
            }
            for pointer in &action.personal_fields {
                assert!(
                    [&action.before, &action.after]
                        .into_iter()
                        .flatten()
                        .any(|state| state.pointer(pointer).is_some()),
                    "{}: {pointer} points at nothing",
                    action.action
                );
            }
            assert_eq!(action.subject_ids, [world.magno], "{}", action.action);
        }
        assert!(actions[0].before.is_none());
        assert!(actions[2].after.is_some() && actions[2].before.is_some());
    }

    #[tokio::test]
    async fn the_reason_of_every_correction_is_declared_personal() {
        use crate::application::usecases::fixtures::member;
        use crate::application::usecases::ticket::update::{
            UpdateTicketRequest, UpdateTicketUseCase,
        };

        let world = World::new().linked();
        let ticket = world.import(&owner(world.company_id)).await;
        let usecase = UpdateTicketUseCase::new(world.store.clone(), world.sources());
        let actor = member(world.company_id, &["ticket:update"]);
        usecase
            .handle(
                &actor,
                UpdateTicketRequest {
                    scale_code: Some("48214".to_string()),
                    ..UpdateTicketRequest::new(ticket.id(), "Código digitado errado")
                },
            )
            .await
            .unwrap();
        usecase
            .handle(
                &actor,
                UpdateTicketRequest {
                    tractor_plate: Some(None),
                    ..UpdateTicketRequest::new(ticket.id(), "Placa não era desta carga")
                },
            )
            .await
            .unwrap();

        let actions = world.store.actions();
        let second = actions.last().unwrap();
        assert_eq!(second.action, "weighing.ticket.update");
        let after = second.after.as_ref().unwrap();
        for (pointer, reason) in [
            ("/corrections/0/reason", "Código digitado errado"),
            ("/corrections/1/reason", "Placa não era desta carga"),
        ] {
            assert!(
                second.personal_fields.contains(&pointer.to_string()),
                "{pointer}"
            );
            assert_eq!(after.pointer(pointer), Some(&Value::from(reason)));
        }
    }

    #[tokio::test]
    async fn every_partner_linked_to_a_participant_is_a_subject_of_each_audited_ticket_record() {
        use crate::application::usecases::fixtures::member;
        use crate::application::usecases::ticket::register::ImportedParticipantRequest;
        use crate::application::usecases::ticket::remove::{
            RemoveTicketRequest, RemoveTicketUseCase,
        };
        use crate::application::usecases::ticket::update::{
            ParticipantChoice, UpdateTicketRequest, UpdateTicketUseCase,
        };
        use crate::enterprise::entities::participant_alias::ParticipantAlias;

        let world = World::new().linked();
        let carrier = Uuid::now_v7();
        for (partner_type, code, name, partner_id) in [
            (PartnerType::Driver, "7", "José", world.joao),
            (PartnerType::Carrier, "30", "Transportes Alfa", carrier),
        ] {
            let mut alias = ParticipantAlias::new(
                world.company_id,
                world.scale.id(),
                partner_type,
                code,
                Some(name),
            )
            .unwrap();
            alias.relink(ParticipantLink::Partner(partner_id)).unwrap();
            world.store.add_participant_alias(alias);
        }
        let mut request = world.request();
        request.participants.push(ImportedParticipantRequest {
            partner_type: "carrier".to_string(),
            external_id: "30".to_string(),
            name: "Transportes Alfa".to_string(),
        });
        let ticket = world.import_request(request).await;
        UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &member(world.company_id, &["ticket:update"]),
                UpdateTicketRequest {
                    participants: vec![ParticipantChoice {
                        partner_type: PartnerType::Driver,
                        alias_id: None,
                    }],
                    ..UpdateTicketRequest::new(ticket.id(), "Motorista era outro")
                },
            )
            .await
            .unwrap();
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        RemoveTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &member(world.company_id, &["ticket:delete"]),
                RemoveTicketRequest {
                    id: ticket.id(),
                    reason: "Ticket duplicado".to_string(),
                },
            )
            .await
            .unwrap();

        let everyone = unique([world.magno, world.joao, carrier]);
        let without_driver = unique([world.magno, carrier]);
        let subjects: Vec<(String, Vec<Uuid>)> = world
            .store
            .actions()
            .into_iter()
            .map(|action| (action.action, action.subject_ids))
            .collect();
        assert_eq!(
            subjects,
            [
                ("weighing.ticket.register".to_string(), everyone.clone()),
                ("weighing.ticket.update".to_string(), everyone),
                ("weighing.ticket.remove".to_string(), without_driver),
            ]
        );
    }

    fn linked_alias(
        world: &World,
        partner_type: PartnerType,
        code: &str,
        name: &str,
        partner_id: Uuid,
    ) -> ParticipantAlias {
        let mut alias = ParticipantAlias::new(
            world.company_id,
            world.scale.id(),
            partner_type,
            code,
            Some(name),
        )
        .unwrap();
        alias.relink(ParticipantLink::Partner(partner_id)).unwrap();
        world.store.add_participant_alias(alias.clone());
        alias
    }

    fn participant_request(
        partner_type: &str,
        code: &str,
        name: &str,
    ) -> register::ImportedParticipantRequest {
        register::ImportedParticipantRequest {
            partner_type: partner_type.to_string(),
            external_id: code.to_string(),
            name: name.to_string(),
        }
    }

    fn clerk(world: &World) -> Actor {
        crate::application::usecases::fixtures::member(world.company_id, &["ticket:update"])
    }

    async fn correct_plate(world: &World, id: Uuid, plate: &str, reason: &str) -> Ticket {
        update::UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &clerk(world),
                update::UpdateTicketRequest {
                    tractor_plate: Some(Some(plate.to_string())),
                    ..update::UpdateTicketRequest::new(id, reason)
                },
            )
            .await
            .unwrap();
        world.store.ticket(id).unwrap()
    }

    async fn remove_ticket(world: &World, id: Uuid) {
        world.store.update_ticket(id, |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        remove::RemoveTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &crate::application::usecases::fixtures::member(
                    world.company_id,
                    &["ticket:delete"],
                ),
                remove::RemoveTicketRequest {
                    id,
                    reason: "Ticket duplicado".to_string(),
                },
            )
            .await
            .unwrap();
    }

    fn string_leaves(value: &Value, pointer: &str, found: &mut Vec<String>) {
        match value {
            Value::String(_) => found.push(pointer.to_string()),
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    string_leaves(item, &format!("{pointer}/{index}"), found);
                }
            }
            Value::Object(fields) => {
                for (key, item) in fields {
                    string_leaves(item, &format!("{pointer}/{key}"), found);
                }
            }
            _ => {}
        }
    }

    fn without_indexes(pointer: &str) -> String {
        pointer
            .split('/')
            .map(|part| {
                if !part.is_empty() && part.chars().all(|character| character.is_ascii_digit()) {
                    "*"
                } else {
                    part
                }
            })
            .collect::<Vec<_>>()
            .join("/")
    }

    #[tokio::test]
    async fn the_personal_fields_follow_the_most_corrections_among_the_tickets_given() {
        let world = World::new().linked();
        let original = world.import(&owner(world.company_id)).await;
        let once = correct_plate(&world, original.id(), "XYZ9A87", "Primeira correção").await;
        correct_plate(&world, original.id(), "QWE1R23", "Segunda correção").await;
        let thrice = correct_plate(&world, original.id(), "TYU4I56", "Terceira correção").await;
        let with = |corrections: usize| -> Vec<String> {
            [
                "/tractor_plate",
                "/trailer_plates/0",
                "/participants/0/name",
                "/participants/1/name",
            ]
            .into_iter()
            .map(str::to_string)
            .chain((0..corrections).map(|index| format!("/corrections/{index}/reason")))
            .collect()
        };

        assert_eq!(personal_fields(&[&original]), with(0));
        assert_eq!(personal_fields(&[&once]), with(1));
        assert_eq!(personal_fields(&[&once, &thrice]), with(3));
        assert_eq!(personal_fields(&[&thrice, &original]), with(3));
    }

    #[tokio::test]
    async fn an_update_that_adds_a_correction_declares_its_reason_and_keeps_the_earlier_ones() {
        let world = World::new().linked();
        let ticket = world.import(&owner(world.company_id)).await;
        let reasons = ["Primeira correção", "Segunda correção", "Terceira correção"];
        for (plate, reason) in ["XYZ9A87", "QWE1R23", "TYU4I56"].into_iter().zip(reasons) {
            correct_plate(&world, ticket.id(), plate, reason).await;
        }

        let actions = world.store.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "weighing.ticket.update");
        let before = action.before.as_ref().unwrap();
        let after = action.after.as_ref().unwrap();
        assert_eq!(before["corrections"].as_array().unwrap().len(), 2);
        assert_eq!(after["corrections"].as_array().unwrap().len(), 3);
        for (index, reason) in reasons.into_iter().enumerate() {
            let pointer = format!("/corrections/{index}/reason");
            assert!(action.personal_fields.contains(&pointer), "{pointer}");
            assert_eq!(after.pointer(&pointer), Some(&Value::from(reason)));
            if index < 2 {
                assert_eq!(before.pointer(&pointer), Some(&Value::from(reason)));
            } else {
                assert_eq!(before.pointer(&pointer), None);
            }
        }
        let mut found = Vec::new();
        values_at(before, "", &reasons, &mut found);
        values_at(after, "", &reasons, &mut found);
        assert_eq!(found.len(), 5);
        for pointer in &found {
            assert!(action.personal_fields.contains(pointer), "{pointer}");
        }
        assert_eq!(
            action
                .personal_fields
                .iter()
                .filter(|pointer| pointer.starts_with("/corrections/"))
                .count(),
            3
        );
    }

    #[tokio::test]
    async fn removing_a_corrected_ticket_declares_every_reason_where_it_is_kept() {
        let world = World::new().linked();
        let ticket = world.import(&owner(world.company_id)).await;
        let reasons = ["Primeira correção", "Segunda correção"];
        for (plate, reason) in ["XYZ9A87", "QWE1R23"].into_iter().zip(reasons) {
            correct_plate(&world, ticket.id(), plate, reason).await;
        }

        remove_ticket(&world, ticket.id()).await;

        let actions = world.store.actions();
        let removal = actions
            .iter()
            .find(|action| action.action == "weighing.ticket.remove")
            .unwrap();
        let states = [
            (removal, removal.before.as_ref().unwrap()),
            (removal, removal.after.as_ref().unwrap()),
        ];
        for (action, state) in states {
            for (index, reason) in reasons.into_iter().enumerate() {
                let pointer = format!("/corrections/{index}/reason");
                assert!(
                    action.personal_fields.contains(&pointer),
                    "{}: {pointer}",
                    action.action
                );
                assert_eq!(
                    state.pointer(&pointer),
                    Some(&Value::from(reason)),
                    "{}: {pointer}",
                    action.action
                );
            }
        }
    }

    #[tokio::test]
    async fn only_labels_ids_codes_and_times_stay_unmarked_in_the_audited_ticket() {
        use std::collections::BTreeSet;

        let world = World::new().linked();
        linked_alias(
            &world,
            PartnerType::Carrier,
            "30",
            "Transportes Alfa",
            Uuid::now_v7(),
        );
        let mut request = world.request();
        request
            .participants
            .push(participant_request("carrier", "30", "Transportes Alfa"));
        let ticket = world.import_request(request).await;
        correct_plate(&world, ticket.id(), "XYZ9A87", "Primeira correção").await;
        correct_plate(&world, ticket.id(), "QWE1R23", "Segunda correção").await;
        remove_ticket(&world, ticket.id()).await;
        let allowed: BTreeSet<&str> = [
            "/id",
            "/company_id",
            "/scale_id",
            "/external_id",
            "/scale_code",
            "/direction",
            "/first_weighing_at",
            "/second_weighing_at",
            "/product/name",
            "/product/alias_id",
            "/participants/*/partner_type",
            "/participants/*/alias_id",
            "/discounts/*/name",
            "/discounts/*/alias_id",
            "/discounts/*/measured_value",
            "/discounts/*/discount_percentage",
            "/discounts/*/weight_kg",
            "/final_weight_kg",
            "/corrections/*/corrected_at",
            "/corrections/*/user_id",
            "/corrections/*/fields/*",
            "/stock_status",
            "/stock_movement_id",
            "/stock_rejection",
            "/harvest_id",
            "/stock_weight_kg",
            "/alerted_at",
            "/created_at",
            "/deleted_at",
        ]
        .into_iter()
        .collect();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 4);
        let mut marked = BTreeSet::new();
        let mut unmarked = BTreeSet::new();
        for action in &actions {
            for state in [&action.before, &action.after].into_iter().flatten() {
                let mut leaves = Vec::new();
                string_leaves(state, "", &mut leaves);
                for leaf in leaves {
                    let shape = without_indexes(&leaf);
                    if action.personal_fields.contains(&leaf) {
                        marked.insert(shape);
                    } else {
                        unmarked.insert(shape);
                    }
                }
            }
        }

        let unexpected: Vec<&String> = unmarked
            .iter()
            .filter(|shape| !allowed.contains(shape.as_str()))
            .collect();
        assert!(
            unexpected.is_empty(),
            "text left unmarked without being a label, id, code, or time: {unexpected:?}"
        );
        assert_eq!(
            marked.iter().map(String::as_str).collect::<Vec<_>>(),
            [
                "/corrections/*/reason",
                "/participants/*/name",
                "/removal_reason",
                "/tractor_plate",
                "/trailer_plates/*"
            ]
        );
    }

    #[tokio::test]
    async fn every_partner_role_of_a_ticket_is_a_subject_of_each_audited_record() {
        let world = World::new().linked();
        let [driver, carrier, customer, merchant] = std::array::from_fn(|_| Uuid::now_v7());
        linked_alias(&world, PartnerType::Driver, "7", "José", driver);
        linked_alias(
            &world,
            PartnerType::Carrier,
            "30",
            "Transportes Alfa",
            carrier,
        );
        linked_alias(&world, PartnerType::Customer, "40", "Cooperativa", customer);
        linked_alias(
            &world,
            PartnerType::GrainMerchant,
            "50",
            "Comercial de Grãos",
            merchant,
        );
        let mut request = world.request();
        request.participants.extend([
            participant_request("carrier", "30", "Transportes Alfa"),
            participant_request("customer", "40", "Cooperativa"),
            participant_request("grain_merchant", "50", "Comercial de Grãos"),
        ]);
        let ticket = world.import_request(request).await;
        correct_plate(&world, ticket.id(), "XYZ9A87", "Placa digitada errada").await;
        remove_ticket(&world, ticket.id()).await;

        let everyone = unique([world.magno, driver, carrier, customer, merchant]);
        let subjects: Vec<(String, Vec<Uuid>)> = world
            .store
            .actions()
            .into_iter()
            .map(|action| (action.action, action.subject_ids))
            .collect();
        assert_eq!(
            subjects,
            [
                ("weighing.ticket.register".to_string(), everyone.clone()),
                ("weighing.ticket.update".to_string(), everyone.clone()),
                ("weighing.ticket.remove".to_string(), everyone),
            ]
        );
    }

    #[tokio::test]
    async fn an_update_lists_the_partners_before_and_after_the_change() {
        let world = World::new().linked();
        let [old_carrier, new_carrier, old_merchant, customer] =
            std::array::from_fn(|_| Uuid::now_v7());
        linked_alias(
            &world,
            PartnerType::Carrier,
            "30",
            "Transportes Alfa",
            old_carrier,
        );
        let new = linked_alias(
            &world,
            PartnerType::Carrier,
            "31",
            "Transportes Beta",
            new_carrier,
        );
        linked_alias(
            &world,
            PartnerType::GrainMerchant,
            "50",
            "Comercial de Grãos",
            old_merchant,
        );
        let buyer = linked_alias(&world, PartnerType::Customer, "40", "Cooperativa", customer);
        let mut request = world.request();
        request.participants.extend([
            participant_request("carrier", "30", "Transportes Alfa"),
            participant_request("grain_merchant", "50", "Comercial de Grãos"),
        ]);
        let ticket = world.import_request(request).await;
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        world.store.forget_writes();

        update::UpdateTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &clerk(&world),
                update::UpdateTicketRequest {
                    participants: vec![
                        update::ParticipantChoice {
                            partner_type: PartnerType::Carrier,
                            alias_id: Some(new.id()),
                        },
                        update::ParticipantChoice {
                            partner_type: PartnerType::GrainMerchant,
                            alias_id: None,
                        },
                        update::ParticipantChoice {
                            partner_type: PartnerType::Customer,
                            alias_id: Some(buyer.id()),
                        },
                    ],
                    ..update::UpdateTicketRequest::new(ticket.id(), "Troca de participantes")
                },
            )
            .await
            .unwrap();

        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(
            actions[0].subject_ids,
            unique([
                world.magno,
                old_carrier,
                new_carrier,
                old_merchant,
                customer
            ])
        );
    }

    #[tokio::test]
    async fn an_unlinked_or_own_stock_participant_adds_no_subject_and_a_partner_counts_once() {
        let unlinked = World::new();
        unlinked.import(&owner(unlinked.company_id)).await;
        assert!(unlinked.store.actions()[0].subject_ids.is_empty());

        let own_stock = World::new();
        let mut producer = ParticipantAlias::new(
            own_stock.company_id,
            own_stock.scale.id(),
            PartnerType::Producer,
            "15",
            Some("Magno"),
        )
        .unwrap();
        producer.relink(ParticipantLink::OwnStock).unwrap();
        own_stock.store.add_participant_alias(producer);
        own_stock.import(&owner(own_stock.company_id)).await;
        assert!(own_stock.store.actions()[0].subject_ids.is_empty());

        let twice = World::new().linked();
        linked_alias(&twice, PartnerType::Driver, "7", "José", twice.magno);
        twice.import(&owner(twice.company_id)).await;
        assert_eq!(twice.store.actions()[0].subject_ids, [twice.magno]);
    }

    #[tokio::test]
    async fn the_stock_records_hold_only_the_stock_state_and_an_undo_its_reason_and_partners() {
        use std::collections::BTreeSet;

        use crate::enterprise::value_objects::stock_status::StockStatus;

        let rejected = World::new().linked();
        let ticket = rejected.ticket_in(StockStatus::Rejected).await;
        repost::RepostTicketUseCase::new(rejected.store.clone(), rejected.sources())
            .handle(
                &clerk(&rejected),
                repost::RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: None,
                    post_anyway: false,
                    reason: None,
                },
            )
            .await
            .unwrap();
        let posted = World::new().linked();
        let ticket = posted.ticket_in(StockStatus::Posted).await;
        revert::RevertTicketUseCase::new(posted.store.clone(), posted.sources(), nothing_linked())
            .handle(
                &clerk(&posted),
                revert::RevertTicketRequest {
                    id: ticket.id(),
                    reason: "Peso errado".to_string(),
                },
            )
            .await
            .unwrap();

        let stock_keys: BTreeSet<&str> = [
            "alerted_at",
            "harvest_id",
            "negative_balance",
            "negative_balance_harvest_id",
            "stock_movement_id",
            "stock_rejection",
            "stock_status",
            "stock_weight_kg",
            "without_harvest",
        ]
        .into_iter()
        .collect();
        let actions: Vec<_> = rejected
            .store
            .actions()
            .into_iter()
            .chain(posted.store.actions())
            .collect();
        assert_eq!(
            actions
                .iter()
                .map(|action| action.action.as_str())
                .collect::<Vec<_>>(),
            ["weighing.ticket.repost", "weighing.ticket.revert"]
        );
        for action in &actions {
            let undone = action.action == "weighing.ticket.revert";
            let personal: &[&str] = if undone { &["/undo_reason"] } else { &[] };
            assert_eq!(action.personal_fields, personal, "{}", action.action);
            let partners = if undone {
                vec![posted.magno]
            } else {
                Vec::new()
            };
            assert_eq!(action.subject_ids, partners, "{}", action.action);
            for state in [&action.before, &action.after].into_iter().flatten() {
                let keys: BTreeSet<&str> = state
                    .as_object()
                    .unwrap()
                    .keys()
                    .map(String::as_str)
                    .filter(|key| !(undone && *key == "undo_reason"))
                    .collect();
                assert_eq!(keys, stock_keys, "{}", action.action);
            }
        }
    }
}
