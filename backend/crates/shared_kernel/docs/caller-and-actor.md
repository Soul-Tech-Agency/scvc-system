# Caller and Actor

`app` builds them for every request; subscribers and jobs build the `System` ones.

```rust
pub enum CallerKind {
    Anonymous,
    User(Uuid),
    Integration(Uuid),
    System,
}

pub struct Caller {
    request_id: Option<Uuid>,
    kind: CallerKind,
    assistant_connection_id: Option<Uuid>,
}

impl Caller {
    pub fn new(request_id: Option<Uuid>, kind: CallerKind) -> Self;
    pub fn system(request_id: Option<Uuid>) -> Self;
    pub fn request_id(&self) -> Option<Uuid>;
    pub fn kind(&self) -> &CallerKind;
    pub fn with_assistant_connection(self, connection_id: Uuid) -> Self;
    pub fn assistant_connection_id(&self) -> Option<Uuid>;
    pub fn user_id(&self) -> Option<Uuid>;
    pub fn require_user(&self) -> Result<Uuid, UseCaseError>;
}

pub struct Actor {
    caller: Caller,
    company_id: Uuid,
    owner: bool,
    permissions: BTreeSet<String>,
}

impl Actor {
    pub fn user(request_id: Option<Uuid>, user_id: Uuid, company_id: Uuid, owner: bool, permissions: BTreeSet<String>) -> Self;
    pub fn integration(request_id: Option<Uuid>, key_id: Uuid, company_id: Uuid, permissions: BTreeSet<String>) -> Self;
    pub fn assistant(request_id: Option<Uuid>, user_id: Uuid, company_id: Uuid, owner: bool, effective_permissions: BTreeSet<String>, connection_id: Uuid) -> Self;
    pub fn system(request_id: Option<Uuid>, company_id: Uuid) -> Self;
    pub fn with_assistant_connection(self, connection_id: Uuid) -> Self;
    pub fn caller(&self) -> &Caller;
    pub fn company_id(&self) -> Uuid;
    pub fn user_id(&self) -> Option<Uuid>;
    pub fn is_owner(&self) -> bool;
    pub fn has(&self, permission: &str) -> bool;
    pub fn require(&self, permission: &'static str) -> Result<(), UseCaseError>;
    pub fn require_owner(&self) -> Result<(), UseCaseError>;
}

pub trait Origin {
    fn caller(&self) -> &Caller;
    fn company(&self) -> Option<Uuid>;
}
```

- `is_owner` is true for owners and `System`. `has` is true for owners, `System`, the permissions in the list, and those a permission in the list implies (`IMPLIED_PERMISSIONS`: `camera:watch` implies `camera:read`, Q163; `printable_form:issue` implies `printable_form:read`, ADR 0035; see Implied permissions in `backend/docs/authorization.md`). The implied ones are derived once, when `Actor::user` or `Actor::integration` builds the actor (the actor carries the effective list), and never added to the stored list. `Actor::assistant` takes a list already derived and cut by `app` (ADR 0033 D17.3) and does not derive again.
- `require` returns `UseCaseError::Forbidden(permission)`, and `require_owner` returns `Forbidden("owner")`. `require_user` returns `Unauthenticated` for an anonymous caller and `Forbidden("user")` for an integration or `System`.
- `assistant_connection_id` is the assistant (MCP) connection a request came through (see `docs/adr/0001-mcp-server.md`, Decision 5); `None` from every constructor but `Actor::assistant`. `app`'s authentication layer builds the assistant's actor with `Actor::assistant`, which sets it on its `Caller`; `Caller::with_assistant_connection` sets it on a `Caller`, and `Actor::with_assistant_connection` on an existing actor's `Caller`. It changes no permission check.
- `Origin` is implemented by `Caller` (no company) and `Actor` (its company). `EventEnvelope::new` and `ActionPerformed::new` take either one.
- Tests build actors with these constructors, e.g., `Actor::user(None, user_id, company_id, true, BTreeSet::new())` for an owner.

`AssistantConfirmation(Uuid)` is the confirmation an assistant write runs under; `app`'s confirmation gate sets it as a request extension, and a handler may read it (`Option<Extension<AssistantConfirmation>>`), as the stock batch does for its audit `batch_id` (ADR 0031 D6).
