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
    pub attempts: i32,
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

- An event is **sensitive** (`SENSITIVE = true`, copied to the envelope's `sensitive`) when it carries a secret (`LoginCodeRequested`) or one person's data meant for one recipient (`TicketAwaitingLinkDetected`). A sensitive event is never logged (its `Debug` hides those fields), its payload is cleared when it fails for good, and it is never re-queued (see `crates/shared_kernel/docs/outbox-and-inbox.md`).
- `EventEnvelope::new` generates the id (`Uuid::now_v7()`), sets `occurred_at` to now, copies `request_id` and `actor` from the origin, and serializes the payload. The envelope derives `Serialize`/`Deserialize`: the outbox stores it whole, but for `attempts`, the tries that failed before this one, which `claim` reads from the outbox's column (0 in a new envelope).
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
    pub read_permission: Option<String>,
    pub assistant_connection_id: Option<Uuid>,
}

impl ActionPerformed {
    pub fn new(origin: &impl Origin, action: &str, entity: &str, entity_id: Uuid) -> Self;
    pub fn before(self, state: serde_json::Value) -> Self;
    pub fn after(self, state: serde_json::Value) -> Self;
    pub fn personal_fields<S: Into<String>>(self, paths: impl IntoIterator<Item = S>) -> Self;
    pub fn subject_ids(self, ids: impl IntoIterator<Item = Uuid>) -> Self;
    pub fn read_permission(self, permission: &str) -> Self;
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
    pub assistant_connection_id: Option<Uuid>,
}
```

`ActionPerformed::new` takes `request_id`, `actor`, and `company_id` from the origin; `envelope()` wraps it with its own `request_id` and `actor`.

`read_permission` is the permission a reader of the audit needs to see the record's personal values (see `backend/docs/gateways-and-audit.md`); `None` by `new`. It is optional in the payload: `#[serde(default)]`, and left out of the JSON when `None` (`skip_serializing_if`), so the events stored before it existed decode as `None` and every other record's payload is unchanged.

`assistant_connection_id` is the origin's `Caller::assistant_connection_id`: `ActionPerformed::new` copies it, and `app`'s middleware sets it on `RequestHandled` from the request's `Caller`. Optional in the payload the same way as `read_permission`, so the events stored before it existed decode as `None`.

## Catalog

Every event, its payload, and who publishes and consumes it. Ids are `Uuid`, times `DateTime<Utc>`, contacts and codes `String`.

| Event | Payload | Publisher | Consumers |
|---|---|---|---|
| `UserRegistered` | `user_id`, `email: Option<String>` (`#[serde(default)]`; `None` for a user without e-mail), `phone`, `confirmation_channel: Channel` | `party` | `auth` |
| `EmployeeTerminated` | `company_id`, `employee_id`, `user_id: Option<Uuid>` (the linked account whose access ends; `None` without one), `terminated_on: NaiveDate` | `staff` | `party` |
| `TimeClockReleased` | `company_id`, `employee_id`, `user_id` (the account linked to the employee) | `staff` | `party` |
| `UserConfirmed` | `user_id`, `channel: Option<Channel>` (`#[serde(default)]`; the channel the confirmed `SignUp` code went by; `None` in payloads stored before it existed) | `auth` | `party` |
| `UserRemoved` | `user_id` | `party` | `auth` |
| `UserPurged` | `user_id` | `party` | `auth`, `notification`, `audit`, `data_export` |
| `ContactChangeRequested` | `user_id`, `channel: Channel`, `destination` (the new e-mail or phone) | `party` | `auth` |
| `ContactChangeConfirmed` | `user_id`, `channel: Channel`, `destination` | `auth` | `party` |
| `MemberAdded` | `company_id`, `company_name`, `user_id` | `party` | `notification` |
| `MemberRemoved` | `company_id`, `user_id`, `removed_at` | `party` | `dashboard`, `app` (uploads in parts, time clock) |
| `CompanyRemoved` | `company_id` | `party` | `auth`, `monitoring` |
| `CompanyPurgeRequested` | `purge_request_id`, `company_id`, `user_id`, `channel: Channel`, `destination` (the owner's e-mail or phone) | `party` | `auth` |
| `CompanyPurgeConfirmed` | `purge_request_id`, `user_id` | `auth` | `party` |
| `CompanyPurgeScheduled` | `company_id`, `company_name`, `requested_by`, `purge_at` | `party` | `notification` |
| `CompanyPurgeCanceled` | `company_id`, `company_name`, `canceled_by: Option<Uuid>` | `party` | `notification` |
| `CompanyExportRequested` | `purge_request_id`, `company_id`, `company_name`, `requested_by`, `owner_ids: Vec<Uuid>` | `party` | `data_export` |
| `CompanyExportReady` | `export_id`, `company_id`, `company_name`, `requested_by`, `owner_ids: Vec<Uuid>`, `expires_at`, `owners_can_download: bool` (`false` when missing) | `data_export` | `party`, `notification` |
| `CompanyPurged` | `company_id` | `party` | `weighing`, `inventory`, `finance`, `fiscal`, `auth`, `audit`, `staff`, `procurement`, `tasks`, `farming`, `drying`, `monitoring`, `payroll`, `printable_forms`, `dashboard`, `app` (uploads in parts, outbox) |
| `CompanyAssistantDisabled` | `company_id` | `party` | `auth` |
| `PartnerPurged` | `partner_id`, `company_id` | `party` | `weighing`, `audit`, `staff`, `inventory` |
| `PartnerPaymentAccountChanged` | `company_id`, `company_name`, `partner_id`, `partner_name`, `account_id`, `method: String` (`pix`, `bank_account`, `boleto`, `check`, or `cash`), `change: String` (`added` or `updated`), `primary: bool`, `changed_by: Option<Uuid>` | `party` | `notification` |
| `ProductPurged` | `product_id`, `company_id` | `inventory` | `weighing` |
| `LoginCodeRequested` (sensitive) | `user_id`, `purpose: LoginCodePurpose`, `channel: Channel`, `destination`, `code`, `expires_at` | `auth` | `notification` |
| `TicketStockRequested` | `ticket_id`, `company_id`, `kind: TicketStockKind`, `product_id`, `owner_id: Option<Uuid>`, `counterparty_id: Option<Uuid>`, `harvest_id: Option<Uuid>`, `quantity_grams: i64`, `occurred_at`, `impurity_grams: Option<i64>` (`#[serde(default)]`; an `Entry` ticket's discounts on impurity-marked aliases, `Some` only when > 0; ADR 0046 I-0, D7.3), `without_harvest: bool` (`#[serde(default)]`; "Sem safra" by choice) | `weighing` | `inventory` |
| `TicketStockPosted` | `ticket_id`, `company_id`, `movement_id`, `negative_balance` (`{ harvest_id, quantity }` in grams, < 0, when the posting left the producer's balance below zero; `null`/absent otherwise, ADR 0013), `harvest_id: Option<Uuid>` (`#[serde(default)]`; the harvest of the movement's line, `null` for sem safra and when the ticket was split into more than one exit, one per harvest (ADR 0055 D6), `movement_id` and `negative_balance` then being those of the last exit; absent in events written before it, ADR 0008 §R2), `residue: Option<TicketStockResidue>` (`movement_id`, `product_id`, `quantity_grams`) and `residue_skipped: Option<ResidueSkipped>` (`no_residue_product` / `residue_product_unavailable`), both `#[serde(default)]` and `None` when the ticket had no impurity (ADR 0046 I-0, D7.3) | `inventory` | `weighing` |
| `TicketStockRejected` | `ticket_id`, `company_id`, `code` | `inventory` | `weighing` |
| `TicketStockReversalRequested` | `ticket_id`, `company_id`, `movement_id`, `residue_movement_id: Option<Uuid>` (`#[serde(default)]`; ADR 0046 I-0, D7.4) | `weighing` | `inventory` |
| `TicketStockReversed` | `ticket_id`, `company_id`, `movement_id`, `residue_reversal_id: Option<Uuid>` (`#[serde(default)]`; ADR 0046 I-0, D7.4) | `inventory` | `weighing` |
| `TicketStockReversalRejected` | `ticket_id`, `company_id`, `code`, `title_id?` (the bill that still has money, with `title_has_settlements`) | `inventory` | `weighing` |
| `TicketsAwaitingStockDetected` | `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `ticket_count: i64` | `weighing` | `notification` |
| `TicketAwaitingLinkDetected` (sensitive: the producer's name and code) | `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `ticket_id`, `scale_code`, `second_weighing_at`, `producer_name: Option<String>` (as the scale sent it), `missing_product: Option<MissingProduct>` (`code`, `name: Option<String>`), `missing_producer: Option<MissingProducer>` (`code: Option<String>`; `None` when the ticket has no `Producer` participant), `held: bool` (released in the morning), `owner_to_confirm: bool` (`#[serde(default)]`, `false` when absent; ADR 0046 I-0, D5.3); at least one of the two `missing_*` is `Some`; no expiry. Its `Debug` hides the name and the codes | `weighing` | `notification` |
| `TicketsAwaitingLinkSummarized` | `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `reason: AwaitingSummaryReason` (`catch_up`, `night`, or `ceiling`), `ticket_count: i64` (>= 1), `from`, `to` (earliest and latest `second_weighing_at`), `product_codes: Vec<MissingProduct>` (distinct, at most 10, ordered by code), `product_code_count: i64`, `producer_code_count: i64` (never the codes), `ceiling_window_start: Option<DateTime<Utc>>` (`#[serde(default)]`; the start of the ceiling's hour, `Some` only with `reason` `ceiling`) | `weighing` | `notification` |
| `TicketScaleRemovalToReview` | `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `ticket_id`, `scale_code`, `kind: ScaleReviewKind` (`removal` or `change`, `#[serde(default)]` `removal`) (a deletion or change episode went to review; at most once per ticket in 24 hours) | `weighing` | `notification` |
| `ScaleAutoReversalCapReached` | `company_id`, `scale_id`, `scale_name`, `daily_cap: i64` (an episode went to review for the daily cap; at most once per scale in 24 hours) | `weighing` | `notification` |
| `ScaleAutoReversalsSummarized` | `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `day: NaiveDate` (the previous day, Brasília), `ticket_count: i64` (>= 1), `scale_codes: Vec<String>` (the codes of the tickets reversed automatically that day) | `weighing` | `notification` |
| `MovementRegistered` | `movement_id`, `company_id`, `product_id`, `category: String` (the product's category as stored, e.g., `grain`), `kind: MovementKind`, `transfer_purpose: Option<TransferPurpose>`, `counterparty_id: Option<Uuid>`, `source_ticket_id: Option<Uuid>`, `input_purchase_id: Option<Uuid>`, `purchase_id: Option<Uuid>`, `reverses_id: Option<Uuid>`, `occurred_at`, `changes: Vec<BalanceChange>` (`company_id`, `product_id`, `owner_id: Option<Uuid>`, `harvest_id: Option<Uuid>`, `delta: i64`); each of the following is `#[serde(default)]` and `None` in events written before it (ADR 0046 I-0): `origin: Option<String>` (the movement's origin as stored, R2.7), `grain_debt_action_id: Option<Uuid>`, `price_per_sack: Option<i64>` (cents), `due_on: Option<NaiveDate>`, `residue_of_ticket_id: Option<Uuid>` (D2.3), `reverses_transfer_purpose: Option<TransferPurpose>` (R5.1), `actor_user_id: Option<Uuid>` (R5.4), `covered_quantity: Option<i64>` (grams, EST-18: in an exit from a partner's balance, the part his balance covered, 0 when it was already at or below zero; the rest is grain he has to buy and pays no fee; `None` on every other movement, and then a reader takes the whole quantity) | `inventory` | `finance` |
| `PurchaseRegistered` | `purchase_id`, `company_id`, `producer_id`, `product_id`, `harvest_id: Option<Uuid>`, `quantity: i64`, `occurred_at`, `fiscal_invoice_id: Option<Uuid>` (`#[serde(default)]`, left out without one; the received note the purchase was opened from, #154) | `finance` | `inventory`, `fiscal` |
| `PurchaseRejected` | `purchase_id`, `company_id`, `code` | `inventory` | `finance` |
| `InputReceiptRejected` | `company_id`, `input_purchase_id`, `input_receipt_id`, `code` (the goods of that receipt can never enter the stock, such as a product deleted for good on the way; none of them entered) | `inventory` | `finance` |
| `InputPurchaseRegistered` | `input_purchase_id`, `input_receipt_id: Option<Uuid>` (`#[serde(default)]`; the receipt that brought these goods; `None` when the whole purchase enters at its register, and in older events), `company_id`, `occurred_at`, `items: Vec<InputPurchaseItem>` (`product_id`, `quantity: i64`, `cost: i64`) | `finance` | `inventory` |
| `InputPurchaseOpenedFromNote` | `input_purchase_id`, `company_id`, `fiscal_invoice_id` (the received note the purchase of supplies was opened from, #184; moves no stock) | `finance` | `fiscal`, from slice 4 of #184 on |
| `WithholdingTaxPaymentChanged` | `company_id`, `tax_id`, `tax_name`, `previous_payee_id`, `previous_payee_name: Option<String>`, `payee_id`, `payee_name: Option<String>` (a name is `None` when `PartnerDirectory` no longer finds the partner), `previous_due_day: i16`, `due_day: i16`, `changed_by: Option<Uuid>`, `previous_due_day_adjustment: Option<String>` and `due_day_adjustment: Option<String>` (`#[serde(default)]`; `none` or `previous_business_day`, the tax's rule for a due day without bank service, before and after; `None` only in payloads stored before they existed, read as an unchanged adjustment) | `finance` | `notification` |
| `WithholdingCompetenceStale` | `company_id`, `purchase_ids: Vec<Uuid>` (at most `WithholdingCompetenceStale::MAX_PURCHASES` = 500; a larger set is split into several events), `cause: String` (`document`, `fiscal_note`, or `apply_busy`; the list is `WithholdingCompetenceStale::CAUSES`), `requested_by: Option<Uuid>` (the user behind the trigger; `None` for the system or an integration key), `request_id: Option<Uuid>`, `replay: bool` (`#[serde(default)]`; `true` when it defers a replayed `FiscalNoteChanged`, so the subscriber only marks `awaiting_recompute` or `competence_only` and never moves money; `false` otherwise and in payloads stored before it existed): the withholding competence of these purchases was not resolved in the triggering transaction and must be resolved again. After 10 failed attempts the dispatcher dead-letters it; the purchases keep their stored month, and the recovery is to requeue the event or to run the owner route (ADR 0028 Delta 1 §1, Delta 2 §2) | `finance` | `finance` |
| `PurchaseRequestExpenseChanged` | `company_id`, `purchase_request_id`, `origin: String` (`input_purchase` or `title`), `origin_id`, `amount: i64` (cents), `recorded: bool` (`false` when the expense was undone) | `finance` | `procurement` |
| `HarvestClosed` | `closing_id`, `company_id`, `harvest_id`, `occurred_at`, `surplus: Vec<HarvestSurplus>` (`product_id`, `quantity: i64`, `ticket_ids: Vec<Uuid>`) | `finance` | `inventory` |
| `HarvestSurplusRecorded` | `closing_id`, `company_id`, `harvest_id`, `movements: Vec<HarvestSurplusMovement>` (`product_id`, `movement_id`), `ticket_ids: Vec<Uuid>` | `inventory` | `finance`, `weighing` |
| `HarvestSurplusRejected` | `closing_id`, `company_id`, `code` | `inventory` | `finance` |
| `EmployeeSalaryLaunchRequested` | `company_id`, `launch_id`, `partner_id`, `reference_month: NaiveDate` (1st of the month), `amount: i64` (cents), `due_on: NaiveDate`, `category_id` | `staff` | `finance` |
| `EmployeeSalaryLaunchWithdrawn` | `company_id`, `launch_id`, `reason: String` (`terminated`, `removed` or `stopped`) | `staff` | `finance` |
| `ScheduledSalaryRegistered` | `company_id`, `launch_id`, `employee_payment_id`, `title_id` | `finance` | `staff` |
| `ScheduledSalaryRejected` | `company_id`, `launch_id`, `code: String` (`partner_not_employee`, `not_found`, `category_kind_mismatch`, `invalid`, `period_closed`: the reference month is closed, asked again every day; `salary_deductions_exceed`; `another_salary_paid`: another automatic Salário of that person and month has a payment; `other_record_salary`: another one is registered and open; `paid_by_hand`: a registered manual Salário of that month exists, staff withdraws the month) | `finance` | `staff` |
| `ScheduledSalaryCanceled` | `company_id`, `launch_id` | `finance` | `staff` |
| `ScheduledSalaryCancelRefused` | `company_id`, `launch_id`, `code: String` (`title_has_settlements`, `period_closed`) | `finance` | `staff` |
| `ScheduledSalarySettled` | `company_id`, `launch_id`, `employee_payment_id`, `title_id`, `settled_on: NaiveDate` (date of the settlement that completed it); published in the same transaction as any commit that leaves the payable of a registered `scheduled_salary` payment fully settled when it was not at load; a reversal publishes nothing, a re-settlement publishes again | `finance` | `staff` |
| `ScheduledSalaryReplacedByManual` | `company_id`, `launch_id`, `employee_payment_id` (the canceled scheduled payment), `manual_payment_id`; published in the same transaction as the manual Salário registration that canceled an unsettled scheduled launch of the same employee and reference month, once per canceled launch | `finance` | `staff` |
| `EmployeeSalaryLaunchAmountChanged` | `company_id`, `launch_id`, `change_id`, `amount: i64` (cents): set the launched month's payment and payable to `amount`, after a raise from a start reference month (ADR 0015 C1-S3) | `staff` | `finance` |
| `ScheduledSalaryAmountChanged` | `company_id`, `launch_id`, `change_id`, `amount: i64` (cents): done, or the launch already had that amount | `finance` | `staff` |
| `ScheduledSalaryAmountChangeRefused` | `company_id`, `launch_id`, `change_id`, `code: String` (`title_has_settlements`, `payment_canceled`, `period_closed`, `not_found`): nothing changed | `finance` | `staff` |
| `FieldApplicationStockRequested` | `application_id`, `company_id`, `harvest_id`, `occurred_at`, `items: Vec<FieldApplicationItem>` (`product_id`, `quantity: i64`) | `farming` | `inventory` |
| `FieldApplicationStockPosted` | `application_id`, `company_id`, `items: Vec<FieldApplicationItemCost>` (`product_id`, `movement_id`, `cost: i64`) | `inventory` | `farming` |
| `FieldApplicationStockRejected` | `application_id`, `company_id`, `code`, `product_id: Option<Uuid>` | `inventory` | `farming` |
| `FieldApplicationReversalRequested` | `application_id`, `company_id` | `farming` | `inventory` |
| `FieldApplicationStockReversed` | `application_id`, `company_id` | `inventory` | `farming` |
| `FieldApplicationReversalRejected` | `application_id`, `company_id`, `code` | `inventory` | `farming` |
| `AccountPeriodClosed` | `company_id`, `account_id`, `month: NaiveDate` (the 1st of the closed month), `close_id` (the `finance.account_period_closes` row), `occurred_at` (ADR 0045 D11) | `finance` | none yet |
| `AccountPeriodReopened` | `company_id`, `account_id`, `months: Vec<NaiveDate>` (the 1st of each month of the account reopened), `company_months: Vec<NaiveDate>` (the company months reopened in the same commit, empty when none), `reopened_by` (the owner's user id), `reason: String` (trimmed, 10 to 5,000 characters; a personal field, never logged: its `Debug` hides it), `occurred_at` (ADR 0045 D11), `account_name: Option<String>` (`#[serde(default)]`; the account's name, filled by `finance` (S1-C) when it publishes, for the notice; `None` only in payloads stored before it existed) | `finance` | `notification` |
| `CertificateExpiryDetected` | `company_id`, `company_name`, `expires_at`, `days_left: i64` | `fiscal` | `notification` |
| `FiscalNoteChanged` | `number: Option<i64>` (the note's number; `None` in older events), `homologation: bool` (false in older events), `company_id`, `invoice_id`, `access_key: Option<String>` (`None` for an issued note before authorization), `direction: String` (`issued` or `received`), `status: String` (`active`: an issued note `authorized` or a received note not removed; `inactive`: `processing`, `rejected`, `denied`, `canceled`, or removed; `purged`: the note is gone), `operation: Option<String>` (`sale`, `purchase`, `freight`, `input_purchase`, or `title` for a note linked to a manual account), `operation_id: Option<Uuid>` (the title's id when `title`), `version: i64` (`fiscal.invoices.version` after the write's bump; a purge carries `version + 1`), `issued_on: Option<NaiveDate>` (`#[serde(default)]`; `fiscal.invoices.issued_on`; `None` only in payloads stored before it existed), `replay: bool` (`#[serde(default)]`; `true` only from the startup snapshot job `publish_snapshots`, `false` from every write and in payloads stored before it existed). A replay changes the projection but is never a reason to move a competence (ADR 0028 Delta 1 §5, Delta 2 §6). The lists are `FiscalNoteChanged::DIRECTIONS`, `STATUSES` and `OPERATIONS` (ADR 0016 Decision 6, ADR 0018 Amendment 2 M5, ADR 0028 D6) | `fiscal` | `finance` (the `fiscal_notes` projection, upserted only when `source_version < version`) |
| `DailyReportReady` | `company_id`, `company_name`, `date: NaiveDate`, `recipient_ids: Vec<Uuid>`, `inspected_by: Vec<String>`, `areas: Vec<DailyReportArea>` (`name`, `sectors: Vec<DailyReportSector>`: `name`, `score_tenths: i64`, `findings: Vec<DailyReportFinding>`: `point: Option<String>`, `situation: String`, `text`, `task: Option<DailyReportTask>` (`number: i64`, `title`, `responsible_names: Vec<String>`, `deadline: Option<NaiveDate>`, `status: String`)), `not_visited: Vec<String>`, `routines_not_done: i64`, `overdue_tasks: i64` (see `crates/tasks/docs/integration.md`) | `tasks` | `notification` |
| `ActionPerformed` | see above | every module | `audit` |
| `RequestHandled` | see above | `app` | `audit` |

- `PurchaseApprovalRequested` and `PurchaseApprovalDecided` (`procurement`) are retired: nothing publishes them since the approval's notices are only in the bell (user, 2026-12-29, BAL-52), and nothing ever subscribed to them. A row an earlier version wrote stays in the outbox, untouched, because the dispatcher only takes the types that have a subscriber. Their names aren't used again.
- `UserRegistered.email` was a `String` until accounts without e-mail; it became `Option<String>`. That changes a field's type, which `backend/docs/events-and-queries.md` doesn't allow. It is accepted here because every payload already stored holds a string, which still decodes into the `Option`, and production only rolls forward.
