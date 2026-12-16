use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::awaiting_alert::{Clock, system_clock};
use super::{
    TicketAliasMap, TicketLabels, TicketSources, ensure_harvest_open, ensure_manual_kinds,
    personal_fields, stock_requested, ticket_json,
};
use crate::application::repositories::traits::ticket_repository::{
    Admission, ManualChoices, ManualSlot, TicketRepository,
};
use crate::application::usecases::{rule, unique};
use crate::enterprise::entities::ticket::{
    Discount, Participant, Ticket, TicketDraft, TicketProduct,
};
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::discount_values::{DiscountWeight, weight_field};
use crate::enterprise::value_objects::manual_ticket::{
    MANUAL_OWN_STOCK_CODE, ManualReason, ManualTicketData, SourceDocument,
    WEIGHT_CONFIRMATION_MESSAGE, WEIGHT_CONFIRMATION_REQUIRED, check_manual_discounts,
    check_manual_gross, check_not_future, manual_code, manual_trailer_plates,
    needs_weight_confirmation,
};
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::ticket_import::{
    CodeDraft, DiscountDraft, ImportDraft, ParticipantDraft, TicketImport,
};
use crate::enterprise::value_objects::weights::{
    check_discount_total, check_weighings, check_weights, moment, repeated_discount,
};

pub const MANUAL_TICKET_PERMISSION: &str = "manual_ticket:create";
const NOT_IN_KILOGRAMS: &str = "O ticket só aceita produto medido em quilos.";
const PRODUCER_OR_OWN_STOCK: &str = "Escolha o produtor ou o estoque da companhia.";

pub struct RegisterManualTicketRequest {
    pub direction: String,
    pub product_id: Uuid,
    pub partners: Vec<(PartnerType, Uuid)>,
    pub own_stock: bool,
    pub gross_weight_kg: i32,
    pub tare_weight_kg: i32,
    pub first_weighing_at: Option<DateTime<Utc>>,
    pub second_weighing_at: DateTime<Utc>,
    pub tractor_plate: Option<String>,
    pub trailer_plates: Vec<String>,
    pub harvest_id: Option<Uuid>,
    pub reason: Option<String>,
    pub reason_text: Option<String>,
    pub source_document: Option<String>,
    pub weight_confirmed: bool,
    pub discounts: Vec<ManualDiscountChoice>,
}

pub struct ManualDiscountChoice {
    pub kind_id: Uuid,
    pub measured_value: Option<Decimal>,
    pub discount_percentage: Option<Decimal>,
    pub weight_kg: Decimal,
}

pub struct RegisterManualTicketResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct RegisterManualTicketUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
    clock: Clock,
}

struct ManualDraft {
    direction: Direction,
    product_id: Uuid,
    partners: Vec<(PartnerType, Uuid)>,
    own_stock: bool,
    gross_weight_kg: i32,
    tare_weight_kg: i32,
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
    tractor_plate: Option<Plate>,
    trailer_plates: Vec<Plate>,
    harvest_id: Option<Uuid>,
    reason: ManualReason,
    source_document: Option<SourceDocument>,
    discounts: Vec<Discount>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn shape(request: &RegisterManualTicketRequest) -> Result<ManualDraft, DomainError> {
    let direction = request.direction.parse::<Direction>()?;
    let tractor_plate = request
        .tractor_plate
        .as_deref()
        .map(|plate| Plate::parse("tractor_plate", plate))
        .transpose()?
        .flatten();
    let trailer_plates = manual_trailer_plates(&request.trailer_plates)?;
    let reason = ManualReason::parse(request.reason.as_deref(), request.reason_text.as_deref())?;
    let source_document = SourceDocument::parse(request.source_document.as_deref())?;
    check_manual_discounts(direction, request.discounts.len())?;
    let discounts = manual_discounts(&request.discounts)?;
    let producer = request
        .partners
        .iter()
        .any(|(partner_type, _)| *partner_type == PartnerType::Producer);
    if producer == request.own_stock {
        return Err(invalid("partners.producer", PRODUCER_OR_OWN_STOCK));
    }
    Ok(ManualDraft {
        direction,
        product_id: request.product_id,
        partners: request.partners.clone(),
        own_stock: request.own_stock,
        gross_weight_kg: request.gross_weight_kg,
        tare_weight_kg: request.tare_weight_kg,
        first_weighing_at: moment(
            request
                .first_weighing_at
                .unwrap_or(request.second_weighing_at),
        ),
        second_weighing_at: moment(request.second_weighing_at),
        tractor_plate,
        trailer_plates,
        harvest_id: request.harvest_id,
        reason,
        source_document,
        discounts,
    })
}

pub fn manual_discounts(choices: &[ManualDiscountChoice]) -> Result<Vec<Discount>, DomainError> {
    let mut kinds = HashSet::new();
    choices
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            if !kinds.insert(choice.kind_id) {
                return Err(repeated_discount());
            }
            Discount::new(
                None,
                choice.kind_id,
                choice.measured_value,
                choice.discount_percentage,
                DiscountWeight::from_kg(choice.weight_kg, weight_field(index))?,
            )
        })
        .collect()
}

fn check_weights_and_times(draft: &ManualDraft, now: DateTime<Utc>) -> Result<(), DomainError> {
    check_weights(draft.tare_weight_kg, draft.gross_weight_kg)?;
    check_manual_gross(draft.gross_weight_kg)?;
    check_not_future("second_weighing_at", draft.second_weighing_at, now)?;
    check_not_future("first_weighing_at", draft.first_weighing_at, now)?;
    check_weighings(draft.first_weighing_at, draft.second_weighing_at)?;
    check_discount_total(
        draft.gross_weight_kg - draft.tare_weight_kg,
        draft.discounts.iter().fold(0_i64, |total, discount| {
            total.saturating_add(discount.weight_grams())
        }),
    )
}

fn alias_code(partner_type: PartnerType, partner_id: Option<Uuid>) -> (PartnerType, String) {
    (
        partner_type,
        partner_id.map_or_else(|| MANUAL_OWN_STOCK_CODE.to_string(), |id| id.to_string()),
    )
}

fn fingerprint(draft: &ManualDraft, scale_id: Uuid, code: &str) -> Result<String, DomainError> {
    let participants = draft
        .partners
        .iter()
        .map(|(partner_type, id)| alias_code(*partner_type, Some(*id)))
        .chain(
            draft
                .own_stock
                .then(|| alias_code(PartnerType::Producer, None)),
        )
        .map(|(partner_type, external_id)| ParticipantDraft {
            partner_type,
            external_id,
            name: String::new(),
        })
        .collect();
    let import = TicketImport::new(ImportDraft {
        scale_id,
        external_id: code.to_string(),
        scale_code: code.to_string(),
        direction: draft.direction,
        tare_weight_kg: draft.tare_weight_kg,
        gross_weight_kg: draft.gross_weight_kg,
        first_weighing_at: draft.first_weighing_at,
        second_weighing_at: draft.second_weighing_at,
        tractor_plate: draft
            .tractor_plate
            .as_ref()
            .map(|plate| plate.as_str().to_string()),
        trailer_plates: draft
            .trailer_plates
            .iter()
            .map(|plate| plate.as_str().to_string())
            .collect(),
        product: Some(CodeDraft {
            external_id: draft.product_id.to_string(),
            name: String::new(),
        }),
        participants,
        discounts: draft
            .discounts
            .iter()
            .map(|discount| DiscountDraft {
                external_id: discount.alias_id().to_string(),
                name: String::new(),
                measured_value: discount.measured_value(),
                discount_percentage: discount.discount_percentage(),
                weight_kg: discount.weight_kg(),
            })
            .collect(),
        third_party: false,
    })?;
    Ok(import.fingerprint())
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

const PRODUCT_UNLINKED: &str = "manual_product_unlinked";
const PARTNER_UNLINKED: &str = "manual_partner_unlinked";
const KIND_MISSING: &str = "manual_discount_kind_missing";

fn unlinked(code: &'static str) -> DomainError {
    DomainError::Rule {
        code,
        message: String::new(),
    }
}

fn admission_error(error: DomainError) -> UseCaseError {
    match error {
        DomainError::Rule {
            code: PRODUCT_UNLINKED,
            ..
        } => UseCaseError::NotFound("product"),
        DomainError::Rule {
            code: PARTNER_UNLINKED,
            ..
        } => UseCaseError::NotFound("partner"),
        DomainError::Rule {
            code: KIND_MISSING, ..
        } => UseCaseError::NotFound("manual_discount_kind"),
        error => error.into(),
    }
}

fn admit(
    actor: &Actor,
    user_id: Uuid,
    draft: &ManualDraft,
    slot: &ManualSlot<'_>,
) -> Result<Admission, DomainError> {
    let aliases = slot.aliases;
    let product = aliases
        .product
        .as_ref()
        .filter(|alias| alias.product_id() == Some(draft.product_id))
        .ok_or_else(|| unlinked(PRODUCT_UNLINKED))?;
    let participants = draft
        .partners
        .iter()
        .map(|(partner_type, id)| (*partner_type, Some(*id)))
        .chain(draft.own_stock.then_some((PartnerType::Producer, None)))
        .map(|(partner_type, id)| {
            let (partner_type, code) = alias_code(partner_type, id);
            let alias = aliases
                .participant(partner_type, &code)
                .filter(|alias| match id {
                    Some(id) => alias.partner_id() == Some(id),
                    None => alias.own_stock(),
                })
                .ok_or_else(|| unlinked(PARTNER_UNLINKED))?;
            Participant::new(partner_type, None, alias.id())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let discounts = draft
        .discounts
        .iter()
        .map(|discount| {
            aliases
                .discounts
                .iter()
                .find(|kind| kind.id() == discount.alias_id())
                .ok_or_else(|| unlinked(KIND_MISSING))
                .and_then(|kind| {
                    Ok(Discount::new(
                        kind.name(),
                        kind.id(),
                        discount.measured_value(),
                        discount.discount_percentage(),
                        DiscountWeight::from_grams(discount.weight_grams())?,
                    )?
                    .with_moisture(Some(kind.moisture())))
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let code = manual_code(slot.number);
    let mut ticket = Ticket::new_manual(
        TicketDraft {
            company_id: actor.company_id(),
            scale_id: slot.scale.id(),
            external_id: code.clone(),
            scale_code: code.clone(),
            direction: draft.direction,
            tare_weight_kg: draft.tare_weight_kg,
            gross_weight_kg: draft.gross_weight_kg,
            first_weighing_at: draft.first_weighing_at,
            second_weighing_at: draft.second_weighing_at,
            tractor_plate: draft.tractor_plate.clone(),
            trailer_plates: draft.trailer_plates.clone(),
            product: Some(TicketProduct::new(None, product.id())?),
            participants,
            discounts,
            third_party: false,
            sent_fingerprint: fingerprint(draft, slot.scale.id(), &code)?,
        },
        ManualTicketData {
            number: slot.number,
            reason: draft.reason.clone(),
            source_document: draft.source_document.clone(),
            created_by_user_id: user_id,
            via_assistant: actor.caller().assistant_connection_id().is_some(),
        },
    )?;
    let map = TicketAliasMap::from_aliases(aliases);
    let request = ticket.admit_in_harvest(draft.harvest_id, &map.links(&ticket));
    let events = request
        .map(|request| stock_requested(actor, &ticket, request))
        .into_iter()
        .collect();
    let action = ActionPerformed::new(
        actor,
        "weighing.ticket.register_manual",
        "ticket",
        ticket.id(),
    )
    .after(ticket_json(&ticket))
    .personal_fields(personal_fields(&[&ticket]))
    .subject_ids(unique(draft.partners.iter().map(|(_, id)| *id)));
    Ok(Admission {
        ticket,
        action,
        events,
        scale_event: None,
        alert: None,
    })
}

impl RegisterManualTicketUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
            clock: system_clock(),
        }
    }

    #[cfg(test)]
    pub fn with_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterManualTicketRequest,
    ) -> Result<RegisterManualTicketResponse, UseCaseError> {
        actor.require(MANUAL_TICKET_PERMISSION)?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;
        let draft = shape(&request)?;
        check_weights_and_times(&draft, (self.clock)())?;
        if needs_weight_confirmation(draft.gross_weight_kg, request.weight_confirmed) {
            return Err(UseCaseError::FieldRule {
                code: WEIGHT_CONFIRMATION_REQUIRED,
                field: "gross_weight_kg",
                message: WEIGHT_CONFIRMATION_MESSAGE.to_string(),
            });
        }
        let company_id = actor.company_id();
        self.check_registries(company_id, &draft).await?;
        self.check_closed_harvest(company_id, &draft).await?;

        let choices = ManualChoices {
            company_id,
            user_id,
            product_id: Some(draft.product_id),
            partners: draft.partners.clone(),
            own_stock: draft.own_stock,
            discount_kind_ids: draft.discounts.iter().map(Discount::alias_id).collect(),
        };
        let failure: Mutex<Option<DomainError>> = Mutex::new(None);
        let admission = |slot: &ManualSlot<'_>| {
            admit(actor, user_id, &draft, slot).inspect_err(|error| keep(&failure, error))
        };
        let result = self
            .ticket_repository
            .register_manual(&choices, &admission)
            .await;
        let ticket = match (result, failure.into_inner().ok().flatten()) {
            (Ok(ticket), _) => ticket,
            (Err(_), Some(error)) => return Err(admission_error(error)),
            (Err(error), None) => return Err(error.into()),
        };
        tracing::info!(
            ticket_id = %ticket.id(),
            stock_status = ticket.stock().status().as_str(),
            "manual ticket created"
        );
        let labels = TicketLabels::load(&self.sources, company_id, &[&ticket]).await?;
        Ok(RegisterManualTicketResponse {
            data: ticket,
            labels,
        })
    }

    async fn check_registries(
        &self,
        company_id: Uuid,
        draft: &ManualDraft,
    ) -> Result<(), UseCaseError> {
        let product = self
            .sources
            .products
            .find(company_id, &[draft.product_id])
            .await?
            .into_iter()
            .find(|product| product.id == draft.product_id)
            .ok_or(UseCaseError::NotFound("product"))?;
        if !product.measured_in_kilograms {
            return Err(rule("product_not_in_kilograms", NOT_IN_KILOGRAMS));
        }
        for (_, partner_id) in &draft.partners {
            if !self
                .sources
                .partners
                .exists(company_id, *partner_id)
                .await?
            {
                return Err(UseCaseError::NotFound("partner"));
            }
        }
        if let Some(harvest_id) = draft.harvest_id
            && !self.sources.harvests.exists(company_id, harvest_id).await?
        {
            return Err(UseCaseError::NotFound("harvest"));
        }
        ensure_manual_kinds(
            &self.sources,
            company_id,
            &draft
                .discounts
                .iter()
                .map(Discount::alias_id)
                .collect::<Vec<_>>(),
        )
        .await
    }

    async fn check_closed_harvest(
        &self,
        company_id: Uuid,
        draft: &ManualDraft,
    ) -> Result<(), UseCaseError> {
        ensure_harvest_open(
            self.sources.closed_harvests.as_ref(),
            company_id,
            draft.product_id,
            draft.harvest_id,
            draft.second_weighing_at,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use serde_json::json;
    use shared_kernel::events::TicketStockRequested;
    use shared_kernel::value_objects::TicketStockKind;

    use super::*;
    use crate::application::ports::closed_harvests::HarvestRef;
    use crate::application::ports::fakes::closed_harvests::FakeClosedHarvests;
    use crate::application::repositories::traits::scale_repository::ScaleRepository;
    use crate::application::usecases::fixtures::{World, integration, member, owner, system};
    use crate::application::usecases::ticket::purge::{PurgeTicketRequest, PurgeTicketUseCase};
    use crate::application::usecases::ticket::remove::{RemoveTicketRequest, RemoveTicketUseCase};
    use crate::enterprise::entities::scale::ScaleKind;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    const NOW: &str = "2026-12-15T12:00:00-03:00";

    fn now() -> DateTime<Utc> {
        NOW.parse().unwrap()
    }

    fn usecase_with(world: &World, closed: FakeClosedHarvests) -> RegisterManualTicketUseCase {
        RegisterManualTicketUseCase::new(
            world.store.clone(),
            TicketSources {
                closed_harvests: Arc::new(closed),
                ..world.sources()
            },
        )
        .with_clock(Arc::new(now))
    }

    fn usecase(world: &World) -> RegisterManualTicketUseCase {
        usecase_with(world, FakeClosedHarvests::default())
    }

    fn manual(world: &World) -> RegisterManualTicketRequest {
        RegisterManualTicketRequest {
            direction: "inbound".to_string(),
            product_id: world.soybean,
            partners: vec![
                (PartnerType::Producer, world.marco),
                (PartnerType::Driver, world.joao),
            ],
            own_stock: false,
            gross_weight_kg: 45_000,
            tare_weight_kg: 15_000,
            first_weighing_at: None,
            second_weighing_at: "2026-12-15T09:20:00-03:00".parse().unwrap(),
            tractor_plate: Some("abc-1d23".to_string()),
            trailer_plates: vec!["DEF2G34".to_string()],
            harvest_id: None,
            reason: Some("paper_ticket".to_string()),
            reason_text: None,
            source_document: Some("000.123".to_string()),
            weight_confirmed: false,
            discounts: Vec::new(),
        }
    }

    fn creator(world: &World) -> Actor {
        member(world.company_id, &["manual_ticket:create"])
    }

    async fn create(world: &World, request: RegisterManualTicketRequest) -> Ticket {
        usecase(world)
            .handle(&creator(world), request)
            .await
            .unwrap()
            .data
    }

    fn invalid_field(result: Result<RegisterManualTicketResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid, got a ticket"),
        }
    }

    #[tokio::test]
    async fn the_owner_and_a_member_with_the_permission_create_a_manual_ticket() {
        let world = World::new();
        for actor in [owner(world.company_id), creator(&world)] {
            let ticket = usecase(&world)
                .handle(&actor, manual(&world))
                .await
                .unwrap()
                .data;
            let data = ticket.manual().unwrap();
            assert_eq!(data.created_by_user_id, actor.user_id().unwrap());
            assert!(!data.via_assistant);
        }
        let codes: Vec<String> = world
            .store
            .tickets()
            .iter()
            .map(|ticket| ticket.scale_code().to_string())
            .collect();
        assert_eq!(codes, ["M-1", "M-2"]);
    }

    #[tokio::test]
    async fn ticket_create_a_key_and_the_system_never_create_a_manual_ticket() {
        let world = World::new();
        for actor in [
            member(world.company_id, &["ticket:create", "ticket:update"]),
            integration(world.company_id, &["ticket:create", "manual_ticket:create"]),
            system(world.company_id),
        ] {
            assert!(matches!(
                usecase(&world).handle(&actor, manual(&world)).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert!(world.store.tickets().is_empty());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn an_assistant_connection_of_a_member_with_the_permission_is_recorded() {
        let world = World::new();
        let connection = Uuid::now_v7();
        let actor = creator(&world).with_assistant_connection(connection);

        let ticket = usecase(&world)
            .handle(&actor, manual(&world))
            .await
            .unwrap()
            .data;

        assert!(ticket.manual().unwrap().via_assistant);
        assert_eq!(
            world.store.actions()[0].assistant_connection_id,
            Some(connection)
        );
    }

    #[tokio::test]
    async fn an_inbound_ticket_is_requested_with_every_stock_field() {
        let world = World::new();

        let ticket = create(&world, manual(&world)).await;

        assert_eq!(ticket.stock().status(), StockStatus::Requested);
        assert_eq!(
            world.store.published::<TicketStockRequested>(),
            [TicketStockRequested {
                ticket_id: ticket.id(),
                company_id: world.company_id,
                kind: TicketStockKind::Entry,
                product_id: world.soybean,
                owner_id: Some(world.marco),
                counterparty_id: None,
                harvest_id: None,
                quantity_grams: 30_000_000,
                occurred_at: "2026-12-15T09:20:00-03:00".parse().unwrap(),
                impurity_grams: None,
            }]
        );
        assert!(world.store.alerts().is_empty());
        assert_eq!(
            ticket.first_weighing_at(),
            ticket.second_weighing_at(),
            "the first weighing defaults to the second"
        );
    }

    #[tokio::test]
    async fn an_outbound_own_stock_ticket_has_no_owner_and_names_its_customer_and_harvest() {
        let world = World::new();

        let ticket = create(
            &world,
            RegisterManualTicketRequest {
                direction: "outbound".to_string(),
                partners: vec![(PartnerType::Customer, world.joao)],
                own_stock: true,
                harvest_id: Some(world.harvest),
                ..manual(&world)
            },
        )
        .await;

        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested[0].kind, TicketStockKind::Exit);
        assert_eq!(requested[0].owner_id, None);
        assert_eq!(requested[0].counterparty_id, Some(world.joao));
        assert_eq!(requested[0].harvest_id, Some(world.harvest));
        assert_eq!(ticket.stock().status(), StockStatus::Requested);
    }

    #[tokio::test]
    async fn gross_equal_to_tare_is_skipped_and_never_awaits_links() {
        let world = World::new();

        let ticket = create(
            &world,
            RegisterManualTicketRequest {
                gross_weight_kg: 15_000,
                ..manual(&world)
            },
        )
        .await;

        assert_eq!(ticket.stock().status(), StockStatus::Skipped);
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    #[tokio::test]
    async fn the_manual_aliases_and_child_rows_carry_no_name_and_live_on_the_hidden_scale() {
        let world = World::new();

        let ticket = create(&world, manual(&world)).await;

        let scale = world.store.scale(ticket.scale_id()).unwrap();
        assert_eq!(scale.kind(), ScaleKind::Manual);
        assert_eq!(ticket.product().unwrap().name(), None);
        assert!(ticket.participants().iter().all(|p| p.name().is_none()));
        assert!(
            world
                .store
                .participant_aliases()
                .iter()
                .all(|alias| alias.name().is_none() && alias.link().is_linked())
        );
        assert!(
            world
                .store
                .product_aliases()
                .iter()
                .all(|alias| alias.name().is_none() && alias.product_id() == Some(world.soybean))
        );
        assert!(
            ScaleRepository::find_by_id(&*world.store, world.company_id, scale.id())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn the_registries_are_checked_before_anything_is_written() {
        let world = World::new();
        let actor = creator(&world);
        let cases = [
            (
                RegisterManualTicketRequest {
                    product_id: Uuid::now_v7(),
                    ..manual(&world)
                },
                "product",
            ),
            (
                RegisterManualTicketRequest {
                    partners: vec![(PartnerType::Producer, Uuid::now_v7())],
                    ..manual(&world)
                },
                "partner",
            ),
            (
                RegisterManualTicketRequest {
                    harvest_id: Some(Uuid::now_v7()),
                    ..manual(&world)
                },
                "harvest",
            ),
        ];
        for (request, entity) in cases {
            assert!(matches!(
                usecase(&world).handle(&actor, request).await,
                Err(UseCaseError::NotFound(found)) if found == entity
            ));
        }
        let error = usecase(&world)
            .handle(
                &actor,
                RegisterManualTicketRequest {
                    product_id: world.diesel,
                    ..manual(&world)
                },
            )
            .await
            .err()
            .unwrap();
        assert!(matches!(
            error,
            UseCaseError::Domain(DomainError::Rule { code: "product_not_in_kilograms", ref message })
                if message == "O ticket só aceita produto medido em quilos."
        ));
        assert!(world.store.tickets().is_empty());
    }

    #[tokio::test]
    async fn the_producer_or_own_stock_is_required_but_never_both() {
        let world = World::new();
        let actor = creator(&world);
        for request in [
            RegisterManualTicketRequest {
                own_stock: true,
                ..manual(&world)
            },
            RegisterManualTicketRequest {
                partners: vec![(PartnerType::Driver, world.joao)],
                ..manual(&world)
            },
        ] {
            assert_eq!(
                invalid_field(usecase(&world).handle(&actor, request).await),
                "partners.producer"
            );
        }
    }

    #[tokio::test]
    async fn a_harvest_with_a_closing_in_force_refuses_the_ticket_chosen_or_by_date() {
        let world = World::new();
        let closed = || {
            FakeClosedHarvests::default().with(
                world.company_id,
                world.soybean,
                (
                    NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
                    NaiveDate::from_ymd_opt(2027, 8, 31).unwrap(),
                ),
                HarvestRef {
                    id: world.harvest,
                    name: "Soja 2026/27".to_string(),
                },
            )
        };
        for request in [
            manual(&world),
            RegisterManualTicketRequest {
                harvest_id: Some(world.harvest),
                ..manual(&world)
            },
        ] {
            let error = usecase_with(&world, closed())
                .handle(&creator(&world), request)
                .await
                .err()
                .unwrap();
            assert!(matches!(
                error,
                UseCaseError::Refused { code: "manual_ticket_harvest_closed", ref message, harvest_id, .. }
                    if message == "A safra Soja 2026/27 está fechada. Um dono precisa reabrir a safra para lançar um ticket nela."
                        && harvest_id == Some(world.harvest)
            ));
        }
        assert!(world.store.tickets().is_empty());
    }

    #[tokio::test]
    async fn the_weights_the_times_and_the_shape_are_checked() {
        let world = World::new();
        let actor = creator(&world);
        let cases = [
            (
                RegisterManualTicketRequest {
                    tare_weight_kg: 0,
                    ..manual(&world)
                },
                "tare_weight_kg",
            ),
            (
                RegisterManualTicketRequest {
                    gross_weight_kg: 14_999,
                    ..manual(&world)
                },
                "gross_weight_kg",
            ),
            (
                RegisterManualTicketRequest {
                    gross_weight_kg: 100_001,
                    weight_confirmed: true,
                    ..manual(&world)
                },
                "gross_weight_kg",
            ),
            (
                RegisterManualTicketRequest {
                    second_weighing_at: now() + chrono::Duration::seconds(1),
                    ..manual(&world)
                },
                "second_weighing_at",
            ),
            (
                RegisterManualTicketRequest {
                    first_weighing_at: Some("2026-12-15T09:21:00-03:00".parse().unwrap()),
                    ..manual(&world)
                },
                "second_weighing_at",
            ),
            (
                RegisterManualTicketRequest {
                    reason: None,
                    ..manual(&world)
                },
                "reason",
            ),
            (
                RegisterManualTicketRequest {
                    reason: Some("other".to_string()),
                    reason_text: Some("curto".to_string()),
                    ..manual(&world)
                },
                "reason_text",
            ),
            (
                RegisterManualTicketRequest {
                    source_document: Some("--/--".to_string()),
                    ..manual(&world)
                },
                "source_document",
            ),
            (
                RegisterManualTicketRequest {
                    trailer_plates: (0..6).map(|index| format!("AAA{index}")).collect(),
                    ..manual(&world)
                },
                "trailer_plates",
            ),
            (
                RegisterManualTicketRequest {
                    direction: "sideways".to_string(),
                    ..manual(&world)
                },
                "direction",
            ),
        ];
        for (request, field) in cases {
            assert_eq!(
                invalid_field(usecase(&world).handle(&actor, request).await),
                field
            );
        }
        assert!(world.store.tickets().is_empty());
    }

    #[tokio::test]
    async fn from_60_tonnes_the_ticket_needs_the_confirmation_and_writes_nothing_without_it() {
        let world = World::new();
        let actor = creator(&world);

        let refused = usecase(&world)
            .handle(
                &actor,
                RegisterManualTicketRequest {
                    gross_weight_kg: 60_000,
                    ..manual(&world)
                },
            )
            .await;
        assert!(matches!(
            refused,
            Err(UseCaseError::FieldRule {
                code: "weight_confirmation_required",
                field: "gross_weight_kg",
                ..
            })
        ));
        assert!(world.store.tickets().is_empty());

        for (gross, confirmed) in [(59_999, false), (60_000, true), (100_000, true)] {
            usecase(&world)
                .handle(
                    &actor,
                    RegisterManualTicketRequest {
                        gross_weight_kg: gross,
                        weight_confirmed: confirmed,
                        ..manual(&world)
                    },
                )
                .await
                .unwrap();
        }
        assert_eq!(world.store.tickets().len(), 3);
    }

    #[tokio::test]
    async fn the_register_record_nests_the_manual_data_and_lists_its_personal_fields() {
        let world = World::new();

        let ticket = create(
            &world,
            RegisterManualTicketRequest {
                reason: Some("other".to_string()),
                reason_text: Some("Balança da filial em manutenção".to_string()),
                ..manual(&world)
            },
        )
        .await;

        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.ticket.register_manual");
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["origin"], "manual");
        assert_eq!(
            after["manual"],
            json!({
                "number": 1,
                "reason": "other",
                "reason_text": "Balança da filial em manutenção",
                "source_document": "000.123",
                "created_by_user_id": ticket.manual().unwrap().created_by_user_id,
                "via_assistant": false,
            })
        );
        for field in [
            "/manual/reason_text",
            "/manual/source_document",
            "/tractor_plate",
            "/trailer_plates/0",
            "/participants/0/name",
            "/participants/1/name",
        ] {
            assert!(
                action.personal_fields.contains(&field.to_string()),
                "{field}"
            );
        }
        let mut subjects = action.subject_ids.clone();
        subjects.sort();
        let mut chosen = vec![world.marco, world.joao];
        chosen.sort();
        assert_eq!(subjects, chosen);
    }

    #[tokio::test]
    async fn removing_and_purging_a_manual_ticket_keep_its_manual_data_personal() {
        let world = World::new();
        let ticket = create(
            &world,
            RegisterManualTicketRequest {
                gross_weight_kg: 15_000,
                ..manual(&world)
            },
        )
        .await;
        let actor = owner(world.company_id);

        RemoveTicketUseCase::new(world.store.clone(), world.sources())
            .handle(&actor, RemoveTicketRequest { id: ticket.id() })
            .await
            .unwrap();
        PurgeTicketUseCase::new(world.store.clone(), world.sources())
            .handle(&actor, PurgeTicketRequest { id: ticket.id() })
            .await
            .unwrap();

        for action in &world.store.actions()[1..] {
            let ticket_json = action.after.as_ref().or(action.before.as_ref()).unwrap();
            assert_eq!(ticket_json["manual"]["number"], 1, "{}", action.action);
            assert!(
                action
                    .personal_fields
                    .contains(&"/manual/source_document".to_string())
            );
            let mut subjects = action.subject_ids.clone();
            subjects.sort();
            let mut chosen = vec![world.marco, world.joao];
            chosen.sort();
            assert_eq!(subjects, chosen);
        }
    }

    #[tokio::test]
    async fn another_company_never_sees_the_numbering_or_the_manual_scale() {
        let world = World::new();
        let other = World::new();
        create(&world, manual(&world)).await;

        let theirs = other.store.clone();
        let ticket = RegisterManualTicketUseCase::new(theirs.clone(), other.sources())
            .with_clock(Arc::new(now))
            .handle(&creator(&other), manual(&other))
            .await
            .unwrap()
            .data;

        assert_eq!(ticket.scale_code(), "M-1");
        assert!(
            usecase(&world)
                .handle(&creator(&world), manual(&other))
                .await
                .is_err()
        );
    }

    fn message(result: Result<RegisterManualTicketResponse, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(
                DomainError::Invalid { message, .. } | DomainError::Rule { message, .. },
            )) => message,
            Err(UseCaseError::FieldRule { message, .. }) => message,
            Err(other) => panic!("expected a message, got {other:?}"),
            Ok(_) => panic!("expected a refusal, got a ticket"),
        }
    }

    #[tokio::test]
    async fn the_texts_the_doc_fixes_reach_the_user_word_for_word() {
        let world = World::new();
        let actor = creator(&world);
        let cases = [
            (
                RegisterManualTicketRequest {
                    gross_weight_kg: 100_001,
                    weight_confirmed: true,
                    ..manual(&world)
                },
                "O peso bruto não pode passar de 100.000 kg.",
            ),
            (
                RegisterManualTicketRequest {
                    second_weighing_at: now() + chrono::Duration::seconds(1),
                    ..manual(&world)
                },
                "A data da pesagem não pode ser depois de agora.",
            ),
            (
                RegisterManualTicketRequest {
                    first_weighing_at: Some(now() + chrono::Duration::seconds(1)),
                    second_weighing_at: now(),
                    ..manual(&world)
                },
                "A data da pesagem não pode ser depois de agora.",
            ),
            (
                RegisterManualTicketRequest {
                    own_stock: true,
                    ..manual(&world)
                },
                "Escolha o produtor ou o estoque da companhia.",
            ),
            (
                RegisterManualTicketRequest {
                    reason: None,
                    ..manual(&world)
                },
                "Escolha o motivo.",
            ),
            (
                RegisterManualTicketRequest {
                    reason: Some("other".to_string()),
                    reason_text: Some("   ".to_string()),
                    ..manual(&world)
                },
                "Explique o motivo.",
            ),
            (
                RegisterManualTicketRequest {
                    reason: Some("other".to_string()),
                    reason_text: Some("curto".to_string()),
                    ..manual(&world)
                },
                "Use pelo menos 10 caracteres.",
            ),
            (
                RegisterManualTicketRequest {
                    reason: Some("other".to_string()),
                    reason_text: Some("a".repeat(201)),
                    ..manual(&world)
                },
                "Use no máximo 200 caracteres.",
            ),
            (
                RegisterManualTicketRequest {
                    reason: Some("other".to_string()),
                    reason_text: Some("primeira linha\nsegunda linha".to_string()),
                    ..manual(&world)
                },
                "O motivo não pode ter quebra de linha nem caracteres de controle.",
            ),
            (
                RegisterManualTicketRequest {
                    source_document: Some("--/--".to_string()),
                    ..manual(&world)
                },
                "Informe o número do documento com letras ou números.",
            ),
            (
                RegisterManualTicketRequest {
                    source_document: Some("1".repeat(61)),
                    ..manual(&world)
                },
                "Use no máximo 60 caracteres.",
            ),
            (
                RegisterManualTicketRequest {
                    trailer_plates: (0..6).map(|index| format!("AAA{index}")).collect(),
                    ..manual(&world)
                },
                "Informe no máximo 5 placas da carreta.",
            ),
            (
                RegisterManualTicketRequest {
                    gross_weight_kg: 60_000,
                    ..manual(&world)
                },
                "Confirme o peso bruto: é de 60.000 kg ou mais.",
            ),
        ];
        for (request, expected) in cases {
            assert_eq!(
                message(usecase(&world).handle(&actor, request).await),
                expected
            );
        }
        assert!(world.store.tickets().is_empty());
    }

    #[tokio::test]
    async fn the_permission_is_checked_before_the_body_and_a_weighing_at_this_instant_is_accepted()
    {
        let world = World::new();
        let bad = RegisterManualTicketRequest {
            gross_weight_kg: 1,
            reason: None,
            ..manual(&world)
        };
        assert!(matches!(
            usecase(&world)
                .handle(&member(world.company_id, &["ticket:create"]), bad)
                .await,
            Err(UseCaseError::Forbidden(_))
        ));

        let ticket = create(
            &world,
            RegisterManualTicketRequest {
                second_weighing_at: now(),
                ..manual(&world)
            },
        )
        .await;

        assert_eq!(ticket.second_weighing_at(), now());
    }

    #[tokio::test]
    async fn the_checks_run_in_the_documented_order() {
        let world = World::new();
        let actor = creator(&world);
        let closed = FakeClosedHarvests::default().with(
            world.company_id,
            world.soybean,
            (
                NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
                NaiveDate::from_ymd_opt(2027, 8, 31).unwrap(),
            ),
            HarvestRef {
                id: world.harvest,
                name: "Soja 2026/27".to_string(),
            },
        );

        let unconfirmed_and_unknown_product = usecase(&world)
            .handle(
                &actor,
                RegisterManualTicketRequest {
                    gross_weight_kg: 70_000,
                    product_id: Uuid::now_v7(),
                    ..manual(&world)
                },
            )
            .await;
        assert!(matches!(
            unconfirmed_and_unknown_product,
            Err(UseCaseError::FieldRule {
                code: "weight_confirmation_required",
                ..
            })
        ));

        let unknown_partner_in_a_closed_harvest = usecase_with(&world, closed)
            .handle(
                &actor,
                RegisterManualTicketRequest {
                    partners: vec![(PartnerType::Producer, Uuid::now_v7())],
                    ..manual(&world)
                },
            )
            .await;
        assert!(matches!(
            unknown_partner_in_a_closed_harvest,
            Err(UseCaseError::NotFound("partner"))
        ));

        let too_heavy_and_unknown_product = usecase(&world)
            .handle(
                &actor,
                RegisterManualTicketRequest {
                    gross_weight_kg: 120_000,
                    product_id: Uuid::now_v7(),
                    ..manual(&world)
                },
            )
            .await;
        assert_eq!(
            invalid_field(too_heavy_and_unknown_product),
            "gross_weight_kg"
        );
        assert!(world.store.tickets().is_empty());
    }

    #[tokio::test]
    async fn five_trailer_plates_are_kept_and_the_plates_are_stored_normalized() {
        let world = World::new();

        let ticket = create(
            &world,
            RegisterManualTicketRequest {
                trailer_plates: (0..5).map(|index| format!("aa-{index}b{index}")).collect(),
                ..manual(&world)
            },
        )
        .await;

        assert_eq!(ticket.trailer_plates().len(), 5);
        assert_eq!(ticket.tractor_plate().unwrap().as_str(), "ABC1D23");
        assert!(
            ticket
                .trailer_plates()
                .iter()
                .all(|plate| plate.as_str() == plate.as_str().to_uppercase())
        );
    }

    #[tokio::test]
    async fn a_refused_create_publishes_no_event_and_records_no_audit() {
        let world = World::new();

        for request in [
            RegisterManualTicketRequest {
                gross_weight_kg: 60_000,
                ..manual(&world)
            },
            RegisterManualTicketRequest {
                reason: None,
                ..manual(&world)
            },
            RegisterManualTicketRequest {
                product_id: Uuid::now_v7(),
                ..manual(&world)
            },
        ] {
            assert!(
                usecase(&world)
                    .handle(&creator(&world), request)
                    .await
                    .is_err()
            );
        }

        assert!(world.store.actions().is_empty());
        assert!(world.store.published::<TicketStockRequested>().is_empty());
        assert!(world.store.alerts().is_empty());
        assert!(world.store.scale_events().is_empty());
    }

    fn discount(kind_id: Uuid, kg: &str) -> ManualDiscountChoice {
        ManualDiscountChoice {
            kind_id,
            measured_value: Some(Decimal::from(18)),
            discount_percentage: Some(Decimal::new(3125, 3)),
            weight_kg: kg.parse().unwrap(),
        }
    }

    async fn kind(world: &World, name: &str, moisture: bool) -> Uuid {
        crate::application::usecases::manual_discount_kind::test_kind(
            &world.store,
            &owner(world.company_id),
            name,
            moisture,
        )
        .await
        .id()
    }

    #[tokio::test]
    async fn discounts_keep_their_kind_and_its_moisture_mark_and_lower_the_stock_weight() {
        let world = World::new();
        let umidade = kind(&world, "Umidade", true).await;
        let impureza = kind(&world, "Impureza", false).await;

        let ticket = create(
            &world,
            RegisterManualTicketRequest {
                discounts: vec![discount(umidade, "540.5"), discount(impureza, "100")],
                ..manual(&world)
            },
        )
        .await;

        let discounts = ticket.discounts();
        assert_eq!(discounts[0].alias_id(), umidade);
        assert_eq!(discounts[0].moisture(), Some(true));
        assert_eq!(discounts[0].weight_grams(), 540_500);
        assert_eq!(discounts[0].measured_value(), Some(Decimal::from(18)));
        assert_eq!(discounts[1].moisture(), Some(false));
        assert_eq!(discounts[0].name(), Some("Umidade"));
        assert_eq!(ticket.final_weight_grams(), 30_000_000 - 640_500);
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested[0].quantity_grams, 30_000_000 - 640_500);
        let after = world.store.actions().last().unwrap().after.clone().unwrap();
        assert_eq!(after["discounts"][0]["kind_id"], json!(umidade));
        assert_eq!(after["discounts"][0]["moisture"], true);
    }

    #[tokio::test]
    async fn a_renamed_kind_shows_its_new_name_on_a_saved_ticket() {
        use crate::application::usecases::manual_discount_kind::update::{
            UpdateManualDiscountKindRequest, UpdateManualDiscountKindUseCase,
        };
        use crate::application::usecases::ticket::get::{GetTicketRequest, GetTicketUseCase};
        let world = World::new();
        let umidade = kind(&world, "Umidad", true).await;
        let ticket = create(
            &world,
            RegisterManualTicketRequest {
                discounts: vec![discount(umidade, "10")],
                ..manual(&world)
            },
        )
        .await;

        UpdateManualDiscountKindUseCase::new(world.store.clone())
            .handle(
                &owner(world.company_id),
                UpdateManualDiscountKindRequest {
                    id: umidade,
                    name: Some("Umidade".to_string()),
                    moisture: None,
                    unit: None,
                },
            )
            .await
            .unwrap();
        let read = GetTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &owner(world.company_id),
                GetTicketRequest { id: ticket.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(read.discounts()[0].name(), Some("Umidade"));
        assert_eq!(read.discounts()[0].moisture(), Some(true));
    }

    #[tokio::test]
    async fn a_later_moisture_mark_never_changes_a_saved_discount() {
        let world = World::new();
        let umidade = kind(&world, "Umidade", false).await;
        let before = create(
            &world,
            RegisterManualTicketRequest {
                discounts: vec![discount(umidade, "10")],
                ..manual(&world)
            },
        )
        .await;

        crate::application::usecases::manual_discount_kind::update::UpdateManualDiscountKindUseCase::new(
            world.store.clone(),
        )
        .handle(
            &owner(world.company_id),
            crate::application::usecases::manual_discount_kind::update::UpdateManualDiscountKindRequest {
                id: umidade,
                name: None,
                moisture: Some(true),
                unit: None,
            },
        )
        .await
        .unwrap();
        let after = create(
            &world,
            RegisterManualTicketRequest {
                discounts: vec![discount(umidade, "10")],
                ..manual(&world)
            },
        )
        .await;

        assert_eq!(
            world.store.ticket(before.id()).unwrap().discounts()[0].moisture(),
            Some(false)
        );
        assert_eq!(after.discounts()[0].moisture(), Some(true));
    }

    #[tokio::test]
    async fn a_scale_discount_code_or_a_kind_of_another_company_is_not_found() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let scale_code = world.store.discount_aliases()[0].id();
        kind(&world, "Umidade", true).await;
        let elsewhere = crate::application::usecases::manual_discount_kind::test_kind(
            &world.store,
            &owner(Uuid::now_v7()),
            "Umidade",
            true,
        )
        .await
        .id();
        let tickets = world.store.tickets().len();

        for kind_id in [scale_code, elsewhere, Uuid::now_v7()] {
            assert!(matches!(
                usecase(&world)
                    .handle(
                        &creator(&world),
                        RegisterManualTicketRequest {
                            discounts: vec![discount(kind_id, "10")],
                            ..manual(&world)
                        },
                    )
                    .await,
                Err(UseCaseError::NotFound("manual_discount_kind"))
            ));
        }
        assert_eq!(world.store.tickets().len(), tickets);
    }

    #[tokio::test]
    async fn an_outbound_ticket_a_repeated_kind_or_discounts_above_the_net_weight_are_invalid() {
        let world = World::new();
        let umidade = kind(&world, "Umidade", true).await;

        let outbound = usecase(&world)
            .handle(
                &creator(&world),
                RegisterManualTicketRequest {
                    direction: "outbound".to_string(),
                    partners: vec![
                        (PartnerType::Producer, world.marco),
                        (PartnerType::Customer, world.joao),
                    ],
                    discounts: vec![discount(umidade, "10")],
                    ..manual(&world)
                },
            )
            .await;
        let repeated = usecase(&world)
            .handle(
                &creator(&world),
                RegisterManualTicketRequest {
                    discounts: vec![discount(umidade, "10"), discount(umidade, "20")],
                    ..manual(&world)
                },
            )
            .await;
        let heavy = usecase(&world)
            .handle(
                &creator(&world),
                RegisterManualTicketRequest {
                    discounts: vec![discount(umidade, "30000.001")],
                    ..manual(&world)
                },
            )
            .await;

        assert_eq!(invalid_field(outbound), "discounts");
        assert_eq!(invalid_field(repeated), "discounts");
        assert_eq!(invalid_field(heavy), "discounts");
        assert!(world.store.tickets().is_empty());
    }

    #[tokio::test]
    async fn a_kind_used_by_a_ticket_is_in_use_and_cannot_be_removed() {
        use crate::application::usecases::manual_discount_kind::get::{
            GetManualDiscountKindRequest, GetManualDiscountKindUseCase,
        };
        use crate::application::usecases::manual_discount_kind::remove::{
            RemoveManualDiscountKindRequest, RemoveManualDiscountKindUseCase,
        };
        let world = World::new();
        let umidade = kind(&world, "Umidade", true).await;
        let in_use = GetManualDiscountKindUseCase::new(world.store.clone());
        let read = GetManualDiscountKindRequest { id: umidade };
        assert!(
            !in_use
                .handle(&owner(world.company_id), read)
                .await
                .unwrap()
                .data
                .in_use
        );
        let ticket = create(
            &world,
            RegisterManualTicketRequest {
                gross_weight_kg: 15_000,
                discounts: vec![discount(umidade, "0")],
                ..manual(&world)
            },
        )
        .await;
        world
            .store
            .update_ticket(ticket.id(), |ticket| ticket.remove().unwrap());

        assert!(
            in_use
                .handle(
                    &owner(world.company_id),
                    GetManualDiscountKindRequest { id: umidade }
                )
                .await
                .unwrap()
                .data
                .in_use
        );
        let removed = RemoveManualDiscountKindUseCase::new(world.store.clone())
            .handle(
                &owner(world.company_id),
                RemoveManualDiscountKindRequest { id: umidade },
            )
            .await;
        match removed {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "manual_discount_kind_in_use");
                assert_eq!(
                    message,
                    "Este tipo de desconto está em tickets e não pode ser removido."
                );
            }
            other => panic!("expected in use, got {:?}", other.err()),
        }
        assert_eq!(world.store.discount_aliases().len(), 1);
    }

    #[tokio::test]
    async fn discounts_up_to_the_net_weight_leave_nothing_for_the_stock() {
        let world = World::new();
        let umidade = kind(&world, "Umidade", true).await;
        let impureza = kind(&world, "Impureza", false).await;

        let ticket = create(
            &world,
            RegisterManualTicketRequest {
                discounts: vec![discount(umidade, "20000"), discount(impureza, "10000")],
                ..manual(&world)
            },
        )
        .await;

        assert_eq!(ticket.final_weight_grams(), 0);
        assert_eq!(ticket.stock().status(), StockStatus::Skipped);
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    #[tokio::test]
    async fn a_discount_weight_with_four_decimals_or_below_zero_is_invalid_and_writes_nothing() {
        let world = World::new();
        let umidade = kind(&world, "Umidade", true).await;

        for kg in ["1.0001", "-1"] {
            let result = usecase(&world)
                .handle(
                    &creator(&world),
                    RegisterManualTicketRequest {
                        discounts: vec![discount(umidade, kg)],
                        ..manual(&world)
                    },
                )
                .await;
            assert_eq!(invalid_field(result), "discounts.0.weight_kg", "{kg}");
        }

        assert!(world.store.tickets().is_empty());
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn the_closed_harvest_text_is_the_same_for_an_owner_and_for_a_member() {
        let world = World::new();
        let closed = || {
            FakeClosedHarvests::default().with(
                world.company_id,
                world.soybean,
                (
                    NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
                    NaiveDate::from_ymd_opt(2027, 8, 31).unwrap(),
                ),
                HarvestRef {
                    id: world.harvest,
                    name: "Soja 2026/27".to_string(),
                },
            )
        };
        let mut texts = Vec::new();
        for actor in [owner(world.company_id), creator(&world)] {
            match usecase_with(&world, closed())
                .handle(&actor, manual(&world))
                .await
            {
                Err(UseCaseError::Refused { message, .. }) => texts.push(message),
                other => panic!("{:?}", other.err()),
            }
        }

        assert_eq!(texts[0], texts[1]);
        assert_eq!(
            texts[0],
            "A safra Soja 2026/27 está fechada. Um dono precisa reabrir a safra para lançar um ticket nela."
        );
    }
}
