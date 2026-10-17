# Events

```rust
pub trait Event: Serialize + DeserializeOwned {
    const TYPE: &'static str;
    const SENSITIVE: bool = false;
}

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
    pub fn new<E: Event>(origin: &impl Origin, event: &E) -> Self;
    pub fn decode<E: Event>(&self) -> Result<E, serde_json::Error>;
}

#[async_trait]
pub trait EventSubscriber: Send + Sync {
    fn name(&self) -> &'static str;
    fn event_type(&self) -> &'static str;
    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;
}

pub struct InboxEntry {
    pub event_id: Uuid,
    pub subscriber: &'static str,
}
```

- `EventEnvelope::new` generates the id (`Uuid::now_v7()`), sets `occurred_at` to now, copies `request_id` and `actor` from the origin, and serializes the payload. The envelope derives `Serialize`/`Deserialize`: the outbox stores it whole.
- A subscriber handles one event type. Its `name()` is stable and unique: `<module>.<EventType>` (`weighing.PartnerPurged`). Its inbox entry is `InboxEntry { event_id: event.id, subscriber: self.name() }`.
- `handle` returns an error to have the event delivered again later. An error message never includes the payload: the outbox keeps it in `last_error`. A subscriber maps a `decode` error to a fixed text (`event.decode().map_err(|_| "could not decode the <EventType> payload")?`), because serde's message can echo a payload value.

## ActionPerformed and RequestHandled

Both are `Event`s consumed by `audit`.

```rust
pub struct ActionPerformed {
    pub request_id: Option<Uuid>,
    pub actor: CallerKind,
    pub company_id: Option<Uuid>,
    pub action: String,
    pub entity: String,
    pub entity_id: Uuid,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
    pub personal_fields: Vec<String>,
    pub subject_ids: Vec<Uuid>,
}

impl ActionPerformed {
    pub fn new(origin: &impl Origin, action: &str, entity: &str, entity_id: Uuid) -> Self;
    pub fn before(self, state: serde_json::Value) -> Self;
    pub fn after(self, state: serde_json::Value) -> Self;
    pub fn personal_fields<S: Into<String>>(self, paths: impl IntoIterator<Item = S>) -> Self;
    pub fn subject_ids(self, ids: impl IntoIterator<Item = Uuid>) -> Self;
    pub fn envelope(&self) -> EventEnvelope;
}

pub struct RequestHandled {
    pub request_id: Uuid,
    pub actor: CallerKind,
    pub company_id: Option<Uuid>,
    pub method: String,
    pub route: String,
    pub params: serde_json::Value,
    pub status: u16,
    pub duration_ms: u64,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
}
```

`ActionPerformed::new` takes `request_id`, `actor`, and `company_id` from the origin; `envelope()` wraps it with its own `request_id` and `actor`.

## Catalog

Every event, its payload, and who publishes and consumes it. Ids are `Uuid`, times `DateTime<Utc>`, contacts and codes `String`.

| Event | Payload | Publisher | Consumers |
|---|---|---|---|
| `UserRegistered` | `user_id`, `email`, `phone`, `confirmation_channel: Channel` | `party` | `auth` |
| `UserConfirmed` | `user_id` | `auth` | `party` |
| `UserRemoved` | `user_id` | `party` | `auth` |
| `UserPurged` | `user_id` | `party` | `auth`, `notification`, `audit`, `data_export` |
| `ContactChangeRequested` | `user_id`, `channel: Channel`, `destination` (the new e-mail or phone) | `party` | `auth` |
| `ContactChangeConfirmed` | `user_id`, `channel: Channel`, `destination` | `auth` | `party` |
| `MemberAdded` | `company_id`, `company_name`, `user_id` | `party` | `notification` |
| `CompanyRemoved` | `company_id` | `party` | `auth` |
| `CompanyPurgeRequested` | `purge_request_id`, `company_id`, `user_id`, `channel: Channel`, `destination` (the owner's e-mail or phone) | `party` | `auth` |
| `CompanyPurgeConfirmed` | `purge_request_id`, `user_id` | `auth` | `party` |
| `CompanyPurgeScheduled` | `company_id`, `company_name`, `requested_by`, `purge_at` | `party` | `notification` |
| `CompanyPurgeCanceled` | `company_id`, `company_name`, `canceled_by: Option<Uuid>` | `party` | `notification` |
| `CompanyExportRequested` | `purge_request_id`, `company_id`, `company_name`, `requested_by`, `owner_ids: Vec<Uuid>` | `party` | `data_export` |
| `CompanyExportReady` | `export_id`, `company_id`, `company_name`, `requested_by`, `owner_ids: Vec<Uuid>`, `expires_at` | `data_export` | `party`, `notification` |
| `CompanyPurged` | `company_id` | `party` | `weighing`, `inventory`, `finance`, `fiscal`, `auth`, `audit` |
| `PartnerPurged` | `partner_id`, `company_id` | `party` | `weighing`, `audit` |
| `PartnerPaymentAccountChanged` | `company_id`, `company_name`, `partner_id`, `partner_name`, `account_id`, `method: String` (`pix`, `bank_account`, `boleto`, `check`, or `cash`), `change: String` (`added` or `updated`), `primary: bool`, `changed_by: Option<Uuid>` | `party` | `notification` |
| `ProductPurged` | `product_id`, `company_id` | `inventory` | `weighing` |
| `LoginCodeRequested` (sensitive) | `user_id`, `purpose: LoginCodePurpose`, `channel: Channel`, `destination`, `code`, `expires_at` | `auth` | `notification` |
| `TicketStockRequested` | `ticket_id`, `company_id`, `kind: TicketStockKind`, `product_id`, `owner_id: Option<Uuid>`, `counterparty_id: Option<Uuid>`, `harvest_id: Option<Uuid>`, `quantity_grams: i64`, `occurred_at` | `weighing` | `inventory` |
| `TicketStockPosted` | `ticket_id`, `company_id`, `movement_id` | `inventory` | `weighing` |
| `TicketStockRejected` | `ticket_id`, `company_id`, `code` | `inventory` | `weighing` |
| `TicketStockReversalRequested` | `ticket_id`, `company_id`, `movement_id` | `weighing` | `inventory` |
| `TicketStockReversed` | `ticket_id`, `company_id`, `movement_id` | `inventory` | `weighing` |
| `TicketStockReversalRejected` | `ticket_id`, `company_id`, `code` | `inventory` | `weighing` |
| `TicketsAwaitingStockDetected` | `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `ticket_count: i64` | `weighing` | `notification` |
| `MovementRegistered` | `movement_id`, `company_id`, `product_id`, `category: String` (the product's category as stored, e.g., `grain`), `kind: MovementKind`, `transfer_purpose: Option<TransferPurpose>`, `counterparty_id: Option<Uuid>`, `source_ticket_id: Option<Uuid>`, `input_purchase_id: Option<Uuid>`, `purchase_id: Option<Uuid>`, `reverses_id: Option<Uuid>`, `occurred_at`, `changes: Vec<BalanceChange>` (`company_id`, `product_id`, `owner_id: Option<Uuid>`, `harvest_id: Option<Uuid>`, `delta: i64`) | `inventory` | `finance` |
| `PurchaseRegistered` | `purchase_id`, `company_id`, `producer_id`, `product_id`, `harvest_id: Option<Uuid>`, `quantity: i64`, `occurred_at` | `finance` | `inventory` |
| `PurchaseRejected` | `purchase_id`, `company_id`, `code` | `inventory` | `finance` |
| `InputPurchaseRegistered` | `input_purchase_id`, `company_id`, `occurred_at`, `items: Vec<InputPurchaseItem>` (`product_id`, `quantity: i64`, `cost: i64`) | `finance` | `inventory` |
| `CertificateExpiryDetected` | `company_id`, `company_name`, `expires_at`, `days_left: i64` | `fiscal` | `notification` |
| `ActionPerformed` | see above | every module | `audit` |
| `RequestHandled` | see above | `app` | `audit` |
