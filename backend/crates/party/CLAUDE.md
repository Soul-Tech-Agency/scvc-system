# Module: party

The system's organizational structure: users, companies, members (with roles and permissions), partners, and partner types.

**Not this module's responsibility:**
- Login, access codes, and sessions: `auth` module
- Sending e-mail and WhatsApp messages: `notification` module
- Data specific to a partner type (a driver's license, a carrier's license plates): lives in the module that uses that data, referencing the `partner_id`

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Usuário | `User` |
| Empresa | `Company` |
| Tipo de empresa (fazenda, cerealista) | `CompanyKind` (shared_kernel) |
| Membro | `Member` |
| Dono | `Role::Owner` |
| Restringido | `Role::Restricted` |
| Permissão | `Permission` |
| Parceiro | `Partner` |
| Tipo de parceiro | `PartnerType` (shared_kernel) |
| Documento (CPF ou CNPJ) | `Document` (shared_kernel) |
| CNPJ/CPF e inscrição de um parceiro ("CNPJs e inscrições"; "CNPJ/CPF da nota" nas operações) | `PartnerEstablishment` |
| CNPJ/CPF principal | `PartnerEstablishment.main` |
| Troca de e-mail ou telefone | `ContactChange` |
| Pedido para apagar a empresa | `CompanyPurgeRequest` |

## Entities

### User

A person who accesses the system. Can be an individual (CPF) or a legal entity (CNPJ), e.g., a contractor hired as a legal entity (PJ). There is no password: access is through a code sent by e-mail or WhatsApp, handled by the `auth` module.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| name | `String` | required, cannot be empty |
| email | `Email` | required; unique among users |
| phone | `Phone` | required; unique among users |
| document | `Document` | required; CPF or CNPJ; unique among users |
| confirmed_at | `Option<DateTime<Utc>>` | set when the user confirms the sign-up code (event `UserConfirmed`); `None` while unconfirmed |
| email_verified_at | `Option<DateTime<Utc>>` | when the current e-mail was last proved to be the user's; `None` while never proved (see Verified contacts) |
| phone_verified_at | `Option<DateTime<Utc>>` | the same for the current phone |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Unconfirmed users:** they can't log in, be members, or create companies. A daily job (`purge_unconfirmed`) purges the users not confirmed within 24 hours, which frees their e-mail, phone, and document.

### ContactChange

A user's request to change their e-mail or phone, waiting for the code sent to the new contact (see Contact change).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| user_id | `Uuid` | one pending change per user and `channel` |
| channel | `Channel` (shared_kernel) | `Email` for a new e-mail, `WhatsApp` for a new phone; also where the code goes |
| destination | `String` | the new e-mail or phone, normalized with the kernel's `Email` or `Phone`; personal data |
| created_at | `DateTime<Utc>` | set in `new` |

### Company

Aggregate: loaded and saved together with its members (see Concurrency).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| name | `String` | required, cannot be empty, and cannot hold control characters such as line breaks (`DomainError::Invalid` on `name`, "Informe o nome.") |
| document | `Document` | required; CPF or CNPJ; unique in the system; cannot be changed after creation |
| kind | `CompanyKind` | required; cannot be changed after creation; decides which modules the company uses (see Company kinds in `backend/CLAUDE.md`) |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Invariant:** every company has at least one member with the `Owner` role.

### CompanyPurgeRequest

An owner's request to purge the company (see Purging a company).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | at most one request `AwaitingCode`, `Scheduled`, or `Exporting` per company |
| requested_by | `Uuid` | the owner who asked; the one who gets the .zip |
| channel | `Channel` (shared_kernel) | where the confirmation code goes: the owner's e-mail or WhatsApp |
| status | `CompanyPurgeStatus` | `AwaitingCode`, `Scheduled`, `Canceled`, or `Exporting` |
| purge_at | `Option<DateTime<Utc>>` | set when it becomes `Scheduled`: 24 hours after the confirmation |
| canceled_by | `Option<Uuid>` | the owner who canceled it; `None` for a request not canceled, or canceled because whoever asked is no longer an owner |
| created_at | `DateTime<Utc>` | set in `new` |

### Member

The link between a user and a company. Exists only inside a `Company`. Every member is a user, and a user can be a member of several companies.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| user_id | `Uuid` | a user can be a member of the same company only once |
| role | `Role` | `Owner` or `Restricted` |
| permissions | `Vec<Permission>` | only for `Restricted`; empty for `Owner`, which has all of them |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Partner

A person or company the company does business with. Belongs to a company.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required, cannot be empty |
| normalized_name | `String` | derived from `name`, used only for searching: lowercase, accents removed (Unicode NFD, dropping combining marks), punctuation removed, spaces trimmed and collapsed |
| phone | `Phone` | required; one per partner, not per establishment |
| types | `Vec<PartnerType>` | at least one type; no duplicates |
| establishments | `Vec<PartnerEstablishment>` | with #28, not built yet (see A partner's several CNPJs): at least one, exactly one of them `main`; the partner's `document`, `state_registration`, and `address` are his main establishment's |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### PartnerEstablishment

One of a partner's documents with its own note data (see A partner's several CNPJs). Exists only inside a `Partner`, saved with it. Chega com o #28 — ainda não construído.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new`; what operations in other modules reference |
| partner_id | `Uuid` | |
| document | `Document` | required; CPF or CNPJ; the same root as the partner's other establishments (see A partner's several CNPJs) |
| state_registration | `Option<String>` | the inscrição estadual: digits only, or `ISENTO`; needed on the notes the company issues to it, when it has one |
| legal_name | `String` | the razão social or the person's name on the note; required, cannot be empty; defaults to the partner's `name` |
| address | `Option<Address>` (shared_kernel) | needed on the notes the company issues to it |
| main | `bool` | exactly one per partner among those not removed |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set when it is removed |

### Value objects

- `Role`: `Owner` or `Restricted`. Stored as `owner` / `restricted`.
- `CompanyPurgeStatus`: `AwaitingCode`, `Scheduled`, `Canceled`, or `Exporting`. Stored as `awaiting_code` / `scheduled` / `canceled` / `exporting`.
- `Permission`: from `shared_kernel`; only permissions in the catalog `app` builds can be granted.
- A permission of a module that doesn't serve the company's kind (e.g., `scale:*` or `ticket:*` in a `Farm`) is refused when granted, in member `register` and `update` (decided 2026-11-22, board question 36: `DomainError::Rule` with code `permission_not_for_company_kind`, "Esta permissão não se aplica a este tipo de empresa.", approved). The catalog `app` builds tells, for each permission, the `COMPANY_KINDS` of its module. Such permissions already stored are kept and ignored, like permissions out of the catalog, and an `update` that resends them is accepted (decided 2026-11-22); only permissions newly granted are checked.
- A stored permission no longer in the catalog is ignored on load (a warning is logged) and never deleted (confirmed by the user 2026-11-22, board question 10): saving a member writes only the permissions in the catalog and keeps the stored rows of the ones outside it, so a permission that comes back to the catalog is in effect again.
- `CompanyKind`: from `shared_kernel`, because every module declares the kinds it serves; stored as `farm` or `grain_merchant`.
- `PartnerType`: fixed enum from `shared_kernel`, because `weighing` uses it too; stored as `customer`, `producer`, `carrier`, `grain_merchant`, or `driver`. Companies cannot create their own types. A partner can have several types.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
company:update
member:create   member:read   member:update   member:delete
member_contact:read
partner:create  partner:read  partner:update  partner:delete
```

**Owner only (cannot be granted):** removing or purging the company, making someone an owner, demoting an owner, and every `purge`.

**Against privilege escalation:**
- A `Restricted` member with `member:update` can only grant permissions they hold themselves.
- A `Restricted` member cannot change or remove an owner.

## Usecases

### User

Actions on one's own user don't depend on company permissions.

| Usecase | Who can | Rules |
|---|---|---|
| register | anyone (sign-up) | unique email, phone, and document, each checked on its own: a taken one gets `DomainError::Rule` with code `email_in_use` ("Este e-mail já está cadastrado. Entre com o código que enviaremos para ele."), `phone_in_use` ("Este telefone já está cadastrado. Entre com o código que enviaremos para ele por WhatsApp."), or `document_in_use` ("Este CPF já está cadastrado. Se a conta é sua, entre com o e-mail ou telefone dela. Se não reconhece este cadastro, fale com o suporte.", with "CNPJ" instead of "CPF" for a CNPJ); the response never shows which e-mail or phone belongs to that document; rate-limited per IP like `/auth/*` (see Middleware in `app/CLAUDE.md`); creates the user unconfirmed; the request carries `confirmation_channel` (`email` or `whatsapp`), where the sign-up code goes; publishes `UserRegistered` |
| get | the user themselves | with their purge request `Scheduled`, if any (`purge_at`), for the frontend's banner |
| list | — | don't implement for now |
| update | the user themselves | only the name; the e-mail and the phone change only through Contact change |
| remove | the user themselves | blocked if they are the only owner of any company, including a removed company not yet purged: `DomainError::Rule` with code `sole_owner` ("Você é o único dono da empresa {nome}. Defina outro dono antes de excluir sua conta.", with every such company's name when there are several); also removes their memberships; publishes `UserRemoved` and, in the same transaction, one `MemberRemoved` per membership it removes (decided 2026-11-23, home dashboard AC-35: a member's dashboard of a company goes with the membership) |
| request_purge | the user themselves | `RequestUserPurgeUseCase`, `POST /me/purge` (202); see Purging one's own account |
| cancel_purge | the user themselves | `CancelUserPurgeUseCase`, `POST /me/purge/cancel`; see Purging one's own account |
| confirm_purge | `System` only | `ConfirmUserPurgeUseCase`, called by the `UserPurgeConfirmed` subscriber; schedules the purge |
| start_scheduled_purges | `System` only | `StartScheduledUserPurgesUseCase`, run every minute by `app` |
| purge | `System` only | `PurgeUserUseCase`, run by `start_scheduled_purges` 24 hours after the code (see Purging one's own account); same block as `remove`; deletes the user, their memberships, and their purge request; publishes `UserPurged` |
| confirm | `System` only | `ConfirmUserUseCase`, called by the `UserConfirmed` subscriber; sets `confirmed_at` |
| request_contact_change | the user themselves | `RequestContactChangeUseCase`; see Contact change |
| apply_contact_change | `System` only | `ApplyContactChangeUseCase`, called by the `ContactChangeConfirmed` subscriber; see Contact change |
| purge_unconfirmed | `System` only | `PurgeUnconfirmedUsersUseCase`, called daily by `app`; purges the users not confirmed within 24 hours, publishing `UserPurged` for each one |

### Company

| Usecase | Who can | Rules |
|---|---|---|
| register | any authenticated user | document unique in the system (`DomainError::Rule` with code `document_in_use`, "Já existe uma empresa com este CPF ou CNPJ."); the request carries the `kind`; creates the company and the creator as an `Owner` member in the same transaction |
| get | any member of the company | with its purge request `Scheduled`, if any (`purge_at`, `requested_by`), for the frontend's banner |
| list | any authenticated user | lists only the companies the user is a member of; with `removed=true`, the removed companies the user is an owner of, so they can ask for their purge (see Purging a company) |
| update | owner or `company:update` | only the name can change; the document and the kind are immutable |
| remove | owner only | publishes `CompanyRemoved` |
| request_purge | owner only | `RequestCompanyPurgeUseCase`; also for a removed company the user owns; see Purging a company |
| cancel_purge | owner only | `CancelCompanyPurgeUseCase`; any owner, not only the one who asked; also for a removed company the user owns; see Purging a company |
| confirm_purge | `System` only | `ConfirmCompanyPurgeUseCase`, called by the `CompanyPurgeConfirmed` subscriber |
| start_scheduled_purges | `System` only | `StartScheduledCompanyPurgesUseCase`, run every minute by `app` |
| purge | `System` only | `PurgeCompanyUseCase`, called by the `CompanyExportReady` subscriber: deletes the company, its members, its partners, and its purge request; publishes `CompanyPurged` |

### Member

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `member:create` | adds a user who already has a confirmed account; there is no invitation, so a person without one signs up first. The request identifies the user by `contact` (an e-mail or a phone, normalized with the kernel's `Email` or `Phone`), with the `role` and the `permissions`. Only a verified contact is accepted (see Verified contacts). A contact that matches no user, only a removed or unconfirmed one, or a user whose matching contact isn't verified, gets `DomainError::Rule` with code `user_not_found` ("Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar ou entrar uma vez com ele.", approved 2026-11-22). Publishes `MemberAdded`, and `notification` tells the person, by e-mail and WhatsApp |
| get / list | owner or `member:read` | each member's name and e-mail; the phone only to the owner, to a member holding `member_contact:read` (a `Restricted` member has it only when granted), and to the member themselves for their own phone |
| get_own | the member themselves (users only) | `GetOwnMembershipUseCase`: the caller's own role, effective permissions, and company kind; see The member's own membership |
| update | owner or `member:update` | changes role and permissions, following the privilege-escalation rules; cannot leave the company without an owner (`DomainError::Rule` with code `last_owner`, "A empresa precisa ter pelo menos um dono.") |
| remove | owner or `member:delete` | cannot leave the company without an owner (`last_owner`, as in `update`); any member can remove their own membership (leave the company), as long as they aren't the last owner; publishes `MemberRemoved` |
| purge | owner only | same rules as `remove`; publishes `MemberRemoved` only when the membership it purges is still active; purging an already removed membership publishes nothing (decided 2026-11-23, AC-35: the layout goes with the membership being ended; the earlier remove already published it, and a user re-admitted since keeps their layout) |

### Partner

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `partner:create` | with the document, state registration, address, and legal name of his main establishment (see A partner's several CNPJs for uniqueness, `document_in_use`); at least one type, no duplicates; the state registration and the address are optional |
| get / list | owner or `partner:read` | `list` filters (the name search has no index: decided 2026-11-22, board question 4, `pg_trgm` is installed in production only when it gets slow, through the Database Architect): `type`; `search`, which finds the partners whose name contains the term (compared through `normalized_name`, so "joao" finds "JOÃO") or whose document starts with it (typed with or without punctuation); and `ids`, a comma-separated list of at most 100 UUIDs (more, or a value that isn't a UUID, is `DomainError::Invalid` with field `ids`; parsed by the kernel's shared helper). Decided (2026-11-22, U1): with `ids`, removed partners are returned too, with `deleted_at` set, so history screens show the name with "(excluído)"; without `ids`, `list` keeps ignoring removed partners. A purged partner is gone and is simply absent |
| update | owner or `partner:update` | same rules as `register`; also adds, changes, removes, and marks main the partner's establishments (see A partner's several CNPJs) |
| remove | owner or `partner:delete` | |
| purge | owner only | blocked while the partner owns stock in the company, any balance other than 0, negative grain balances included, read through the `StockDirectory` port (decided 2026-11-22, board question 25: `DomainError::Rule` with code `partner_has_stock`; text "O parceiro ainda tem saldo em estoque, positivo ou negativo." decided 2026-11-23, #32 N12, replacing "O parceiro ainda tem saldo em estoque."); deletes his establishments too; publishes `PartnerPurged`. Accepted (decided 2026-11-22, partner purge review): the stock check (in `inventory`) and the purge run in separate transactions, so a movement landing in between is not caught; the purge is a manual owner-only action, and no cross-module lock is used |

## Routes

Users and companies don't follow the standard routes, because they act on the logged-in user or on the active company. Members and partners do (`/members`, `/partners`).

| Usecases | Routes |
|---|---|
| user register (sign-up) | `POST /users` |
| user get, update, remove, request_purge, cancel_purge (the user themselves) | `GET /me`, `PATCH /me`, `DELETE /me`, `POST /me/purge` (202; the purge waits for the code and 24 hours), `POST /me/purge/cancel` |
| user request_contact_change (the user themselves) | `POST /me/contact-changes` (202) |
| member get_own (the caller's own membership in the active company) | `GET /me/membership`; see The member's own membership |
| company register, list (the user's companies) | `POST /companies`, `GET /companies` |
| company get, update, remove (the active company) | `GET /company`, `PATCH /company`, `DELETE /company` |
| company request_purge, cancel_purge (the active company) | `POST /company/purge` (202), `POST /company/purge/cancel` |
| company request_purge, cancel_purge (a removed company the user owns) | `POST /companies/{id}/purge` (202), `POST /companies/{id}/purge/cancel` |

## A partner's several CNPJs

> **Chega com o #28 — ainda não construído.** Everything in this section (and the `establishments` field, the `PartnerEstablishment` entity, `cnpjs_dos_parceiros.csv`, and the establishments query) is decided but not built on main: today a partner has one `document`, `state_registration`, and address of his own (tables `party.partners` and `party.partner_addresses`). It arrives with backlog #28 (`docs/product/features/branches.md`, at the repository root).

Decided (2026-11-21 and 2026-11-22; spec in `docs/product/features/branches.md`, at the repository root): a partner can have several documents, each an establishment (`PartnerEstablishment`) with its own state registration, legal name, and address. When paying for grain or fixing the saca's price, the user chooses which of the partner's establishments receives the payment and appears on the note. This is about partners only: the company's own CNPJs stay separate companies (see Transfer between companies in `crates/inventory/CLAUDE.md`).

- **One partner, several establishments:** the partner keeps one name, one phone, and his types (and so one stock, one set of contracts, one scale link); each establishment has its document, state registration, legal name, and address. Users read "CNPJs e inscrições" on the partner screen and "CNPJ/CPF da nota" on operations.
- **Which documents:** every establishment of a partner has the same root as the others (the kernel's `Document::root()`): CNPJs of the same root (matriz and filiais), or the same CPF with different state registrations (a producer with one inscrição per farm). CPFs of different people, or a CPF together with a CNPJ, are never in one partner: `DomainError::Rule` with code `document_root_mismatch` ("Todos os CPF/CNPJ do parceiro precisam ser do mesmo CPF ou da mesma raiz de CNPJ.", approved 2026-11-22, Q18).
- **Uniqueness:** an establishment is a document plus a state registration (no state registration counts as one value): the pair is unique among the establishments not removed of the company, and a document belongs to one partner only: a document already used by an establishment not removed of another partner can't be added, whatever the state registration (decided 2026-11-22, Q17). Both are `DomainError::Rule` with code `document_in_use`, "Já existe um parceiro com este CPF ou CNPJ.". This rule (Q17) and the same-root rule above (Q18, `document_root_mismatch`) apply when #28 is built, with the establishments (scope confirmed 2026-11-22, block L).
- **Main:** exactly one establishment not removed is `main`; it is the default wherever one is chosen. Marking another one main unmarks the previous one in the same change. `list` and `search` show and find every document of the partner.
- **Removing:** an establishment is removed softly (`deleted_at`): it stays on the records that used it and can't be chosen again. The main one can't be removed (`DomainError::Rule` with code `establishment_is_main`, "Escolha outro CNPJ principal antes de remover este."). Removed with the partner's `remove`; deleted with his `purge`.
- **Phone and bank data:** no phone per establishment; no bank data in this feature (the system records which establishment is paid, not how).
- **Who:** adding, changing, removing, and marking main need `partner:update` (or owner).
- **Existing partners** (only adds data): the release that brings establishments gives every existing partner one main establishment with the document, state registration, and address he has today and his `name` as legal name; past operations are read as naming it. No record changes value or status (see Changing what is already in production in `backend/CLAUDE.md`).
- **Audit:** adding, changing, removing, or marking main an establishment is part of the partner's `ActionPerformed` (`party.partner.update`), with the partner before and after with his establishments; each establishment's document and legal name are in `personal_fields`, and so are its state registration and address when the document is a CPF; the partner in `subject_ids`.
- **Other modules:** where the establishment is chosen (purchases, sales, contracts, fixations, titles), the note's recipient and tax profile, and the stock (one per partner, unchanged) are in the spec's acceptance criteria, to be written into `finance` and `fiscal` with their slice.

## The member's own membership

Decided (2026-11-22, home dashboard Q8): a logged-in user reads their own membership in the active company (role, permissions, and the company's kind) without `member:read`, so the frontend shows only the menus, buttons, and dashboard metrics they may use. It reveals nothing they don't already hold. Integration keys don't use it.

- `GetOwnMembershipUseCase`, `GET /me/membership`, with the active company (`X-Company-Id`): `{ data: { company_id, company_name, company_kind, role, permissions } }`, with `Cache-Control: no-store`. No permission needed. An integration key or `System` gets 403 (`Forbidden("user")`); without `X-Company-Id`, or for a company the user isn't a member of, `app`'s middleware answers as for any company route (400 / 403).
- It reads only the caller's own active membership in the active company (`actor.company_id()`, `actor.user_id()`), with the same query as `find_membership` (the one `app` builds the `Actor` from), plus the company's name, so the two never drift.
- `permissions` is the **effective** set, sorted: for a `Restricted` member, their stored permissions that are in the catalog and apply to the company's kind; for an `Owner`, every catalog permission that applies to the company's kind. "Applies" is `PermissionKinds::applies_to`, the same table that refuses granting a permission of another kind, so a `Farm` never lists `ticket:read`, not even for its owner. A permission is listed exactly when a request of this member that needs it passes both the permission check and `app`'s company-kind gate.

## Verified contacts

Decided (2026-11-22, board question 6): member registration accepts only a contact the user has proved is theirs, so nobody becomes a member of a company through an e-mail or phone typed at someone else's sign-up. The check applies when the member `register` route is built (scope confirmed 2026-11-22, block L).

- `ContactVerified` from `auth` (a confirmed `SignUp`, `Login`, `CompanyPurge`, or `UserPurge` code; see Verified contacts in `crates/auth/CLAUDE.md`) sets `email_verified_at` or `phone_verified_at` (by its `channel`) to the event's `occurred_at`, only when the event's `destination` is still the user's current contact of that channel; otherwise it records only the inbox entry.
- Applying a contact change (see Contact change) sets the new contact's `*_verified_at` to the confirmation's time, in the same transaction.
- An unverified contact still logs in and receives codes and notices as today; it only can't be used to add the user as a member.
- **Existing users** (only adds data): both columns are added as `NULL`, nothing is deleted or changed. Existing users' contacts start unverified (`NULL`) and are verified by the next code confirmed through them (decided 2026-11-22).
- Audit: setting a `*_verified_at` records `party.user.verify_contact`, with `channel` and the time (no contact value), and the user in `subject_ids`.

## Contact change

A user's e-mail or phone changes only after the user confirms a code sent to the new contact. `party` keeps the pending change, and `auth` owns the code, as in sign-up.

1. The user asks for the change (`RequestContactChangeUseCase`), with exactly one of `email` or `phone`. The new contact must differ from the current one (`DomainError::Rule` with code `contact_unchanged`, "Este já é o seu contato atual.") and must not belong to another user not removed (`contact_in_use`, "Este e-mail ou telefone já está em uso por outra conta."). In one transaction, it saves the `ContactChange`, replacing the user's pending one for the same channel, and publishes `ContactChangeRequested`. It answers 202 with the pending change: the user's e-mail or phone doesn't change yet.
2. `auth` sends a `ContactChange` code to the new contact: by e-mail for an e-mail, by WhatsApp for a phone (see Contact change in `crates/auth/CLAUDE.md`).
3. The user confirms the code in `auth`, which ends the user's other sessions and publishes `ContactChangeConfirmed`.
4. `ApplyContactChangeUseCase` finds the user's pending change for the event's channel:
   - none, one with another destination (a newer request replaced it), or a removed user: it records only the inbox entry;
   - the contact now belongs to another user (taken after the request): it deletes the pending change and leaves the user as is;
   - otherwise: it sets the user's e-mail or phone to the destination and deletes the pending change, in one transaction.

- A pending change has no expiry of its own: it is applied only with a valid code, which `auth` expires after 10 minutes. For a new code, the user asks for the change again, within `auth`'s limits per destination.
- A pending change doesn't reserve the contact: sign-up and other users' changes check only the users' contacts.
- Pending changes are deleted with the user's purge.
- Audit: `party.contact_change.register` (after: `channel` and `destination`, with `/destination` as a personal field), `party.contact_change.remove` when it is dropped, and `party.user.change_contact` (the user before and after, with its personal fields), all with the user in `subject_ids`.

## Purging one's own account

Decided (2026-11-22, board question 7 and its follow-up): a user's purge needs a code and waits 24 hours, cancelable, like the company purge. `DELETE /me` (remove) needs no code.

1. **Request** (`POST /me/purge`), with the `channel` for the code (`email` or `whatsapp`). The `sole_owner` block of `remove` is checked. It saves a `UserPurgeRequest` as `AwaitingCode`, replacing the user's previous one awaiting a code (with one `Scheduled`, it is `DomainError::Rule` with code `purge_already_scheduled`, "Sua conta já está marcada para ser apagada.", provisional text), and publishes `UserPurgeRequested` (`purge_request_id`, `user_id`, `channel`, and the user's own e-mail or phone as `destination`). It answers 202 with the request.
2. **Confirmation:** `auth` sends a `UserPurge` code and the user confirms it there (see User purge confirmation in `crates/auth/CLAUDE.md`), which publishes `UserPurgeConfirmed`. `ConfirmUserPurgeUseCase` schedules the request if it is still `AwaitingCode` and of that user: `Scheduled`, with `purge_at` 24 hours later. Otherwise, it records only the inbox entry.
3. **The 24 hours:** the account works as usual. User `get` returns the scheduled request, so the frontend shows a banner with the date and time and a button to cancel. The user cancels it (`POST /me/purge/cancel`): `Canceled`. A request still `AwaitingCode` can be canceled too.
4. **Purge:** `StartScheduledUserPurgesUseCase` takes the `Scheduled` requests whose `purge_at` has passed. If the user is by then the only owner of a company (`sole_owner`), the request becomes `Canceled`; otherwise `PurgeUserUseCase` deletes the user, their memberships, and the request, and publishes `UserPurged`.

- **Removed meanwhile** (decided 2026-11-22): a user who removes their account (`DELETE /me`) while the purge is scheduled is still purged at `purge_at`; the removal doesn't cancel the request.
- **Asking again** while a request awaits its code deletes that request and saves the new one (only the newest code works); the old request gets no audit record of its own.
- **`purge_at`** is 24 hours after the code was confirmed in `auth` (the `UserPurgeConfirmed` event's `occurred_at`).
- **Responses:** `POST /me/purge` answers 202 with `{ data: { id, status, channel, purge_at, created_at } }` (`status` `awaiting_code`, `purge_at` `null`); `POST /me/purge/cancel` answers 200 with the same shape, `status` `canceled`, or 404 `not_found` when the user has no request awaiting the code or scheduled; `POST /auth/user-purge-confirmations` answers 200 with `{ data: { purge_request_id, confirmed_at } }`; `GET /me` adds `purge_request` (the same shape) while it is `Scheduled`, `null` otherwise.

- `UserPurgeRequest`: `id`, `user_id` (at most one `AwaitingCode` or `Scheduled` per user), `channel`, `status` (`AwaitingCode`, `Scheduled`, or `Canceled`; stored as `awaiting_code` / `scheduled` / `canceled`), `purge_at` (set when `Scheduled`), `created_at`; table `party.user_purge_requests`, deleted with the user.
- Each step records an `ActionPerformed`: `party.user_purge_request.register`, `.confirm`, `.cancel`, and `party.user.purge`, with the user in `subject_ids`.
- Whether the user is told by message when the purge is scheduled or canceled is Pending 2; the code message is the `UserPurgeCode` template (see Templates in `crates/notification/CLAUDE.md`).

## Purging a company

The platform doesn't keep a purged company's data: the owner who asks gets a .zip with all of it, and only then is it deleted. A code confirms the request, and any owner can cancel it for 24 hours.

1. **Request** (`POST /company/purge`, owner only), with the `channel` for the code (`email` or `whatsapp`). It saves a `CompanyPurgeRequest` as `AwaitingCode`, replacing the company's previous one awaiting a code (with one `Scheduled`, it is `DomainError::Rule` with code `purge_already_scheduled`, "Já existe um pedido para apagar esta empresa."), and publishes `CompanyPurgeRequested`, with the owner's own e-mail or phone as `destination`. It answers 202 with the request.
2. **Confirmation:** `auth` sends a `CompanyPurge` code there, and the owner confirms it in `auth` (see Company purge confirmation in `crates/auth/CLAUDE.md`), which publishes `CompanyPurgeConfirmed`. `ConfirmCompanyPurgeUseCase` schedules the request if it is still `AwaitingCode`, of that user, who is still one of the company's owners (the company itself may be removed; see A removed company below): `Scheduled`, with `purge_at` 24 hours later, publishing `CompanyPurgeScheduled`; `notification` tells every owner. Otherwise, it records only the inbox entry.
3. **The 24 hours:** the company works as usual for every member, and what they register then also goes into the .zip. Company `get` returns the scheduled request, so the frontend shows every member a banner ("Esta empresa será apagada em {dd/mm/aaaa} às {HH:mm}.") and every owner a button to cancel. Any owner cancels it (`POST /company/purge/cancel`): `Canceled`, with `canceled_by`, publishing `CompanyPurgeCanceled`; `notification` tells every owner. A request still `AwaitingCode` can be canceled too, without a message.
4. **Start:** `StartScheduledCompanyPurgesUseCase` takes the `Scheduled` requests whose `purge_at` has passed. If whoever asked is no longer an owner, the request becomes `Canceled` (without `canceled_by`), publishing `CompanyPurgeCanceled`. Otherwise, in one transaction: it removes the company, as company `remove` does (publishing `CompanyRemoved`, so its integration keys are revoked and nobody opens it again), sets the request to `Exporting`, and publishes `CompanyExportRequested`, with the current owners' ids, for `data_export` to build the .zip. From here it can't be canceled.
5. **Purge:** on `CompanyExportReady`, `PurgeCompanyUseCase` deletes the company, its members, its partners, and its purge request, and publishes `CompanyPurged`; every module then deletes its data. The purge never runs without that event: if the export fails, the company stays removed until it succeeds.

- **A removed company** (with company `remove`) can't be the active company anymore, but its owners can still ask for its purge. Company `list` with `removed=true` shows it to them, and `POST /companies/{id}/purge` and `POST /companies/{id}/purge/cancel` work as above, for a user who is one of its owners (a company's members are kept when it is removed). Its 24 hours have no banner, since nobody uses the company, and at the start it is already removed, so the start only sets the request to `Exporting` and publishes `CompanyExportRequested`.
- Each step records an `ActionPerformed`: `party.company_purge_request.register`, `.confirm`, `.cancel`, and `.start`, and `party.company.purge`.

## Concurrency

- There is no `MemberRepository` for writes. Members are saved by the `CompanyRepository`, together with the company.
- Operations that change members (add, change role, remove, purge) load the `Company` with its members, apply the change through the entity's methods, which enforce the owner rule, and save with version control (see Concurrency in `backend/CLAUDE.md`).
- Removing or purging a user checks all of the user's companies before writing anything, and writes everything in a single transaction.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `StockDirectory` | `owner_has_stock(company_id, partner_id)`: whether the partner owns any balance other than 0 | `inventory::owner_has_stock` |

## Public queries

Read-only queries this module offers to other modules and to `app` (see Queries between modules in `backend/CLAUDE.md`).

| Query | Returns | Used by |
|---|---|---|
| `find_partners(company_id, ids)` | `Vec<PartnerSummary>` (`id`, `name`, `types`) of the partners that exist and are not removed | `weighing`, `inventory`, and `finance`, through their `PartnerDirectory` ports |
| `find_partner_ids_including_removed(company_id, ids)` | `Vec<Uuid>` with the ids of the partners that exist, removed or not (absent only when purged) | `inventory`, through its `PartnerDirectory` port, to refuse reversing a movement only for a purged partner (decided 2026-11-22) |
| `find_partner_details(company_id, ids)` | `Vec<PartnerDetails>` (`id`, `name`, `document`, `state_registration`, `address`) of the partners that exist and are not removed; the document, state registration, and address are the main establishment's | `fiscal`, through its `PartnerDirectory` port |
| establishments by id (need, with A partner's several CNPJs) | each establishment's `id`, `partner_id`, `document`, `state_registration`, `legal_name`, `address`, `main`, and `deleted_at`, removed ones included (operations keep naming them) | `finance` and `fiscal`, through their ports, with the slice that chooses establishments |
| `find_member_names(company_id, user_ids)` | `HashMap<Uuid, String>`: the current name of each of those users who is or was a member of the company (removed memberships and removed users included; purged users, purged memberships, and users never members absent) (U2) | `audit`, through its name directory (see The actor's name in `crates/audit/CLAUDE.md`) |
| `find_membership(company_id, user_id)` | the member's role and permissions and the company's `kind`, or `None` if the user is not a member or the company is removed | `app`, to build the `Actor`, and `inventory` and `weighing`, through their `MembershipDirectory` ports |
| `find_member_contacts(company_id)` | `Vec<MemberContact>` (`user_id`, `name`, `email`, `phone`, `owner`) of the company's members, users not removed; empty if the company is removed | `notification`, through its `RecipientDirectory` port |
| `find_companies(ids)` | `Vec<CompanySummary>` (`id`, `name`, `document`, `kind`) of the companies that exist and are not removed | `app`, for the kind of an integration key's company, and `inventory` and `fiscal`, through their `CompanyDirectory` ports |
| `find_user_by_contact(contact)` | `Option<UserSummary>` (`id`, `email`, `phone`, `confirmed`) of a user that is not removed, found by e-mail or phone | `auth`, through its `UserDirectory` port |
| `find_user_contacts(ids)` | `Vec<UserContact>` (`user_id`, `name`, `email`, `phone`) of the users that exist and are not removed | `notification`, through its `RecipientDirectory` port, for messages about a company already removed |
| `export_company(company_id)` | the company's files for its data export, in `empresa/`: `empresa.csv` (name, document, kind, created at), `membros.csv` (user id, name, e-mail, phone, role, permissions), `parceiros.csv` (id, name, document, phone, types, state registration, address: the main establishment's), and `cnpjs_dos_parceiros.csv` (id, partner id, document, state registration, legal name, address, main, removed at), in the format of `crates/data_export/CLAUDE.md`; it reads a removed company | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `UserRegistered` | after user `register` | `user_id`, `email`, `phone`, `confirmation_channel` | `auth` (sends the sign-up code) |
| `ContactChangeRequested` | after `request_contact_change` | `user_id`, `channel`, `destination` (the new contact) | `auth` (sends the code to the new contact) |
| `UserRemoved` | after user `remove` | `user_id` | `auth` (ends sessions) |
| `UserPurged` | after user `purge` and `purge_unconfirmed` | `user_id` | `auth` (deletes sessions and codes), `notification` (deletes deliveries), `audit` (anonymizes), and `data_export` (expires the user's exports) |
| `MemberAdded` | after member `register` | `company_id`, `company_name`, `user_id` | `notification` (tells the person) |
| `MemberRemoved` | after member `remove` (by an owner, by `member:delete`, or the member leaving) and member `purge` of a membership still active, and after user `remove` once per membership it removes, in the same transaction; a purge of an already removed membership publishes nothing | `company_id`, `user_id` | `dashboard` (deletes the member's layout in that company) |
| `CompanyRemoved` | after company `remove`, and when a scheduled purge starts | `company_id` | `auth` (revokes the company's integration keys) |
| `UserPurgeRequested` | after user `request_purge` | `purge_request_id`, `user_id`, `channel`, `destination` (the user's e-mail or phone) | `auth` (sends the confirmation code) |
| `CompanyPurgeRequested` | after `request_purge` | `purge_request_id`, `company_id`, `user_id`, `channel`, `destination` (the owner's e-mail or phone) | `auth` (sends the confirmation code) |
| `CompanyPurgeScheduled` | after `confirm_purge` | `company_id`, `company_name`, `requested_by`, `purge_at` | `notification` (tells the owners) |
| `CompanyPurgeCanceled` | after `cancel_purge` of a scheduled request, or when `start_scheduled_purges` cancels it | `company_id`, `company_name`, `canceled_by: Option<Uuid>` | `notification` (tells the owners) |
| `CompanyExportRequested` | when a scheduled purge starts | `purge_request_id`, `company_id`, `company_name`, `requested_by`, `owner_ids: Vec<Uuid>` | `data_export` (builds the .zip) |
| `CompanyPurged` | after company `purge` | `company_id` | `weighing`, `inventory`, `finance`, `fiscal`, and `auth` (purge the company's data) and `audit` (clears the company's change records) |
| `PartnerPurged` | after partner `purge` | `partner_id`, `company_id` | `weighing` (unlinks aliases) and `audit` (anonymizes) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `UserConfirmed` | `auth` | sets the user's `confirmed_at` |
| `ContactChangeConfirmed` | `auth` | applies the pending contact change (see Contact change) |
| `CompanyPurgeConfirmed` | `auth` | schedules the purge (see Purging a company) |
| `UserPurgeConfirmed` | `auth` | schedules the user's purge (see Purging one's own account) |
| `ContactVerified` | `auth` | marks the contact verified (see Verified contacts) |
| `CompanyExportReady` | `data_export` | purges the company (see Purging a company) |

## Tables

All tables live in the `party` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `party.users` | users |
| `party.contact_changes` | pending contact changes; unique `(user_id, channel)` |
| `party.companies` | companies; `kind` restricted by a `CHECK` constraint to the `CompanyKind` values |
| `party.company_purge_requests` | purge requests; a partial unique index on `company_id` among the requests `awaiting_code`, `scheduled`, or `exporting`; `CHECK` constraints tying `purge_at` and `canceled_by` to the status; an index on `purge_at` among the `scheduled` ones, for the job |
| `party.user_purge_requests` | users' own purge requests; deleted with the user (foreign key `ON DELETE CASCADE`); a partial unique index on `user_id` among the requests `awaiting_code` or `scheduled`; a `CHECK` tying `purge_at` to the status; an index on `purge_at` among the `scheduled` ones, for the job |
| `party.members` | links between users and companies |
| `party.member_permissions` | permissions of each `Restricted` member |
| `party.partners` | partners; the `types` column is a non-empty `TEXT[]` whose values are restricted by a `CHECK` constraint to the `PartnerType` values; `state_registration` and `deleted_at` are the only nullable columns |
| `party.partner_addresses` | the address of each partner that has one, 1:1 (primary key `partner_id`); `complement` is its only nullable column |
| `party.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

1. **Document dispute:** decided: when the real owner of a CNPJ or CPF finds it already registered by someone else, they contact the platform's support, which resolves it by hand. How (a platform admin, above companies) is proposed in `docs/product/features/platform-admin.md` (at the repository root), not approved yet.
2. **Notice of one's own purge:** whether the user gets a message (e-mail and WhatsApp) when their purge is scheduled and when it is canceled, as the owners do for a company, and the text of `purge_already_scheduled` ("Sua conta já está marcada para ser apagada.", provisional). Until decided, no notice is sent and the provisional text stands.

Items 3 and 4 come from the rules review of 2026-11-23. Options, recommendation, and impact are in `docs/product/decisoes-para-o-luan.md` (at the repository root), under the item's code. Until each one is decided, the rules above stand.

3. **Partner purge with open titles or contracts (PENDENTE — decisão do Luan; B3.13, backlog #45):** partner `purge` is blocked only by a nonzero stock balance (board question 25, #32 N12); open titles and open contracts keep the id of a partner that no longer exists (`finance` doesn't consume `PartnerPurged`). Proposed: also blocked while the partner has an installment not fully settled or a contract neither closed nor removed, read from `finance` through a new port. This adds to question 25 and N12, which asked only about stock; it contradicts neither. The contract check comes with #10.
4. **A company's kind never changes (PENDENTE — decisão do Luan; B3.14, backlog #46):** see `crates/weighing/CLAUDE.md` Pending 4 (a scale for a `Farm`).
