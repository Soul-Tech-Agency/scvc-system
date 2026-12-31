use std::fmt;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::actor::{CallerKind, Origin};

macro_rules! impl_event {
    ($($event:ident),+ $(,)?) => {
        $(
            impl $crate::events::Event for $event {
                const TYPE: &'static str = stringify!($event);
            }
        )+
    };
}

mod audit;
mod auth;
mod data_export;
mod farming;
mod finance;
mod fiscal;
mod inventory;
mod party;
mod procurement;
mod staff;
mod weighing;

pub use audit::{ActionPerformed, RequestHandled};
pub use auth::{CompanyPurgeConfirmed, ContactChangeConfirmed, LoginCodeRequested, UserConfirmed};
pub use data_export::CompanyExportReady;
pub use farming::{
    FieldApplicationItem, FieldApplicationReversalRequested, FieldApplicationStockRequested,
};
pub use finance::{
    AccountPeriodClosed, AccountPeriodReopened, HarvestClosed, HarvestSurplus, InputPurchaseItem,
    InputPurchaseRegistered, PurchaseRegistered, PurchaseRequestExpenseChanged,
    WithholdingCompetenceStale, WithholdingTaxPaymentChanged,
};
pub use fiscal::{CertificateExpiryDetected, FiscalNoteChanged};
pub use inventory::{
    BalanceChange, FieldApplicationItemCost, FieldApplicationReversalRejected,
    FieldApplicationStockPosted, FieldApplicationStockRejected, FieldApplicationStockReversed,
    HarvestSurplusMovement, HarvestSurplusRecorded, HarvestSurplusRejected, InputReceiptRejected,
    MovementRegistered, ORIGIN_GRAIN_DEBT, ProductPurged, PurchaseRejected, ResidueSkipped,
    TicketNegativeBalance, TicketStockPosted, TicketStockRejected, TicketStockResidue,
    TicketStockReversalRejected, TicketStockReversed,
};
pub use party::{
    CompanyAssistantDisabled, CompanyExportRequested, CompanyPurgeCanceled, CompanyPurgeRequested,
    CompanyPurgeScheduled, CompanyPurged, CompanyRemoved, ContactChangeRequested, MemberAdded,
    MemberRemoved, PartnerPaymentAccountChanged, PartnerPurged, UserPurged, UserRegistered,
    UserRemoved,
};
pub use procurement::{PurchaseApprovalDecided, PurchaseApprovalRequested};
pub use staff::{
    EmployeeSalaryLaunchAmountChanged, EmployeeSalaryLaunchRequested,
    EmployeeSalaryLaunchWithdrawn, EmployeeTerminated, ScheduledSalaryAmountChangeRefused,
    ScheduledSalaryAmountChanged, ScheduledSalaryCancelRefused, ScheduledSalaryCanceled,
    ScheduledSalaryRegistered, ScheduledSalaryRejected, ScheduledSalaryReplacedByManual,
    ScheduledSalarySettled, TimeClockReleased,
};
pub use weighing::{
    AwaitingSummaryReason, MissingProducer, MissingProduct, ScaleAutoReversalCapReached,
    ScaleAutoReversalsSummarized, ScaleReviewKind, TicketAwaitingLinkDetected,
    TicketScaleRemovalToReview, TicketStockRequested, TicketStockReversalRequested,
    TicketsAwaitingLinkSummarized, TicketsAwaitingStockDetected,
};

pub trait Event: Serialize + DeserializeOwned {
    const TYPE: &'static str;
    const SENSITIVE: bool = false;
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub id: Uuid,
    pub event_type: String,
    pub occurred_at: DateTime<Utc>,
    pub request_id: Option<Uuid>,
    pub actor: CallerKind,
    pub sensitive: bool,
    pub payload: serde_json::Value,
}

impl EventEnvelope {
    pub fn new<E: Event>(origin: &impl Origin, event: &E) -> Self {
        let caller = origin.caller();
        Self::wrap(caller.request_id(), *caller.kind(), event)
    }

    pub fn decode<E: Event>(&self) -> Result<E, serde_json::Error> {
        E::deserialize(&self.payload)
    }

    pub(crate) fn wrap<E: Event>(request_id: Option<Uuid>, actor: CallerKind, event: &E) -> Self {
        Self {
            id: Uuid::now_v7(),
            event_type: E::TYPE.to_string(),
            occurred_at: Utc::now(),
            request_id,
            actor,
            sensitive: E::SENSITIVE,
            payload: serde_json::to_value(event).unwrap_or(serde_json::Value::Null),
        }
    }
}

impl fmt::Debug for EventEnvelope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EventEnvelope")
            .field("id", &self.id)
            .field("event_type", &self.event_type)
            .field("occurred_at", &self.occurred_at)
            .field("request_id", &self.request_id)
            .field("actor", &self.actor)
            .field("sensitive", &self.sensitive)
            .finish_non_exhaustive()
    }
}

#[async_trait]
pub trait EventSubscriber: Send + Sync {
    fn name(&self) -> &'static str;
    fn event_type(&self) -> &'static str;
    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InboxEntry {
    pub event_id: Uuid,
    pub subscriber: &'static str,
}

#[cfg(test)]
pub(crate) fn assert_round_trip<E: Event + PartialEq + fmt::Debug>(event: E) {
    let envelope = EventEnvelope::new(&crate::actor::Caller::system(None), &event);

    assert_eq!(envelope.event_type, E::TYPE);
    assert_eq!(envelope.sensitive, E::SENSITIVE);
    assert_eq!(envelope.decode::<E>().unwrap(), event);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;

    use super::*;
    use crate::actor::{Actor, Caller};
    use crate::value_objects::{
        Channel, LoginCodePurpose, MovementKind, TicketStockKind, TransferPurpose,
    };

    #[test]
    fn envelope_copies_the_request_id_and_actor_of_an_actor() {
        let request_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let actor = Actor::user(
            Some(request_id),
            user_id,
            Uuid::now_v7(),
            true,
            BTreeSet::new(),
        );

        let envelope = EventEnvelope::new(&actor, &UserPurged { user_id });

        assert_eq!(envelope.request_id, Some(request_id));
        assert_eq!(envelope.actor, CallerKind::User(user_id));
    }

    #[test]
    fn envelope_copies_the_request_id_and_actor_of_a_caller() {
        let request_id = Uuid::now_v7();

        let envelope = EventEnvelope::new(
            &Caller::system(Some(request_id)),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );

        assert_eq!(envelope.request_id, Some(request_id));
        assert_eq!(envelope.actor, CallerKind::System);
    }

    #[test]
    fn envelope_carries_the_event_type_and_payload() {
        let user_id = Uuid::now_v7();

        let envelope = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id });

        assert_eq!(envelope.event_type, "UserPurged");
        assert!(!envelope.sensitive);
        assert_eq!(envelope.payload, serde_json::json!({ "user_id": user_id }));
    }

    #[test]
    fn envelope_ids_are_unique_and_time_ordered() {
        let event = UserPurged {
            user_id: Uuid::now_v7(),
        };
        let first = EventEnvelope::new(&Caller::system(None), &event);
        let second = EventEnvelope::new(&Caller::system(None), &event);

        assert!(first.id < second.id);
        assert_eq!(first.id.get_version_num(), 7);
    }

    #[test]
    fn decode_returns_the_event() {
        let event = PartnerPurged {
            partner_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
        };

        let envelope = EventEnvelope::new(&Caller::system(None), &event);

        assert_eq!(envelope.decode::<PartnerPurged>().unwrap(), event);
    }

    #[test]
    fn decode_fails_for_another_payload_shape() {
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );

        assert!(envelope.decode::<PartnerPurged>().is_err());
    }

    #[test]
    fn envelope_round_trips_through_json() {
        let envelope = EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );

        let json = serde_json::to_value(&envelope).unwrap();

        assert_eq!(
            serde_json::from_value::<EventEnvelope>(json).unwrap(),
            envelope
        );
    }

    #[test]
    fn login_code_requested_is_sensitive() {
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &LoginCodeRequested {
                user_id: Uuid::now_v7(),
                purpose: LoginCodePurpose::Login,
                channel: Channel::Email,
                destination: "maria@example.com".to_string(),
                code: "123456".to_string(),
                expires_at: Utc::now(),
            },
        );

        assert!(envelope.sensitive);
        assert_eq!(envelope.event_type, "LoginCodeRequested");
    }

    fn keys_of(value: &serde_json::Value) -> Vec<String> {
        let mut keys: Vec<String> = value
            .as_object()
            .map(|object| object.keys().cloned().collect())
            .unwrap_or_default();
        keys.sort();
        keys
    }

    fn sorted(fields: &[&str]) -> Vec<String> {
        let mut fields: Vec<String> = fields.iter().map(|field| field.to_string()).collect();
        fields.sort();
        fields
    }

    fn assert_event<E: Event>(event: &E, event_type: &str, sensitive: bool, fields: &[&str]) {
        let envelope = EventEnvelope::new(&Caller::system(None), event);

        assert_eq!(E::TYPE, event_type);
        assert_eq!(envelope.event_type, event_type);
        assert_eq!(envelope.sensitive, sensitive, "{event_type}");
        assert_eq!(keys_of(&envelope.payload), sorted(fields), "{event_type}");
    }

    #[test]
    fn every_catalog_event_has_the_documented_type_and_payload_fields() {
        let id = Uuid::now_v7;
        let text = || "texto".to_string();
        let now = Utc::now;

        assert_event(
            &UserRegistered {
                user_id: id(),
                email: Some(text()),
                phone: text(),
                confirmation_channel: Channel::Email,
            },
            "UserRegistered",
            false,
            &["user_id", "email", "phone", "confirmation_channel"],
        );
        assert_event(
            &UserConfirmed {
                user_id: id(),
                channel: Some(Channel::Email),
            },
            "UserConfirmed",
            false,
            &["user_id", "channel"],
        );
        assert_event(
            &UserRemoved { user_id: id() },
            "UserRemoved",
            false,
            &["user_id"],
        );
        assert_event(
            &UserPurged { user_id: id() },
            "UserPurged",
            false,
            &["user_id"],
        );
        assert_event(
            &ContactChangeRequested {
                user_id: id(),
                channel: Channel::Email,
                destination: text(),
            },
            "ContactChangeRequested",
            false,
            &["user_id", "channel", "destination"],
        );
        assert_event(
            &ContactChangeConfirmed {
                user_id: id(),
                channel: Channel::Email,
                destination: text(),
            },
            "ContactChangeConfirmed",
            false,
            &["user_id", "channel", "destination"],
        );
        assert_event(
            &MemberAdded {
                company_id: id(),
                company_name: text(),
                user_id: id(),
            },
            "MemberAdded",
            false,
            &["company_id", "company_name", "user_id"],
        );
        assert_event(
            &CompanyRemoved { company_id: id() },
            "CompanyRemoved",
            false,
            &["company_id"],
        );
        assert_event(
            &CompanyPurgeRequested {
                purge_request_id: id(),
                company_id: id(),
                user_id: id(),
                channel: Channel::Email,
                destination: text(),
            },
            "CompanyPurgeRequested",
            false,
            &[
                "purge_request_id",
                "company_id",
                "user_id",
                "channel",
                "destination",
            ],
        );
        assert_event(
            &CompanyPurgeConfirmed {
                purge_request_id: id(),
                user_id: id(),
            },
            "CompanyPurgeConfirmed",
            false,
            &["purge_request_id", "user_id"],
        );
        assert_event(
            &CompanyPurgeScheduled {
                company_id: id(),
                company_name: text(),
                requested_by: id(),
                purge_at: now(),
            },
            "CompanyPurgeScheduled",
            false,
            &["company_id", "company_name", "requested_by", "purge_at"],
        );
        assert_event(
            &CompanyPurgeCanceled {
                company_id: id(),
                company_name: text(),
                canceled_by: None,
            },
            "CompanyPurgeCanceled",
            false,
            &["company_id", "company_name", "canceled_by"],
        );
        assert_event(
            &CompanyExportRequested {
                purge_request_id: id(),
                company_id: id(),
                company_name: text(),
                requested_by: id(),
                owner_ids: vec![id()],
            },
            "CompanyExportRequested",
            false,
            &[
                "purge_request_id",
                "company_id",
                "company_name",
                "requested_by",
                "owner_ids",
            ],
        );
        assert_event(
            &CompanyExportReady {
                export_id: id(),
                company_id: id(),
                company_name: text(),
                requested_by: id(),
                owner_ids: vec![id()],
                expires_at: now(),
                owners_can_download: true,
            },
            "CompanyExportReady",
            false,
            &[
                "export_id",
                "company_id",
                "company_name",
                "requested_by",
                "owner_ids",
                "expires_at",
                "owners_can_download",
            ],
        );
        assert_event(
            &CompanyPurged { company_id: id() },
            "CompanyPurged",
            false,
            &["company_id"],
        );
        assert_event(
            &CompanyAssistantDisabled { company_id: id() },
            "CompanyAssistantDisabled",
            false,
            &["company_id"],
        );
        assert_event(
            &PartnerPurged {
                partner_id: id(),
                company_id: id(),
            },
            "PartnerPurged",
            false,
            &["partner_id", "company_id"],
        );
        assert_event(
            &PartnerPaymentAccountChanged {
                company_id: id(),
                company_name: text(),
                partner_id: id(),
                partner_name: text(),
                account_id: id(),
                method: "pix".to_string(),
                change: "added".to_string(),
                primary: true,
                changed_by: None,
            },
            "PartnerPaymentAccountChanged",
            false,
            &[
                "company_id",
                "company_name",
                "partner_id",
                "partner_name",
                "account_id",
                "method",
                "change",
                "primary",
                "changed_by",
            ],
        );
        assert_event(
            &ProductPurged {
                product_id: id(),
                company_id: id(),
            },
            "ProductPurged",
            false,
            &["product_id", "company_id"],
        );
        assert_event(
            &LoginCodeRequested {
                user_id: id(),
                purpose: LoginCodePurpose::Login,
                channel: Channel::Email,
                destination: text(),
                code: text(),
                expires_at: now(),
            },
            "LoginCodeRequested",
            true,
            &[
                "user_id",
                "purpose",
                "channel",
                "destination",
                "code",
                "expires_at",
            ],
        );
        assert_event(
            &TicketStockRequested {
                impurity_grams: None,
                without_harvest: false,
                ticket_id: id(),
                company_id: id(),
                kind: TicketStockKind::Entry,
                product_id: id(),
                owner_id: None,
                counterparty_id: None,
                harvest_id: None,
                quantity_grams: 1,
                occurred_at: now(),
            },
            "TicketStockRequested",
            false,
            &[
                "ticket_id",
                "company_id",
                "kind",
                "product_id",
                "owner_id",
                "counterparty_id",
                "harvest_id",
                "quantity_grams",
                "occurred_at",
                "impurity_grams",
                "without_harvest",
            ],
        );
        assert_event(
            &TicketStockPosted {
                residue: None,
                residue_skipped: None,
                ticket_id: id(),
                company_id: id(),
                movement_id: id(),
                negative_balance: None,
                harvest_id: None,
            },
            "TicketStockPosted",
            false,
            &[
                "ticket_id",
                "company_id",
                "movement_id",
                "negative_balance",
                "harvest_id",
                "residue",
                "residue_skipped",
            ],
        );
        assert_event(
            &TicketStockRejected {
                ticket_id: id(),
                company_id: id(),
                code: text(),
            },
            "TicketStockRejected",
            false,
            &["ticket_id", "company_id", "code"],
        );
        assert_event(
            &TicketStockReversalRequested {
                residue_movement_id: None,
                ticket_id: id(),
                company_id: id(),
                movement_id: id(),
            },
            "TicketStockReversalRequested",
            false,
            &[
                "ticket_id",
                "company_id",
                "movement_id",
                "residue_movement_id",
            ],
        );
        assert_event(
            &TicketStockReversed {
                residue_reversal_id: None,
                ticket_id: id(),
                company_id: id(),
                movement_id: id(),
            },
            "TicketStockReversed",
            false,
            &[
                "ticket_id",
                "company_id",
                "movement_id",
                "residue_reversal_id",
            ],
        );
        assert_event(
            &TicketStockReversalRejected {
                ticket_id: id(),
                company_id: id(),
                code: text(),
                title_id: None,
            },
            "TicketStockReversalRejected",
            false,
            &["ticket_id", "company_id", "code", "title_id"],
        );
        assert_event(
            &TicketsAwaitingStockDetected {
                company_id: id(),
                scale_id: id(),
                scale_name: text(),
                responsible_user_id: id(),
                ticket_count: 1,
            },
            "TicketsAwaitingStockDetected",
            false,
            &[
                "company_id",
                "scale_id",
                "scale_name",
                "responsible_user_id",
                "ticket_count",
            ],
        );
        assert_event(
            &TicketAwaitingLinkDetected {
                owner_to_confirm: false,
                company_id: id(),
                scale_id: id(),
                scale_name: text(),
                responsible_user_id: id(),
                ticket_id: id(),
                scale_code: text(),
                second_weighing_at: now(),
                producer_name: Some(text()),
                missing_product: Some(MissingProduct {
                    code: text(),
                    name: Some(text()),
                }),
                missing_producer: Some(MissingProducer { code: Some(text()) }),
                held: false,
            },
            "TicketAwaitingLinkDetected",
            true,
            &[
                "company_id",
                "scale_id",
                "scale_name",
                "responsible_user_id",
                "ticket_id",
                "scale_code",
                "second_weighing_at",
                "producer_name",
                "missing_product",
                "missing_producer",
                "held",
                "owner_to_confirm",
            ],
        );
        assert_event(
            &TicketsAwaitingLinkSummarized {
                company_id: id(),
                scale_id: id(),
                scale_name: text(),
                responsible_user_id: id(),
                reason: AwaitingSummaryReason::Night,
                ticket_count: 4,
                from: now(),
                to: now(),
                product_codes: vec![MissingProduct {
                    code: text(),
                    name: None,
                }],
                product_code_count: 1,
                producer_code_count: 2,
                ceiling_window_start: None,
            },
            "TicketsAwaitingLinkSummarized",
            false,
            &[
                "company_id",
                "scale_id",
                "scale_name",
                "responsible_user_id",
                "reason",
                "ticket_count",
                "from",
                "to",
                "product_codes",
                "product_code_count",
                "producer_code_count",
                "ceiling_window_start",
            ],
        );
        assert_event(
            &MovementRegistered {
                origin: None,
                grain_debt_action_id: None,
                price_per_sack: None,
                due_on: None,
                residue_of_ticket_id: None,
                reverses_transfer_purpose: None,
                actor_user_id: None,
                covered_quantity: None,
                movement_id: id(),
                company_id: id(),
                product_id: id(),
                category: text(),
                kind: MovementKind::Entry,
                transfer_purpose: None,
                counterparty_id: None,
                source_ticket_id: None,
                input_purchase_id: None,
                purchase_id: None,
                reverses_id: None,
                occurred_at: now(),
                changes: Vec::new(),
            },
            "MovementRegistered",
            false,
            &[
                "movement_id",
                "company_id",
                "product_id",
                "category",
                "kind",
                "transfer_purpose",
                "counterparty_id",
                "source_ticket_id",
                "input_purchase_id",
                "purchase_id",
                "reverses_id",
                "occurred_at",
                "changes",
                "origin",
                "grain_debt_action_id",
                "price_per_sack",
                "due_on",
                "residue_of_ticket_id",
                "reverses_transfer_purpose",
                "actor_user_id",
                "covered_quantity",
            ],
        );
        assert_event(
            &PurchaseRegistered {
                purchase_id: id(),
                company_id: id(),
                producer_id: id(),
                product_id: id(),
                harvest_id: None,
                quantity: 1,
                occurred_at: now(),
                fiscal_invoice_id: Some(id()),
            },
            "PurchaseRegistered",
            false,
            &[
                "purchase_id",
                "company_id",
                "producer_id",
                "product_id",
                "harvest_id",
                "quantity",
                "occurred_at",
                "fiscal_invoice_id",
            ],
        );
        assert_event(
            &PurchaseRejected {
                purchase_id: id(),
                company_id: id(),
                code: text(),
            },
            "PurchaseRejected",
            false,
            &["purchase_id", "company_id", "code"],
        );
        assert_event(
            &InputReceiptRejected {
                company_id: id(),
                input_purchase_id: id(),
                input_receipt_id: id(),
                code: text(),
            },
            "InputReceiptRejected",
            false,
            &[
                "company_id",
                "input_purchase_id",
                "input_receipt_id",
                "code",
            ],
        );
        assert_event(
            &InputPurchaseRegistered {
                input_purchase_id: id(),
                input_receipt_id: None,
                company_id: id(),
                occurred_at: now(),
                items: Vec::new(),
            },
            "InputPurchaseRegistered",
            false,
            &[
                "input_purchase_id",
                "input_receipt_id",
                "company_id",
                "occurred_at",
                "items",
            ],
        );
        assert_event(
            &WithholdingTaxPaymentChanged {
                company_id: id(),
                tax_id: id(),
                tax_name: text(),
                previous_payee_id: id(),
                previous_payee_name: Some(text()),
                payee_id: id(),
                payee_name: None,
                previous_due_day: 20,
                due_day: 25,
                changed_by: None,
                previous_due_day_adjustment: Some("previous_business_day".to_string()),
                due_day_adjustment: Some("none".to_string()),
            },
            "WithholdingTaxPaymentChanged",
            false,
            &[
                "company_id",
                "tax_id",
                "tax_name",
                "previous_payee_id",
                "previous_payee_name",
                "payee_id",
                "payee_name",
                "previous_due_day",
                "due_day",
                "changed_by",
                "previous_due_day_adjustment",
                "due_day_adjustment",
            ],
        );
        assert_event(
            &PurchaseRequestExpenseChanged {
                company_id: id(),
                purchase_request_id: id(),
                origin: "input_purchase".to_string(),
                origin_id: id(),
                amount: 1,
                recorded: true,
            },
            "PurchaseRequestExpenseChanged",
            false,
            &[
                "company_id",
                "purchase_request_id",
                "origin",
                "origin_id",
                "amount",
                "recorded",
            ],
        );
        assert_event(
            &PurchaseApprovalRequested {
                company_id: id(),
                company_name: text(),
                purchase_request_id: id(),
                number: "012/2026".to_string(),
                item: text(),
                store_name: text(),
                amount: 1,
                quote_count: 0,
                lowest: None,
                reason: None,
                chosen_by: None,
                recipient_ids: vec![id()],
            },
            "PurchaseApprovalRequested",
            false,
            &[
                "company_id",
                "company_name",
                "purchase_request_id",
                "number",
                "item",
                "store_name",
                "amount",
                "quote_count",
                "lowest",
                "reason",
                "chosen_by",
                "recipient_ids",
            ],
        );
        assert_event(
            &PurchaseApprovalDecided {
                company_id: id(),
                company_name: text(),
                purchase_request_id: id(),
                number: "012/2026".to_string(),
                item: text(),
                store_name: text(),
                amount: 1,
                decision: "approved".to_string(),
                note: None,
                decided_by: id(),
                recipient_id: id(),
            },
            "PurchaseApprovalDecided",
            false,
            &[
                "company_id",
                "company_name",
                "purchase_request_id",
                "number",
                "item",
                "store_name",
                "amount",
                "decision",
                "note",
                "decided_by",
                "recipient_id",
            ],
        );
        assert_event(
            &CertificateExpiryDetected {
                company_id: id(),
                company_name: text(),
                expires_at: now(),
                days_left: 1,
            },
            "CertificateExpiryDetected",
            false,
            &["company_id", "company_name", "expires_at", "days_left"],
        );
        assert_event(
            &ActionPerformed::new(&Caller::system(None), "a.b.c", "b", id()),
            "ActionPerformed",
            false,
            &[
                "request_id",
                "actor",
                "company_id",
                "action",
                "entity",
                "entity_id",
                "before",
                "after",
                "personal_fields",
                "subject_ids",
            ],
        );
        assert_event(
            &RequestHandled {
                request_id: id(),
                actor: CallerKind::Anonymous,
                company_id: None,
                method: text(),
                route: text(),
                params: json!({}),
                status: 200,
                duration_ms: 1,
                ip: None,
                user_agent: None,
                assistant_connection_id: None,
            },
            "RequestHandled",
            false,
            &[
                "request_id",
                "actor",
                "company_id",
                "method",
                "route",
                "params",
                "status",
                "duration_ms",
                "ip",
                "user_agent",
            ],
        );
    }

    #[test]
    fn nested_payload_items_have_the_documented_fields() {
        let company_id = Uuid::now_v7();
        let movement = EventEnvelope::new(
            &Caller::system(None),
            &MovementRegistered {
                origin: None,
                grain_debt_action_id: None,
                price_per_sack: None,
                due_on: None,
                residue_of_ticket_id: None,
                reverses_transfer_purpose: None,
                actor_user_id: None,
                covered_quantity: None,
                movement_id: Uuid::now_v7(),
                company_id,
                product_id: Uuid::now_v7(),
                category: "grain".to_string(),
                kind: MovementKind::Transfer,
                transfer_purpose: Some(TransferPurpose::Sale),
                counterparty_id: None,
                source_ticket_id: None,
                input_purchase_id: None,
                purchase_id: None,
                reverses_id: None,
                occurred_at: Utc::now(),
                changes: vec![BalanceChange {
                    company_id,
                    product_id: Uuid::now_v7(),
                    owner_id: None,
                    harvest_id: None,
                    delta: -5,
                }],
            },
        );
        let purchase = EventEnvelope::new(
            &Caller::system(None),
            &InputPurchaseRegistered {
                input_purchase_id: Uuid::now_v7(),
                input_receipt_id: None,
                company_id,
                occurred_at: Utc::now(),
                items: vec![InputPurchaseItem {
                    product_id: Uuid::now_v7(),
                    quantity: 1,
                    cost: 2,
                }],
            },
        );

        assert_eq!(
            keys_of(&movement.payload["changes"][0]),
            sorted(&[
                "company_id",
                "product_id",
                "owner_id",
                "harvest_id",
                "delta"
            ])
        );
        assert_eq!(movement.payload["kind"], "transfer");
        assert_eq!(movement.payload["transfer_purpose"], "sale");
        assert_eq!(
            keys_of(&purchase.payload["items"][0]),
            sorted(&["product_id", "quantity", "cost"])
        );
    }

    #[test]
    fn optional_fields_of_the_catalog_decode_as_none_when_absent() {
        let id = Uuid::now_v7().to_string();
        let now = Utc::now().to_rfc3339();

        let ticket: TicketStockRequested = serde_json::from_value(json!({
            "ticket_id": id, "company_id": id, "kind": "exit", "product_id": id,
            "quantity_grams": 1000, "occurred_at": now,
        }))
        .unwrap();
        let movement: MovementRegistered = serde_json::from_value(json!({
            "movement_id": id, "company_id": id, "product_id": id, "category": "grain",
            "kind": "entry", "occurred_at": now,
            "changes": [{ "company_id": id, "product_id": id, "delta": 1 }],
        }))
        .unwrap();
        let purchase: PurchaseRegistered = serde_json::from_value(json!({
            "purchase_id": id, "company_id": id, "producer_id": id, "product_id": id,
            "quantity": 1, "occurred_at": now,
        }))
        .unwrap();

        assert_eq!(ticket.owner_id, None);
        assert_eq!(ticket.counterparty_id, None);
        assert_eq!(ticket.harvest_id, None);
        assert_eq!(movement.transfer_purpose, None);
        assert_eq!(movement.reverses_id, None);
        assert_eq!(movement.covered_quantity, None);
        assert_eq!(movement.changes[0].owner_id, None);
        assert_eq!(movement.changes[0].harvest_id, None);
        assert_eq!(purchase.harvest_id, None);
    }

    #[test]
    fn a_payment_account_change_carries_the_stored_texts_and_the_author() {
        let author = Uuid::now_v7();
        let account_id = Uuid::now_v7();
        let event = |method: &str, change: &str, primary: bool, changed_by: Option<Uuid>| {
            EventEnvelope::new(
                &Caller::system(None),
                &PartnerPaymentAccountChanged {
                    company_id: Uuid::now_v7(),
                    company_name: "Fazenda Santa Rita".to_string(),
                    partner_id: Uuid::now_v7(),
                    partner_name: "João da Silva".to_string(),
                    account_id,
                    method: method.to_string(),
                    change: change.to_string(),
                    primary,
                    changed_by,
                },
            )
        };

        let by_a_user = event("bank_account", "updated", false, Some(author));
        let by_an_integration = event("pix", "added", true, None);

        assert_eq!(by_a_user.payload["method"], "bank_account");
        assert_eq!(by_a_user.payload["change"], "updated");
        assert_eq!(by_a_user.payload["primary"], false);
        assert_eq!(by_a_user.payload["changed_by"], json!(author));
        assert_eq!(by_a_user.payload["account_id"], json!(account_id));
        assert_eq!(by_a_user.payload["partner_name"], "João da Silva");
        assert_eq!(by_an_integration.payload["primary"], true);
        assert!(by_an_integration.payload["changed_by"].is_null());
    }

    #[test]
    fn a_payment_account_change_with_fields_from_a_newer_version_still_decodes() {
        let envelope = EventEnvelope {
            payload: json!({
                "company_id": Uuid::now_v7(),
                "company_name": "Fazenda Santa Rita",
                "partner_id": Uuid::now_v7(),
                "partner_name": "João da Silva",
                "account_id": Uuid::now_v7(),
                "method": "cash",
                "change": "added",
                "primary": false,
                "changed_by": null,
                "reason": "added later",
            }),
            ..EventEnvelope::new(
                &Caller::system(None),
                &UserPurged {
                    user_id: Uuid::now_v7(),
                },
            )
        };

        let event = envelope.decode::<PartnerPaymentAccountChanged>().unwrap();

        assert_eq!(event.method, "cash");
        assert_eq!(event.changed_by, None);
    }

    #[test]
    fn a_payment_account_change_missing_a_required_field_does_not_decode() {
        let envelope = EventEnvelope {
            payload: json!({
                "company_id": Uuid::now_v7(),
                "company_name": "Fazenda Santa Rita",
                "partner_id": Uuid::now_v7(),
                "account_id": Uuid::now_v7(),
                "method": "pix",
                "change": "added",
                "primary": true,
            }),
            ..EventEnvelope::new(
                &Caller::system(None),
                &UserPurged {
                    user_id: Uuid::now_v7(),
                },
            )
        };

        assert!(envelope.decode::<PartnerPaymentAccountChanged>().is_err());
    }

    #[test]
    fn a_payload_with_fields_from_a_newer_version_still_decodes() {
        let user_id = Uuid::now_v7();
        let envelope = EventEnvelope {
            payload: json!({ "user_id": user_id, "reason": "added later" }),
            ..EventEnvelope::new(&Caller::system(None), &UserPurged { user_id })
        };

        assert_eq!(
            envelope.decode::<UserPurged>().unwrap(),
            UserPurged { user_id }
        );
    }

    #[test]
    fn an_envelope_stored_by_an_earlier_version_still_decodes() {
        let stored = json!({
            "id": "0192f1a0-0000-7000-8000-000000000001",
            "event_type": "UserPurged",
            "occurred_at": "2026-10-14T19:00:00Z",
            "request_id": null,
            "actor": { "kind": "user", "id": "0192f1a0-0000-7000-8000-000000000002" },
            "sensitive": false,
            "payload": { "user_id": "0192f1a0-0000-7000-8000-000000000003" },
        });

        let envelope: EventEnvelope = serde_json::from_value(stored).unwrap();

        assert_eq!(envelope.request_id, None);
        assert_eq!(
            envelope.actor,
            CallerKind::User("0192f1a0-0000-7000-8000-000000000002".parse().unwrap())
        );
        assert_eq!(
            envelope.decode::<UserPurged>().unwrap().user_id,
            "0192f1a0-0000-7000-8000-000000000003"
                .parse::<Uuid>()
                .unwrap()
        );
    }

    #[test]
    fn envelope_keys_are_the_documented_ones() {
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &CompanyRemoved {
                company_id: Uuid::now_v7(),
            },
        );

        assert_eq!(
            keys_of(&serde_json::to_value(&envelope).unwrap()),
            sorted(&[
                "id",
                "event_type",
                "occurred_at",
                "request_id",
                "actor",
                "sensitive",
                "payload"
            ])
        );
    }

    #[test]
    fn envelope_is_stamped_with_the_time_it_was_created() {
        let before = Utc::now();

        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );

        assert!(envelope.occurred_at >= before);
        assert!(envelope.occurred_at <= Utc::now());
    }

    #[test]
    fn envelope_debug_never_shows_the_payload() {
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &LoginCodeRequested {
                user_id: Uuid::now_v7(),
                purpose: LoginCodePurpose::Login,
                channel: Channel::Email,
                destination: "maria@example.com".to_string(),
                code: "123456".to_string(),
                expires_at: Utc::now(),
            },
        );

        let debug = format!("{envelope:?}");

        assert!(!debug.contains("123456"));
        assert!(!debug.contains("maria@example.com"));
    }
}
