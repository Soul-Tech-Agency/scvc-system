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

pub enum AssistantReach {
    Member,
    Only(BTreeSet<String>),
}

pub struct Actor {
    caller: Caller,
    company_id: Uuid,
    owner: bool,
    permissions: BTreeSet<String>,
    reach: Option<AssistantReach>,
}

impl Actor {
    pub fn user(request_id: Option<Uuid>, user_id: Uuid, company_id: Uuid, owner: bool, permissions: BTreeSet<String>) -> Self;
    pub fn integration(request_id: Option<Uuid>, key_id: Uuid, company_id: Uuid, permissions: BTreeSet<String>) -> Self;
    pub fn assistant(request_id: Option<Uuid>, user_id: Uuid, company_id: Uuid, owner: bool, effective_permissions: BTreeSet<String>, reach: AssistantReach, connection_id: Uuid) -> Self;
    pub fn system(request_id: Option<Uuid>, company_id: Uuid) -> Self;
    pub fn with_assistant_connection(self, connection_id: Uuid) -> Self;
    pub fn caller(&self) -> &Caller;
    pub fn company_id(&self) -> Uuid;
    pub fn user_id(&self) -> Option<Uuid>;
    pub fn is_owner(&self) -> bool;
    pub fn has(&self, permission: &str) -> bool;
    pub fn hides_pay(&self) -> bool;
    pub fn scope_allows(&self, permission: &str) -> bool;
    pub fn require(&self, permission: &'static str) -> Result<(), UseCaseError>;
    pub fn require_owner(&self) -> Result<(), UseCaseError>;
    pub fn require_pay_to_open(&self, before: Option<&BTreeSet<Permission>>, after: &BTreeSet<Permission>) -> Result<(), UseCaseError>;
}

pub trait Origin {
    fn caller(&self) -> &Caller;
    fn company(&self) -> Option<Uuid>;
}
```

- `is_owner` is true for owners and `System`. `has` is true for owners, `System`, the permissions in the list, and those a permission in the list implies (`IMPLIED_PERMISSIONS`: `camera:watch` implies `camera:read`, Q163, `movement:create` implies `stock_entry_exit:create`, and the pairs of the pay, #158, less what the bills without the pay don't open until slices 2 to 4; see Implied permissions in `backend/docs/authorization.md`). The implied ones are derived once, when `Actor::user` or `Actor::integration` builds the actor (the actor carries the effective list), and never added to the stored list. `Actor::assistant` takes a list already derived and cut by `app` (ADR 0033 D17.3) and does not derive again.
- `hides_pay` says whether each person's pay stays hidden from the actor ("Ver o salário de cada pessoa", #158): they have `title:read` and not `salary:read` (nobody, until the bills without the pay open: Implied permissions in `backend/docs/authorization.md`). Every place that shows an employee's payment beside other money asks it, and never asks for `title_without_salary:read`, which the owner and `System` have too. It is always false for an assistant, whose own filter (`backend/mcp`) finds the payroll by the ids that a hidden line no longer has, and for who sees Baixas, Lançamentos or Auditoria without Contas a pagar.
- `require_pay_to_open` is for who saves a member's or a key's permissions (`before` is `None` for a new one), after the check that they hold what they give. It returns `ForbiddenBecause` when the new list shows each person's pay, the previous one didn't, and the actor doesn't see it. A list shows it with `salary:read`, or without `title:read` and with one of `PAY_BESIDE_THE_BILLS`: the entries, the baixas, the history, and the changes that answer the saved bill, entry, baixa or employee payment, where `hides_pay` hides nothing. A previous list that showed one record at a time (Excluir of Baixas, for example) gains none of `PAY_LISTS` (Ver of Lançamentos, Baixas or Auditoria) from who doesn't see the pay; one that already had any of the three may gain the others. The actor is judged by the same rule and not by `hides_pay`: who sees one record at a time gives none of the three, and the owner and who has `salary:read` or any of the three go on giving what they have. A new permission that shows a bill, an entry or a baixa goes in that list. A list saved before isn't checked again.
- `scope_allows` says whether the way the user came in lets a permission through, whether or not he holds it. A right that comes from being someone and not from a permission (the responsible's right to the prices of his task, ADR 0054 D4) needs both the right and `scope_allows` for each permission the right stands in for. The rights that `tasks` already grants to a responsible don't check it yet. It is true for a user in person and for a connection that follows its member (`AssistantReach::Member`, the `full` scope); for a narrowed connection (`AssistantReach::Only`), only for the codes of its scope; false for an integration, for `System`, and for an actor that got its connection from `with_assistant_connection`, whose reach isn't known. It never grants anything: `has` and `require` don't read it.
- `require` returns `UseCaseError::Forbidden(permission)`, and `require_owner` returns `Forbidden("owner")`. `require_user` returns `Unauthenticated` for an anonymous caller and `Forbidden("user")` for an integration or `System`.
- `assistant_connection_id` is the assistant (MCP) connection a request came through (see `docs/adr/0001-mcp-server.md`, Decision 5); `None` from every constructor but `Actor::assistant`. `app`'s authentication layer builds the assistant's actor with `Actor::assistant`, which sets it on its `Caller`; `Caller::with_assistant_connection` sets it on a `Caller`, and `Actor::with_assistant_connection` on an existing actor's `Caller`. It changes no permission check.
- `Origin` is implemented by `Caller` (no company) and `Actor` (its company). `EventEnvelope::new` and `ActionPerformed::new` take either one.
- Tests build actors with these constructors, e.g., `Actor::user(None, user_id, company_id, true, BTreeSet::new())` for an owner.

`AssistantConfirmation(Uuid)` is the confirmation an assistant write runs under; `app`'s confirmation gate sets it as a request extension, and a handler may read it (`Option<Extension<AssistantConfirmation>>`), as the stock batch does for its audit `batch_id` (ADR 0031 D6).
