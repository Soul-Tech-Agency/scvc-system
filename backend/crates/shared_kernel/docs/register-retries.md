# Retries of a register

The same request sent again with the same `Idempotency-Key` answers the record the first one saved, and saves nothing. The kernel has the extractor, the SQL and the flow; each module has its own table and decides what a replay shows.

## Pieces

```rust
pub struct IdempotentJson<T>(pub T, pub Option<RequestKey>); // http
pub struct IdempotentRequest(pub Option<RequestKey>); // http, for a route whose body may differ between retries

pub mod idempotency {
    pub const CLAIMED: &str;
    pub struct RequestKey { pub key: Uuid, pub request_hash: String }
    pub struct Attempt { pub company_id: Uuid, pub caller_kind: &'static str, pub caller_id: Uuid, pub key: Uuid, pub request_hash: String }
    pub struct Stored { pub request_hash: String, pub record_id: Uuid }
    pub enum Outcome<T> { Saved(T), Replayed(Uuid) }
    pub fn key_reused() -> UseCaseError; // 422 `idempotency_key_reused`
    pub fn record_removed() -> UseCaseError; // 422 `idempotency_record_removed`

    impl Attempt { pub fn new(actor: &Actor, request: RequestKey) -> Result<Self, UseCaseError>; }

    pub async fn once<'a, T, Found>(
        attempt: Option<&'a Attempt>,
        find: impl Fn(&'a Attempt) -> Found,
        write: impl Future<Output = Result<T, UseCaseError>>,
    ) -> Result<Outcome<T>, UseCaseError>
    where Found: Future<Output = Result<Option<Stored>, RepositoryError>>;

    // feature postgres
    pub async fn find(conn: &mut PgConnection, table: &'static str, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;
    pub async fn claim(conn: &mut PgConnection, table: &'static str, attempt: &Attempt, record_id: Uuid) -> Result<(), RepositoryError>;
    pub async fn sweep(conn: &mut PgConnection, table: &'static str) -> Result<u64, RepositoryError>;
}
```

- `IdempotentJson` reads the body as `ApiJson` does. Without the header the key is `None` and nothing else changes; a header that isn't a UUID, or more than one header, is 400 `bad_request`. `request_hash` is the lowercase hex SHA-256 of the method, the path and the JSON with its keys sorted at every level, so the order of the keys and the spaces don't matter.
- `IdempotentRequest` reads only the header, with the same 400s; its hash is of the method and the path, never of the body. Only a route whose body may differ between the retries of one request uses it: the time clock's `register_own` reads `last_punch_id` in the body, and leaves it out of the hash.
- An `Attempt` is a key within its company and caller (`user` or `integration`, and its id): the same key of another company, user or integration key is independent. `System` and an anonymous caller have no attempts.

## The table of each module

Created by the module's own migration, with these columns. `table` is a constant, `"<module>.write_idempotency"`, checked like the inbox's.

```sql
CREATE TABLE <module>.write_idempotency (
  company_id   UUID NOT NULL,
  caller_kind  TEXT NOT NULL CHECK (caller_kind IN ('user', 'integration')),
  caller_id    UUID NOT NULL,
  key          UUID NOT NULL,
  request_hash TEXT NOT NULL CHECK (request_hash ~ '^[0-9a-f]{64}$'),
  record_id    UUID NOT NULL,
  created_at   TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (company_id, caller_kind, caller_id, key)
);
CREATE INDEX write_idempotency_created_idx ON <module>.write_idempotency (created_at);
```

- **Life:** 7 days. The module calls `sweep` in a daily job; it deletes the older keys of every company. After that, the same key saves a new record.
- **Known limit:** the wait of `claim` has no `lock_timeout` of its own, so while a slow register runs, each retry of it holds a pool connection until it ends.
- **Company purge:** the module's purge of a company deletes its rows here too.

## Rules

1. The usecase checks every permission **before** `once`: a replay answers without running `write`, so a permission checked inside `write` would not protect it.
2. `once` looks the key up before any business rule, which the first request may have made impossible to pass again. So the business rules go inside `write`.
3. `write` calls `claim` as the first statement of the transaction that saves the record, with the id the record will have. A second request with the same key waits there, holding no other lock: if the first commits, it gets `RepositoryError::Conflict(CLAIMED)`; if the first rolls back, it saves.
4. A usecase that tries again on a conflict lets `Conflict(CLAIMED)` through, so it reaches `once`.
5. On any error of `write`, `once` looks the key up again and replays what it finds. If it finds nothing, or that lookup fails, it returns the original error.
6. A key found with another `request_hash`, in either lookup, is 422 `idempotency_key_reused` ("O registro anterior já foi salvo. Confira na lista antes de registrar outro."), never the conflict.
7. `Outcome::Replayed` carries only the record's id. The module loads the record and shows only what the creation shows to that caller; it also decides what to answer when the record was removed since. A replay answers 200, and a new record 201.
8. The OpenAPI of each route that uses `IdempotentJson` or `IdempotentRequest` documents the optional `Idempotency-Key` header, the 200 of a replay beside the 201, and the 422 `idempotency_key_reused`.
