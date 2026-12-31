use std::collections::BTreeSet;
use std::str::FromStr;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, Caller};
use uuid::Uuid;

use crate::application::ports::fakes::closed_harvests::FakeClosedHarvests;
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::ports::fakes::harvest_catalog::FakeHarvestCatalog;
use crate::application::ports::fakes::membership_directory::FakeMembershipDirectory;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
use crate::application::ports::fakes::ticket_link_directory::FakeTicketLinkDirectory;
use crate::application::ports::product_catalog::CatalogProduct;
use crate::application::repositories::fakes::store::FakeStore;
use crate::application::repositories::traits::ticket_repository::{RedoWrite, TicketRepository};
use crate::application::usecases::ticket::linked_undo::LinkedUndo;
use crate::application::usecases::ticket::register::{
    ImportedCodeRequest, ImportedDiscountRequest, ImportedParticipantRequest,
    RegisterTicketRequest, RegisterTicketUseCase,
};
use crate::application::usecases::ticket::{AliasReaders, TicketSources};
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::entities::product_alias::ProductAlias;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::scale_redo::{ScaleRedo, ScaleRedoRecord};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::deletion_reason::DeletionReason;
use crate::enterprise::value_objects::participant_link::ParticipantLink;
use crate::enterprise::value_objects::presence::PresenceReport;
use crate::enterprise::value_objects::scale_review::{RedoMatch, RedoStatus, ReviewGates};
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::enterprise::value_objects::ticket_link::{TicketLink, TicketLinkKind};

pub fn owner(company_id: Uuid) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        true,
        BTreeSet::new(),
    )
}

pub fn member(company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        false,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn integration(company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn system(company_id: Uuid) -> Actor {
    Actor::system(Some(Uuid::now_v7()), company_id)
}

pub fn system_caller() -> Caller {
    Caller::system(Some(Uuid::now_v7()))
}

pub fn inbox(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
    }
}

pub fn moment(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

pub fn decimal(text: &str) -> Decimal {
    Decimal::from_str(text).unwrap()
}

/// A pair the system suggested while it still did, stored and not answered yet.
pub async fn suggested_before(
    repository: &dyn TicketRepository,
    old: &Ticket,
    new_ticket_id: Uuid,
) -> Uuid {
    let redo = ScaleRedo::restore(ScaleRedoRecord {
        id: Uuid::now_v7(),
        old_ticket_id: old.id(),
        new_ticket_id,
        status: RedoStatus::Suggested,
        matched_on: vec![RedoMatch::ScaleCode],
        suggested_at: moment("2026-12-28T12:00:00Z"),
        resolved_at: None,
        resolved_by_user_id: None,
    })
    .unwrap();
    let id = redo.id();
    let write = RedoWrite {
        redo,
        read_as: None,
    };
    repository
        .save_redos(old.company_id(), None, &[write], &[])
        .await
        .unwrap();
    id
}

pub fn nota(number: &str) -> TicketLink {
    TicketLink {
        kind: TicketLinkKind::Nfe,
        reference: Some(number.to_string()),
        record_id: None,
        detail: None,
        allocated: false,
    }
}

/// The rule of #173 on, over tickets with nothing linked.
pub fn nothing_linked() -> LinkedUndo {
    LinkedUndo::switched_on(Arc::new(FakeTicketLinkDirectory::default()))
}

/// The rule of #173 on, over a ticket tied to this.
pub fn linked_to(ticket: &Ticket, link: TicketLink) -> LinkedUndo {
    let links = FakeTicketLinkDirectory::default();
    links.link(ticket.company_id(), ticket.id(), link);
    LinkedUndo::switched_on(Arc::new(links))
}

pub fn scale(company_id: Uuid, name: &str) -> Scale {
    Scale::new(company_id, name, Uuid::now_v7()).unwrap()
}

pub fn request(scale_id: Uuid) -> RegisterTicketRequest {
    RegisterTicketRequest {
        scale_id,
        external_id: "9001".to_string(),
        scale_code: "48213".to_string(),
        direction: "inbound".to_string(),
        tare_weight_kg: 15_000,
        gross_weight_kg: 33_000,
        first_weighing_at: moment("2026-10-13T14:20:00-03:00"),
        second_weighing_at: moment("2026-10-13T14:55:00-03:00"),
        tractor_plate: Some("abc-1d23".to_string()),
        trailer_plates: vec!["DEF4G56".to_string()],
        product: Some(ImportedCodeRequest {
            external_id: "3".to_string(),
            name: "SOJA".to_string(),
        }),
        participants: vec![
            ImportedParticipantRequest {
                partner_type: "producer".to_string(),
                external_id: "15".to_string(),
                name: "Magno".to_string(),
            },
            ImportedParticipantRequest {
                partner_type: "driver".to_string(),
                external_id: "7".to_string(),
                name: "José".to_string(),
            },
        ],
        discounts: vec![ImportedDiscountRequest {
            external_id: "1".to_string(),
            name: "Umidade".to_string(),
            measured_value: Some(decimal("18.000")),
            discount_percentage: Some(decimal("3")),
            weight_kg: decimal("540"),
        }],
        third_party: false,
        event_id: None,
        catch_up_id: None,
        changed_at_scale_at: None,
    }
}

pub struct World {
    pub company_id: Uuid,
    pub scale: Scale,
    pub store: Arc<FakeStore>,
    pub magno: Uuid,
    pub joao: Uuid,
    pub soybean: Uuid,
    pub diesel: Uuid,
    pub harvest: Uuid,
    pub closed_months: Arc<FakeClosedMonths>,
}

impl World {
    pub fn new() -> Self {
        let company_id = Uuid::now_v7();
        let scale = scale(company_id, "Balança da matriz");
        Self {
            company_id,
            store: Arc::new(FakeStore::default().with_scale(scale.clone())),
            scale,
            magno: Uuid::now_v7(),
            joao: Uuid::now_v7(),
            soybean: Uuid::now_v7(),
            diesel: Uuid::now_v7(),
            harvest: Uuid::now_v7(),
            closed_months: Arc::default(),
        }
    }

    pub fn linked(self) -> Self {
        let mut product =
            ProductAlias::new(self.company_id, self.scale.id(), "3", Some("SOJA")).unwrap();
        product.relink(Some(self.soybean)).unwrap();
        let mut producer = ParticipantAlias::new(
            self.company_id,
            self.scale.id(),
            PartnerType::Producer,
            "15",
            Some("Magno"),
        )
        .unwrap();
        producer
            .relink(ParticipantLink::Partner(self.magno))
            .unwrap();
        let store = FakeStore::default()
            .with_scale(self.scale.clone())
            .with_product_alias(product)
            .with_participant_alias(producer);
        Self {
            store: Arc::new(store),
            ..self
        }
    }

    pub fn partners(&self) -> FakePartnerDirectory {
        FakePartnerDirectory::default()
            .with(self.company_id, self.magno, "Magno Antonio da Silva")
            .with(self.company_id, self.joao, "João da Silva")
    }

    pub fn products(&self) -> FakeProductCatalog {
        FakeProductCatalog::default()
            .with(
                self.company_id,
                CatalogProduct {
                    id: self.soybean,
                    name: "Soja".to_string(),
                    measured_in_kilograms: true,
                    category: "grain".to_string(),
                    subcategory: Some("soybean".to_string()),
                    unit: "kilogram".to_string(),
                },
            )
            .with(
                self.company_id,
                CatalogProduct {
                    id: self.diesel,
                    name: "Diesel S10".to_string(),
                    measured_in_kilograms: false,
                    category: "fuel".to_string(),
                    subcategory: None,
                    unit: "liter".to_string(),
                },
            )
    }

    pub fn harvests(&self) -> FakeHarvestCatalog {
        FakeHarvestCatalog::default()
            .with(self.company_id, self.harvest, "Soja 2025/26")
            .holding(self.company_id, self.soybean, Some(self.magno), 10_000_000)
    }

    pub fn memberships(&self) -> FakeMembershipDirectory {
        FakeMembershipDirectory::default()
            .named(
                self.company_id,
                self.scale.responsible_user_id(),
                "Ana Souza",
            )
            .allowing(
                self.company_id,
                self.scale.responsible_user_id(),
                "ticket:read",
            )
    }

    pub fn aliases(&self) -> AliasReaders {
        AliasReaders {
            products: self.store.clone(),
            participants: self.store.clone(),
            discounts: self.store.clone(),
            closed_months: self.closed_months.clone(),
        }
    }

    pub fn sources(&self) -> TicketSources {
        TicketSources {
            scales: self.store.clone(),
            aliases: self.aliases(),
            partners: Arc::new(self.partners()),
            products: Arc::new(self.products()),
            harvests: Arc::new(self.harvests()),
            memberships: Arc::new(self.memberships()),
            closed_harvests: Arc::new(FakeClosedHarvests::default()),
        }
    }

    pub fn request(&self) -> RegisterTicketRequest {
        request(self.scale.id())
    }

    pub async fn import_request(&self, request: RegisterTicketRequest) -> Ticket {
        RegisterTicketUseCase::new(self.store.clone(), self.sources())
            .handle(&integration(self.company_id, &["ticket:create"]), request)
            .await
            .unwrap()
            .data
    }

    pub async fn import(&self, actor: &Actor) -> Ticket {
        RegisterTicketUseCase::new(self.store.clone(), self.sources())
            .handle(actor, self.request())
            .await
            .unwrap()
            .data
    }

    pub async fn ticket_in(&self, status: StockStatus) -> Ticket {
        let ticket = self.import(&owner(self.company_id)).await;
        assert_eq!(ticket.stock().status(), StockStatus::Requested);
        self.store
            .update_ticket(ticket.id(), |ticket| match status {
                StockStatus::Requested => {}
                StockStatus::Posted => {
                    ticket.record_posted(Uuid::now_v7(), None);
                }
                StockStatus::Rejected => {
                    ticket.record_rejected("insufficient_stock");
                }
                StockStatus::ReversalRequested => {
                    ticket.record_posted(Uuid::now_v7(), None);
                    ticket.revert().unwrap();
                }
                StockStatus::Reverted => {
                    ticket.record_posted(Uuid::now_v7(), None);
                    ticket.revert().unwrap();
                    ticket.record_reversed();
                }
                other => panic!("cannot drive a requested ticket to {other:?}"),
            });
        self.store.forget_writes();
        self.store.ticket(ticket.id()).unwrap()
    }

    pub fn detect_removal(&self, id: Uuid) {
        self.store.update_ticket(id, |ticket| {
            let report = PresenceReport::new(
                Some(false),
                Some(&(Utc::now() - chrono::Duration::seconds(30)).to_rfc3339()),
                None,
                false,
            )
            .unwrap()
            .settle(Utc::now())
            .unwrap();
            let step = ticket
                .report_presence(&report, &ReviewGates::default(), Utc::now())
                .unwrap();
            ticket.apply_presence(&step);
        });
        self.store.forget_writes();
    }

    pub fn detect_open_removal(&self, id: Uuid) {
        self.store.update_ticket(id, |ticket| {
            let report = PresenceReport::new(
                Some(false),
                Some(&(Utc::now() - chrono::Duration::seconds(30)).to_rfc3339()),
                None,
                false,
            )
            .unwrap()
            .settle(Utc::now())
            .unwrap();
            let gates = ReviewGates {
                auto_resolve_since: Some(
                    ticket.second_weighing_at().min(Utc::now()) - chrono::Duration::hours(1),
                ),
                first_accepted_at: Some(Utc::now() - chrono::Duration::days(2)),
            };
            let step = ticket.report_presence(&report, &gates, Utc::now()).unwrap();
            ticket.apply_presence(&step);
        });
        self.store.forget_writes();
    }

    pub fn give_removal_reason(&self, id: Uuid, code: &str) {
        self.store.update_ticket(id, |ticket| {
            ticket
                .set_scale_removal_reason(
                    DeletionReason::chosen(code, None).unwrap(),
                    Uuid::now_v7(),
                    Utc::now(),
                )
                .unwrap();
        });
        self.store.forget_writes();
    }

    pub fn alias_of(&self, partner_type: PartnerType, code: &str) -> ParticipantAlias {
        self.store
            .participant_aliases()
            .into_iter()
            .find(|alias| alias.partner_type() == partner_type && alias.external_id() == code)
            .unwrap()
    }

    pub fn product_alias_of(&self, code: &str) -> ProductAlias {
        self.store
            .product_aliases()
            .into_iter()
            .find(|alias| alias.external_id() == code)
            .unwrap()
    }
}
