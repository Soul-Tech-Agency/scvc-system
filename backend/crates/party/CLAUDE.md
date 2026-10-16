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
| Companhia | `Company` |
| Tipo de companhia (fazenda, cerealista) | `CompanyKind` (shared_kernel) |
| Membro | `Member` |
| Dono | `Role::Owner` |
| Restringido | `Role::Restricted` |
| Permissão | `Permission` |
| Parceiro | `Partner` |
| Tipo de parceiro | `PartnerType` (shared_kernel) |
| Documento (CPF ou CNPJ) | `Document` (shared_kernel) |
| Troca de e-mail ou telefone | `ContactChange` |
| Pedido para apagar a companhia | `CompanyPurgeRequest` |

## Entities

### User

A person who accesses the system. Can be an individual (CPF) or a legal entity (CNPJ), e.g., a contractor hired as a legal entity (PJ). There is no password: access is through a code sent by e-mail or WhatsApp, handled by the `auth` module.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| name | `String` | required, cannot be empty; at most 200 characters, without control characters (see Text fields) |
| email | `Email` | required; unique among users |
| phone | `Phone` | required; unique among users |
| document | `Document` | required; CPF or CNPJ; unique among users |
| confirmed_at | `Option<DateTime<Utc>>` | set when the user confirms the sign-up code (event `UserConfirmed`); `None` while unconfirmed |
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
| name | `String` | required, cannot be empty; at most 200 characters, without control characters (see Text fields) |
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
| purge_at | `Option<DateTime<Utc>>` | set when it becomes `Scheduled`: 24 hours after the confirmation (the `occurred_at` of `CompanyPurgeConfirmed`) |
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
| name | `String` | required, cannot be empty; at most 200 characters, without control characters (see Text fields) |
| normalized_name | `String` | derived from `name`, used only for searching: lowercase, accents removed (Unicode NFD, dropping combining marks), punctuation removed, spaces trimmed and collapsed |
| phone | `Phone` | required |
| document | `Document` | required; CPF or CNPJ; unique within the company |
| types | `Vec<PartnerType>` | at least one type; no duplicates |
| state_registration | `Option<String>` | the inscrição estadual: 1 to 14 digits, or `ISENTO`; typed with or without dots, dashes, slashes, and spaces, which are dropped, and `isento` in any case; a blank value means none; needed on the notes the company issues to the partner, when he has one |
| address | `Option<Address>` (shared_kernel) | needed on the notes the company issues to the partner |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Personal data:** every partner audit record (`party.partner.register`, `.update`, `.remove`, and `.purge`) marks as `personal_fields` `/name`, `/phone`, `/document`, `/state_registration`, `/address/street`, `/address/number`, `/address/complement`, `/address/district`, and `/address/zip`, for every partner, a natural person or a legal entity, so `PartnerPurged` anonymizes them. The address's `city`, `city_code`, and `state` are not marked: they don't identify a person on their own.

### Value objects

- `Role`: `Owner` or `Restricted`. Stored as `owner` / `restricted`.
- `CompanyPurgeStatus`: `AwaitingCode`, `Scheduled`, `Canceled`, or `Exporting`. Stored as `awaiting_code` / `scheduled` / `canceled` / `exporting`.
- `Permission`: from `shared_kernel`; only permissions in the catalog `app` builds can be granted.
- `CompanyKind`: from `shared_kernel`, because every module declares the kinds it serves; stored as `farm` or `grain_merchant`.
- `PartnerType`: fixed enum from `shared_kernel`, because `weighing` uses it too; stored as `customer`, `producer`, `carrier`, `grain_merchant`, or `driver`. Companies cannot create their own types. A partner can have several types.
- `Contact`: the e-mail or phone that identifies a user when adding a member. An input with `@` is an e-mail (the kernel's `Email`); anything else is a phone (`Phone`). An invalid one is `DomainError::Invalid` on `contact` ("Informe um e-mail ou telefone válido.").

### Text fields

Names (user, company, partner) are trimmed, and are `DomainError::Invalid` on `name` when empty ("Informe o nome."), when they hold a control character such as a line break or NUL ("O nome tem caracteres inválidos."), or above 200 characters ("O nome deve ter no máximo 200 caracteres."). The address's text fields follow the same limits in the kernel's `Address`. The 200-character limit is a technical guard, to be confirmed with the user.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
company:update
member:create   member:read   member:update   member:delete
partner:create  partner:read  partner:update  partner:delete
```

**Owner only (cannot be granted):** removing or purging the company, making someone an owner, demoting an owner, and every `purge`.

**Against privilege escalation:**
- A `Restricted` member with `member:update` can only grant permissions they hold themselves.
- A `Restricted` member cannot change or remove an owner.
- Breaking any of these rules, or an owner-only one, answers 403 `forbidden`. When adding a member, every permission granted must be held; on member update, only the permissions being added must be held, so a permission the member already has can be kept.

## Usecases

### User

Actions on one's own user don't depend on company permissions.

| Usecase | Who can | Rules |
|---|---|---|
| register | anyone (sign-up) | unique email, phone, and document; creates the user unconfirmed; the request carries `confirmation_channel` (`email` or `whatsapp`), where the sign-up code goes; publishes `UserRegistered` |
| get | the user themselves | |
| list | — | don't implement for now |
| update | the user themselves | only the name; the e-mail and the phone change only through Contact change |
| remove | the user themselves | blocked if they are the only owner of any company; also removes their memberships; publishes `UserRemoved` |
| purge | the user themselves | same block as `remove`; deletes the user and their memberships; publishes `UserPurged` |
| confirm | `System` only | `ConfirmUserUseCase`, called by the `UserConfirmed` subscriber; sets `confirmed_at` |
| request_contact_change | the user themselves | `RequestContactChangeUseCase`; see Contact change |
| apply_contact_change | `System` only | `ApplyContactChangeUseCase`, called by the `ContactChangeConfirmed` subscriber; see Contact change |
| purge_unconfirmed | `System` only | `PurgeUnconfirmedUsersUseCase`, called daily by `app`; purges the users not confirmed within 24 hours, publishing `UserPurged` for each one |

### Company

| Usecase | Who can | Rules |
|---|---|---|
| register | any authenticated user | document unique in the system; the request carries the `kind`; creates the company and the creator as an `Owner` member in the same transaction |
| get | any member of the company | with its purge request `Scheduled`, if any (`purge_at`, `requested_by`, and `requested_by_name`, the name of that user, `null` if the user was removed), for the frontend's banner |
| list | any authenticated user | lists only the companies the user is a member of; with `removed=true`, the removed companies the user is an owner of, newest removal first (`deleted_at DESC, id DESC`), so they can ask for their purge (see Purging a company) |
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
| register | owner or `member:create` | adds a user who already has a confirmed account; there is no invitation, so a person without one signs up first. The request identifies the user by `contact` (an e-mail or a phone, normalized with the kernel's `Email` or `Phone`), with the `role` and the `permissions`. A contact that matches no user, or only a removed or unconfirmed one, gets `DomainError::Rule` with code `user_not_found` ("Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro."). Publishes `MemberAdded`, and `notification` tells the person, by e-mail and WhatsApp |
| get / list | owner or `member:read` | |
| update | owner or `member:update` | changes role and permissions, following the privilege-escalation rules |
| remove | owner or `member:delete` | cannot leave the company without an owner; any member can remove their own membership (leave the company), as long as they aren't the last owner. Without `member:delete`, removing another member answers 403, even for an id that doesn't exist, so the answer doesn't reveal which members exist |
| purge | owner only | same rules as `remove`; also works on a removed member |

### Partner

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `partner:create` | document unique within the company; at least one type, no duplicates; the state registration and the address are optional |
| get / list | owner or `partner:read` | `list` filters: `type`, and `search`, which finds the partners whose name contains the term (compared through `normalized_name`, so "joao" finds "JOÃO") or whose document starts with it (typed with or without punctuation); a blank or punctuation-only `search` returns every partner |
| update | owner or `partner:update` | same rules as `register` |
| remove | owner or `partner:delete` | |
| purge | owner only | also works on a removed partner; publishes `PartnerPurged` |

## Routes

Users and companies don't follow the standard routes, because they act on the logged-in user or on the active company. Members and partners do (`/members`, `/partners`).

| Usecases | Routes |
|---|---|
| user register (sign-up) | `POST /users` |
| user get, update, remove, purge (the user themselves) | `GET /me`, `PATCH /me`, `DELETE /me`, `POST /me/purge` |
| user request_contact_change (the user themselves) | `POST /me/contact-changes` (202) |
| company register, list (the user's companies) | `POST /companies`, `GET /companies` |
| company get, update, remove (the active company) | `GET /company`, `PATCH /company`, `DELETE /company` |
| company request_purge, cancel_purge (the active company) | `POST /company/purge` (202), `POST /company/purge/cancel` |
| company request_purge, cancel_purge (a removed company the user owns) | `POST /companies/{id}/purge` (202), `POST /companies/{id}/purge/cancel` |

- `GET /company` and each item of `GET /companies` carry `membership: { member_id, role, permissions }`, the calling user's membership (`null` for an integration key).
- They also carry `purge: { status, purge_at, requested_by, requested_by_name }`, the company's purge request while it is `scheduled` or `exporting`, and `null` when there is none or it is `awaiting_code` or `canceled`. `requested_by_name` is that user's name, `null` if the user was removed. An active company only shows `scheduled` (once a purge starts, the company is removed); the items of `GET /companies?removed=true` show `scheduled` or `exporting`.
- `GET /members` and `GET /members/{id}` embed each member's user `name`, `email`, and `phone`. The member writes answer the member without them.
- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`. In `PATCH /partners/{id}`, `address: null` and `state_registration: null` clear them.
- `POST /company/purge` and `POST /companies/{id}/purge` send a code, so, like `POST /me/contact-changes`, they share the per-IP budget of `/auth/*` and `POST /users` (429 `too_many_requests`) and the `Origin` check (403 `forbidden`), both applied by `app`.
- `POST /members` tells the person by e-mail and WhatsApp, so `app` limits it too: it shares the same per-IP budget, and each user adds at most 20 members per hour (429 `too_many_requests`, "Muitas tentativas. Tente novamente mais tarde.").
- `POST /me/contact-changes` takes `{ "email": ... }` or `{ "phone": ... }`; neither, both, or any other field answers 400 `bad_request`. It answers the pending change: `id`, `channel` (`email` or `whatsapp`), `destination` (normalized), and `created_at`. There is no route to read a pending change.
- An update that changes nothing writes nothing and records no `ActionPerformed`.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/CLAUDE.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `email_in_use` | 409 | Este e-mail já está em uso por outra conta. | sign-up with the e-mail of a user not removed |
| `phone_in_use` | 409 | Este telefone já está em uso por outra conta. | sign-up with the phone of a user not removed |
| `document_in_use` | 409 | Este CPF ou CNPJ já está em uso por outra conta. | sign-up with the document of a user not removed |
| `company_document_in_use` | 409 | Já existe uma companhia com este CPF ou CNPJ. | company `register` with the document of a company not removed |
| `partner_document_in_use` | 409 | Já existe um parceiro com este CPF ou CNPJ nesta companhia. | partner `register` or `update` with the document of another partner of the company, not removed |
| `member_already_exists` | 409 | Esta pessoa já é membro da companhia. | member `register` for a user who is already a member |
| `user_not_found` | 422 | Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro. | member `register` with a contact of no confirmed user (see Member) |
| `last_owner` | 422 | A companhia precisa ter pelo menos um dono. | a change that would leave a company without an owner: member `update`, `remove`, or `purge`, and user `remove` or `purge` |
| `member_not_found` | 422 | Membro não encontrado. | the `Company` entity's guard for a member it doesn't hold; the usecases answer 404 `not_found` before reaching it |
| `contact_unchanged` | 422 | Este já é o seu contato atual. | `request_contact_change` with the user's current e-mail or phone |
| `contact_in_use` | 422 | Este e-mail ou telefone já está em uso por outra conta. | `request_contact_change` with the e-mail or phone of another user not removed (unconfirmed ones included) |
| `purge_already_scheduled` | 422 | Já existe um pedido para apagar esta companhia. | company `request_purge` while the company has a request `Scheduled` or `Exporting` |
| `purge_not_cancelable` | 422 | A exportação da companhia já começou e o pedido não pode mais ser cancelado. | company `cancel_purge` of a request `Exporting` |

The 409 answers carry no `field`. Two requests at the same time can still get the kernel's generic 409 `conflict` from the database's unique index.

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

## Purging a company

The platform doesn't keep a purged company's data: the owner who asks gets a .zip with all of it, and only then is it deleted. A code confirms the request, and any owner can cancel it for 24 hours.

1. **Request** (`POST /company/purge`, owner only), with the `channel` for the code (`email` or `whatsapp`). It saves a `CompanyPurgeRequest` as `AwaitingCode`, replacing the company's previous one awaiting a code (with one `Scheduled` or `Exporting`, it is `DomainError::Rule` with code `purge_already_scheduled`, "Já existe um pedido para apagar esta companhia."), and publishes `CompanyPurgeRequested`, with the owner's own e-mail or phone as `destination`. It answers 202 with the request.
2. **Confirmation:** `auth` sends a `CompanyPurge` code there, and the owner confirms it in `auth` (see Company purge confirmation in `crates/auth/CLAUDE.md`), which publishes `CompanyPurgeConfirmed`. `ConfirmCompanyPurgeUseCase` schedules the request if it is still `AwaitingCode`, of that user, who is still one of the company's owners (the company itself may be removed; see A removed company below): `Scheduled`, with `purge_at` 24 hours after the event's `occurred_at` (the confirmation), publishing `CompanyPurgeScheduled`; `notification` tells every owner. Otherwise, it records only the inbox entry.
3. **The 24 hours:** the company works as usual for every member, and what they register then also goes into the .zip. Company `get` returns the scheduled request, so the frontend shows every member a banner ("Esta companhia será apagada em {dd/mm/aaaa} às {HH:mm}.") and every owner a button to cancel. Any owner cancels it (`POST /company/purge/cancel`): `Canceled`, with `canceled_by`, publishing `CompanyPurgeCanceled`; `notification` tells every owner. A request still `AwaitingCode` can be canceled too, without a message.
4. **Start:** `StartScheduledCompanyPurgesUseCase` takes the `Scheduled` requests whose `purge_at` has passed. If whoever asked is no longer an owner, the request becomes `Canceled` (without `canceled_by`), publishing `CompanyPurgeCanceled`. Otherwise, in one transaction: it removes the company, as company `remove` does (publishing `CompanyRemoved`, so its integration keys are revoked and nobody opens it again), sets the request to `Exporting`, and publishes `CompanyExportRequested`, with the current owners' ids, for `data_export` to build the .zip. From here it can't be canceled: a cancel is `DomainError::Rule` with code `purge_not_cancelable` ("A exportação da companhia já começou e o pedido não pode mais ser cancelado.").
5. **Purge:** on `CompanyExportReady`, `PurgeCompanyUseCase` deletes the company, its members, its partners, and its purge request, and publishes `CompanyPurged`; every module then deletes its data. The purge never runs without that event: if the export fails, the company stays removed until it succeeds.

- **A removed company** (with company `remove`) can't be the active company anymore, but its owners can still ask for its purge. Company `list` with `removed=true` shows it to them, and `POST /companies/{id}/purge` and `POST /companies/{id}/purge/cancel` work as above, for a user who is one of its owners (a company's members are kept when it is removed). Its 24 hours have no banner, since nobody uses the company, and at the start it is already removed, so the start only sets the request to `Exporting` and publishes `CompanyExportRequested`.
- Each step records an `ActionPerformed`: `party.company_purge_request.register`, `.confirm`, `.cancel`, and `.start` (with `requested_by`, and `canceled_by` when set, in `subject_ids`), and `party.company.purge`.
- The start job handles each due company on its own: a company changed at the same time is left for the next run, and any other error is logged at `error` level with the company's id and doesn't stop the others.

## Concurrency

- There is no `MemberRepository` for writes. Members are saved by the `CompanyRepository`, together with the company.
- Operations that change members (add, change role, remove, purge) load the `Company` with its members, apply the change through the entity's methods, which enforce the owner rule, and save with version control (see Concurrency in `backend/CLAUDE.md`).
- Removing or purging a user checks all of the user's companies before writing anything, and writes everything in a single transaction.

## Public queries

Read-only queries this module offers to other modules and to `app` (see Queries between modules in `backend/CLAUDE.md`).

| Query | Returns | Used by |
|---|---|---|
| `find_partners(company_id, ids)` | `Vec<PartnerSummary>` (`id`, `name`, `types`) of the partners that exist and are not removed | `weighing`, `inventory`, and `finance`, through their `PartnerDirectory` ports |
| `find_partner_details(company_id, ids)` | `Vec<PartnerDetails>` (`id`, `name`, `document`, `state_registration`, `address`) of the partners that exist and are not removed | `fiscal`, through its `PartnerDirectory` port |
| `find_membership(company_id, user_id)` | the member's role and permissions and the company's `kind`, or `None` if the user is not a member or the company is removed | `app`, to build the `Actor`, and `inventory` and `weighing`, through their `MembershipDirectory` ports |
| `find_member_contacts(company_id)` | `Vec<MemberContact>` (`user_id`, `name`, `email`, `phone`, `owner`) of the company's members, users not removed; empty if the company is removed | `notification`, through its `RecipientDirectory` port |
| `find_companies(ids)` | `Vec<CompanySummary>` (`id`, `name`, `document`, `kind`) of the companies that exist and are not removed | `app`, for the kind of an integration key's company, and `inventory` and `fiscal`, through their `CompanyDirectory` ports |
| `find_user_by_contact(contact)` | `Option<UserSummary>` (`id`, `email`, `phone`, `confirmed`) of a user that is not removed, found by e-mail or phone | `auth`, through its `UserDirectory` port |
| `find_user_contacts(ids)` | `Vec<UserContact>` (`user_id`, `name`, `email`, `phone`) of the users that exist and are not removed | `notification`, through its `RecipientDirectory` port, for messages about a company already removed; `audit`, through its `ActorDirectory` port, for the users' names only |
| `find_owner_contacts(company_id)` | `Vec<UserContact>` (`user_id`, `name`, `email`, `phone`) of the company's owners (memberships and users not removed), even when the company is removed | `notification`, through its `RecipientDirectory` port, to tell the owners of a removed company about its purge |
| `find_company_document(company_id)` | `Option<Document>` of the company, removed or not; `None` once it is purged | `data_export`, for the .zip's name and `LEIA-ME.txt` |
| `export_company(company_id)` | the company's files for its data export, in `companhia/`: `companhia.csv` (id, name, document, kind, created at, removed at), `membros.csv` (member id, user id, name, e-mail, phone, role, permissions, created at, removed at), and `parceiros.csv` (id, name, document, phone, types, state registration, the address in one column per field, created at, removed at), in the format of `crates/data_export/CLAUDE.md`, read in one `REPEATABLE READ` transaction; removed members and partners are included with the date they were removed; documents, phones, and CEPs as the screens show them (CPF `000.000.000-00`, CNPJ `00.000.000/0000-00`, alphanumeric too; a Brazilian phone as `(14) 99999-9999` or `(14) 3333-2222`, a foreign one as stored, so it keeps the formula guard's `'` in front (`'+12025550123`); CEP `00000-000`), so a spreadsheet keeps their leading zeros; permissions as the screens show them ("Todas" for an owner, "Nenhuma", or "Parceiros: Ver, Criar; Tickets: Ver", with the code for a resource without a label); it reads a removed company | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `UserRegistered` | after user `register` | `user_id`, `email`, `phone`, `confirmation_channel` | `auth` (sends the sign-up code) |
| `ContactChangeRequested` | after `request_contact_change` | `user_id`, `channel`, `destination` (the new contact) | `auth` (sends the code to the new contact) |
| `UserRemoved` | after user `remove` | `user_id` | `auth` (ends sessions) |
| `UserPurged` | after user `purge` and `purge_unconfirmed` | `user_id` | `auth` (deletes sessions and codes), `notification` (deletes deliveries), `audit` (anonymizes), and `data_export` (expires the user's exports) |
| `MemberAdded` | after member `register` | `company_id`, `company_name`, `user_id` | `notification` (tells the person) |
| `CompanyRemoved` | after company `remove`, and when a scheduled purge starts | `company_id` | `auth` (revokes the company's integration keys) |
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
| `CompanyExportReady` | `data_export` | purges the company (see Purging a company) |

## Tables

All tables live in the `party` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `party.users` | users |
| `party.contact_changes` | pending contact changes; unique `(user_id, channel)`, so a new request replaces the pending one (an upsert); `user_id` references `party.users` with `ON DELETE CASCADE`, so purging a user deletes their pending changes |
| `party.companies` | companies; `kind` restricted by a `CHECK` constraint to the `CompanyKind` values |
| `party.company_purge_requests` | purge requests; a partial unique index on `company_id` among the requests `awaiting_code`, `scheduled`, or `exporting`; `CHECK` constraints tying `purge_at` and `canceled_by` to the status; an index on `company_id` (`company_purge_requests_company_idx`), for loading a company's request and the purge; an index on `purge_at` among the `scheduled` ones, for the job |
| `party.members` | links between users and companies |
| `party.member_permissions` | permissions of each `Restricted` member |
| `party.partners` | partners; the `types` column is a non-empty `TEXT[]` whose values are restricted by a `CHECK` constraint to the `PartnerType` values; `state_registration` and `deleted_at` are the only nullable columns |
| `party.partner_addresses` | the address of each partner that has one, 1:1 (primary key `partner_id`); `complement` is its only nullable column |
| `party.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

1. **Document dispute:** decided: when the real owner of a CNPJ or CPF finds it already registered by someone else, they contact the platform's support, which resolves it by hand. How (a platform admin, above companies) is proposed in `docs/product/features/platform-admin.md` (at the repository root), not approved yet.