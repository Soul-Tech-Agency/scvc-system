# party: companies and members

## Entities

### Company

Aggregate: loaded and saved together with its members (see Concurrency in `docs/integration.md`).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| name | `String` | required, cannot be empty; at most 200 characters, without control characters (see Text fields) |
| document | `Document` | required; CPF or CNPJ; unique in the system; cannot be changed after creation |
| kind | `CompanyKind` | required; cannot be changed after creation; decides which modules the company uses (see Company kinds in `backend/docs/authorization.md`) |
| assistant_enabled | `bool` | `false` on creation (and for the companies that existed before it); whether the members may connect an AI assistant (Claude) to the company; changed only by `update_assistant` |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Invariant:** every company has at least one member with the `Owner` role.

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

### Value objects

- `Role`: `Owner` or `Restricted`. Stored as `owner` / `restricted`.
- `Permission`: from `shared_kernel`; only permissions in the catalog `app` builds can be granted. `permissions` holds what was granted, never a permission it implies: granting `camera:watch` stores `camera:watch` only, and `camera:read` is derived when authorization is checked (Q163, Implied permissions in `backend/docs/authorization.md`). A permission held through an implication counts as held for the privilege-escalation rules, and giving one asks for the permission itself and for everything it implies: who has only `title_without_salary:read` can't give `title:read`, which brings `salary:read` (#158).
- `CompanyKind`: from `shared_kernel`, because every module declares the kinds it serves; stored as `farm` or `grain_merchant`.
- `Contact`: the e-mail or phone that identifies a user when adding a member. An input with `@` is an e-mail (the kernel's `Email`); anything else is a phone (`Phone`). An invalid one is `DomainError::Invalid` on `contact` ("Informe um e-mail ou telefone válido.").

## Usecases

### Company

| Usecase | Who can | Rules |
|---|---|---|
| register | any authenticated user | document unique in the system; the request carries the `kind`; creates the company and the creator as an `Owner` member in the same transaction. A person creates at most 5 companies in 24 hours, the removed ones included, and has created at most 30 in all, without the removed ones (`COMPANIES_A_DAY`, `COMPANIES_IN_ALL`): counted in that transaction, under an advisory lock of the person, by the memberships born with their company; companies where he only became a member don't count. The limits are asked before the document |
| get | any member of the company | with its purge request `Scheduled`, if any (`purge_at`, `requested_by`, and `requested_by_name`, the name of that user, `null` if the user was removed), for the frontend's banner |
| list | any authenticated user | lists only the companies the user is a member of; with `removed=true`, the removed companies the user is an owner of, newest removal first (`deleted_at DESC, id DESC`), so they can ask for their purge (see `docs/company-purge.md`) |
| update | owner or `company:update` | only the name can change; the document and the kind are immutable |
| remove | owner only | publishes `CompanyRemoved` |
| update_assistant | owner only (`require_owner`; an integration key gets 403, `company:update` doesn't grant it) | `UpdateCompanyAssistantUseCase`: sets `assistant_enabled` on the active company. The same value as stored answers the company and writes nothing. A change records `party.company.update_assistant` (entity `company`, before and after `{ "assistant_enabled": bool }`, no personal fields); turning it off also publishes `CompanyAssistantDisabled` in the same transaction, and `auth` revokes every assistant connection of the company. A removed company answers 404. See `docs/adr/0001-mcp-server.md` (Decision 2) |

### Member

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `member:create` | adds a user who already has a confirmed account; there is no invitation (except the note to the time clock, see `crates/staff/docs/time-clock-invitation.md`), so a person without one signs up first. The request identifies the user by `contact` (an e-mail or a phone, normalized with the kernel's `Email` or `Phone`), with the `role` and the `permissions`. A contact that matches no user, or only a removed or unconfirmed one, or (from slice 5 of `docs/product/features/accounts-without-email.md`) a user's unproven e-mail (see Proven e-mail in `docs/users.md`; decided by the user 2026-11-27, Phase 0 review, P-009), or (from slice 6) a user's unproven phone (see Proven phone in `docs/users.md`), gets `DomainError::Rule` with code `user_not_found` ("Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro."). Publishes `MemberAdded`, and `notification` tells the person, by e-mail and WhatsApp |
| get / list | owner or `member:read` | |
| list_names | any member of the company | `ListMemberNamesUseCase`: only `user_id` and `name` of the company's members (memberships and users not removed), for the pickers of other modules' screens (a task's responsibles, a sector's caretakers, the dryer's operator), so they don't need `member:read`, which shows e-mails and phones; filter `search`: trimmed, it finds the members whose name contains the term, compared without case or accents with the same normalization as partners' `normalized_name` (see `docs/partners.md`), so "joao" finds "João"; a blank or punctuation-only `search` returns every member; ordered by name, then `user_id`; an integration key gets 403 |
| update | owner or `member:update` | changes role and permissions, following the privilege-escalation rules |
| remove | owner or `member:delete` | cannot leave the company without an owner; any member can remove their own membership (leave the company), as long as they aren't the last owner. Without `member:delete`, removing another member answers 403, even for an id that doesn't exist, so the answer doesn't reveal which members exist. Publishes `MemberRemoved` |
| purge | owner only | same rules as `remove`; also works on a removed member. Who created the company (its first membership, born with it) is purged from it only 24 hours after the creation (`company_too_recent`), and may leave it at any time; erasing the whole account (user `purge`, `docs/users.md`) doesn't wait. Publishes `MemberRemoved` only if the member was still active |
| add_employee_access | `System` only | `AddEmployeeAccessUseCase`, called by the `TimeClockReleased` subscriber (`staff`): adds the account as a member without permissions, recorded as `party.member.register`, and publishes `MemberAdded`. Someone who is already a member keeps the role and the permissions; then, when the account or the company is gone, when the employee is no longer linked to the account, was terminated or removed (`EmployeeDirectory`), and when a membership of the account in the company ended after the event's `occurred_at`, only the inbox entry is recorded |
| remove_employee_access | `System` only | `RemoveEmployeeAccessUseCase`, called by the `EmployeeTerminated` subscriber (`staff`): removes the user's membership in the event's company as `remove` does, recorded as `party.member.remove`; an owner is never removed, and a user who isn't a member (or no `user_id`) records only the inbox entry. A membership created after the event's `terminated_on` (the manager added the user back) is kept, with only the inbox entry (user, 2026-11-26; for the terminations already in effect at the release, see Terminating in `crates/staff/docs/employees.md`). Each membership ended publishes `MemberRemoved` in the same transaction, as every path that ends a membership (ADR 0030 D8), so the member's dashboard is deleted and their upload sessions are cancelled. "After `terminated_on`" compares the Brasília day of the membership's `created_at` with it. Undoing the termination doesn't give the access back: the manager adds the member again |

## Routes

| Usecases | Routes |
|---|---|
| company register, list (the user's companies) | `POST /companies`, `GET /companies` |
| company get, update, remove (the active company) | `GET /company`, `PATCH /company`, `DELETE /company` |
| company update_assistant (the active company) | `PUT /company/assistant` (operation id `party_company_update_assistant`), body `{ "enabled": bool }`, an unknown field answers 400 `bad_request`; answers 200 with the company |

- `GET /company` and each item of `GET /companies` carry `membership: { member_id, role, permissions, effective_permissions }`, the calling user's membership (`null` for an integration key).
- Every answer with a member's `permissions` (the member routes and `membership`) also carries `effective_permissions`: the granted ones plus those they imply (`IMPLIED_PERMISSIONS`), less what the bills without the pay don't open yet (#158, same file), without duplicates, sorted, from the kernel's `effective_permissions` (Q163-a, ADR 0033 D17). It is computed for the answer, never stored, never in the audit or the events, and not accepted in a request (400). An owner answers `[]` in both, as `permissions` today.
- They also carry `assistant_enabled: bool`.
- They also carry `purge: { status, purge_at, requested_by, requested_by_name }`, the company's purge request while it is `scheduled` or `exporting`, and `null` when there is none or it is `awaiting_code` or `canceled`. `requested_by_name` is that user's name, `null` if the user was removed. An active company only shows `scheduled` (once a purge starts, the company is removed); the items of `GET /companies?removed=true` show `scheduled` or `exporting`.
- `PATCH /members/{id}` takes, besides `role` and `permissions`, the values the client read: `current_role` and `current_permissions` (the `permissions` of the answer, in any order), each optional. When one is sent and isn't what is stored, the answer is 409 `conflict` and nothing is written.
- `GET /members` and `GET /members/{id}` embed each member's user `name`, `email` (`null` for a user without e-mail), and `phone`. The member writes answer the member without them.
- `GET /member-names` (`list_names`, operation id `party_member_list_names`) takes `search` and the pagination (`page`, `per_page`), and answers `{ user_id, name }` per member, and nothing else: no member id, role, permissions, e-mail, or phone. As in every route, the audit records the value of `search` as `"[anonymized]"`.
- `POST /members` tells the person by WhatsApp, and by e-mail when he has one, so `app` limits it too: it shares the same per-IP budget, and each user adds at most 20 members per hour (429 `too_many_requests`, "Muitas tentativas. Tente novamente mais tarde.").

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `company_document_in_use` | 409 | Já existe uma companhia com este CPF ou CNPJ. | company `register` with the document of a company not removed |
| `company_day_limit` | 429 | Cada pessoa cria no máximo 5 companhias em 24 horas. Tente de novo mais tarde. | company `register` by who already created 5 in the last 24 hours |
| `company_limit` | 422 | Cada pessoa cria no máximo 30 companhias, sem contar as removidas. Remova uma que não usa mais para criar outra. | company `register` by who already created 30 that aren't removed |
| `member_already_exists` | 409 | Esta pessoa já é membro da companhia. | member `register` for a user who is already a member |
| `user_not_found` | 422 | Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro. | member `register` with a contact of no confirmed user (see Member) |
| `last_owner` | 422 | A companhia precisa ter pelo menos um dono. | a change that would leave a company without an owner: member `update`, `remove`, or `purge`, and user `remove` or `purge` |
| `company_too_recent` | 422 | Quem criou a companhia só pode ser apagado dela de vez a partir de {date} às {time}, 24 horas depois da criação. | member `purge` of who created the company, in its first 24 hours |
| `member_not_found` | 422 | Membro não encontrado. | the `Company` entity's guard for a member it doesn't hold; the usecases answer 404 `not_found` before reaching it |

The 409 answers carry no `field`. Two registers of the same member at the same time can still get the kernel's generic 409 `conflict` from the database's unique index.

## Tables

All tables live in the `party` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `party.companies` | companies; `kind` restricted by a `CHECK` constraint to the `CompanyKind` values |
| `party.members` | links between users and companies |
| `party.member_permissions` | permissions of each `Restricted` member |
| `party.company_logos` | the logo of each company that has one (ADR 0035 D14 and A3.7): the file, its type, its size in pixels and bytes, its SHA-256, and who sent it and when; `company_id` is the primary key and references `party.companies`. Only the company's purge touches it: no route sends a logo yet |
