# Usecases and deletion

## Usecases

One file per usecase (`usecases/person/get.rs`), with these items in this order:

1. `<Action><Entity>Request`: the data the usecase receives.
2. `<Action><Entity>Response`: the result in `data`; `list` responses also have `meta` (see `docs/http.md`, Pagination).
3. `<Action><Entity>UseCase`: holds the repositories, ports, and gateways it uses.
4. Its `impl`, with `new(...)`, which only stores the dependencies, and `handle(...)`, which holds all the logic.
5. `#[cfg(test)] mod tests`, using the fakes. Usecase tests never touch the database.

```rust
pub struct GetPersonRequest {
    pub id: Uuid,
}

pub struct GetPersonResponse {
    pub data: Person,
}

pub struct GetPersonUseCase {
    person_repository: Arc<dyn PersonRepository>,
}

impl GetPersonUseCase {
    pub fn new(person_repository: Arc<dyn PersonRepository>) -> Self {
        Self { person_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPersonRequest,
    ) -> Result<GetPersonResponse, UseCaseError> {
        actor.require("person:read")?;

        let person = self
            .person_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("person"))?;

        Ok(GetPersonResponse { data: person })
    }
}
```

- Names use the entity in the singular (`GetPartnerUseCase`), except `list` (`ListPartnersUseCase`). Other usecases follow the same pattern (`RemoveAllSessionsUseCase`); the module's `CLAUDE.md` names them.
- `data` holds the entity acted on: the entity for `get`, `register`, and `update`; `Vec<Entity>` for `list`; the entity with `deleted_at` set for `remove`; the entity as it was before deletion for `purge`.
- Who is calling is never in the `Request`: it is the first argument of `handle`. Usecases on a company's data receive `&Actor`; the others (sign-up, login, the user's own profile, creating a company, listing the user's companies) receive `&Caller`. Both carry the `request_id` and the caller, which events and audit records need.

## Deletion

- `remove` is a soft delete (sets `deleted_at`); `purge` is a hard `DELETE`, irreversible, unless the module's docs make it a soft delete (a `farming` plantio, `crates/farming/docs/fields-and-plantings.md`).
- `get` and `list` ignore removed records, unless the module's `CLAUDE.md` says otherwise.
- Uniqueness ignores removed records: use a partial unique index (`CREATE UNIQUE INDEX ... WHERE deleted_at IS NULL`).
