# Events and queries between modules

## Events

Changes reach other modules through events, saved in a transactional outbox in Postgres and delivered by `app`. An event is never lost and never sent for a change that was rolled back; only a purged company's events that nobody will deliver are deleted (see `app/docs/outbox-dispatcher.md`).

- Event structs live in `shared_kernel`, named in the past tense (`PartnerPurged`), with simple payloads (ids, text, numbers, dates, kernel enums), never entities. A new event also goes into the catalog in `crates/shared_kernel/docs/events.md`.
- **Publishing:** the usecase builds `EventEnvelope::new(actor, &PartnerPurged { .. })` and hands it, with the `ActionPerformed`, to the repository write method, which saves the change and calls the kernel's `outbox::enqueue` in the same transaction.
- **Subscribing:** a subscriber in `infra/events/` implements the kernel's `EventSubscriber` for one event type, decodes the payload, and calls a usecase of its own module with `Actor::system(event.request_id, company_id)` or `Caller::system(event.request_id)`.
- **Idempotency:** delivery is at least once. The usecase's `Request` carries an `InboxEntry`, and its repository write method calls the kernel's `inbox::record` in the same transaction as the change; if the event was already recorded, it writes nothing else.
- Events don't arrive in order. When order matters, compare the event's `occurred_at` with what is stored.
- **Sensitive events** carry a secret (`LoginCodeRequested`, with a login code) or one person's data meant for one recipient (`TicketAwaitingLinkDetected`, with a producer's name and code). They never go to a log, their payload is cleared when they fail for good, and they are never re-queued. Subscribers ignore an event whose secret has expired; an event without an expiry (`TicketAwaitingLinkDetected`) is never skipped for age.
- **Payloads only grow.** A published event may still be in the outbox when a new version starts, so a payload only gains fields, as `Option` or with `#[serde(default)]`. A field is never renamed or removed, nor its type changed; a breaking change is a new event type, and the old one keeps its subscribers until none of it is left in the outbox.

## Queries between modules

A module reads another module's data only through a port:

1. The consumer declares an `#[async_trait]` trait in `application/ports/`, named after what it needs, returning `Result<_, UseCaseError>`, and exports it in `lib.rs`.
2. The provider offers read-only functions in `application/queries/`, exported in `lib.rs`. They take the pool and an explicit `company_id`, and return DTOs (`PartnerSummary`), never entities. The exception is the custom dashboard (ADR 0030 D3): the queries it reads take the evaluation's connection, never the pool, so every card shows the same moment; each runs one read-only statement and never begins, commits, locks or sets a `statement_timeout`. The other is "Não lançar" (#150): `inventory::hold_manual_exit` and `weighing::find_ticket_covered_by_movement` take the connection of the write that asks, so the check is made under the exit's lock and never waits for a second connection of the pool.
3. `app` implements the trait with an adapter that calls the provider's query. Tests use a fake from `application/ports/fakes/`.

The port `weighing` declares in `application/ports/partner_directory.rs`:

```rust
#[async_trait]
pub trait PartnerDirectory: Send + Sync {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError>;
    async fn names(&self, company_id: Uuid, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
```

- Ports only read. Anything that changes another module's state goes through an event.
- Methods take lists of ids, never one call per row.
- The provider always filters by the `company_id` it receives.
- Before saving a reference to another module (`partner_id`, `product_id`), the usecase checks it through the port and returns `UseCaseError::NotFound` if it doesn't exist in the company.
