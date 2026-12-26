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
- `Permission`: from `shared_kernel`; only permissions in the catalog `app` builds can be granted. `permissions` holds what was granted, never a permission it implies: granting `camera:watch` stores `camera:watch` only, and `camera:read` is derived when authorization is checked (Q163, Implied permissions in `backend/docs/authorization.md`). A permission held through an implication counts as held for the privilege-escalation rules.
- `CompanyKind`: from `shared_kernel`, because every module declares the kinds it serves; stored as `farm` or `grain_merchant`.
- `Contact`: the e-mail or phone that identifies a user when adding a member. An input with `@` is an e-mail (the kernel's `Email`); anything else is a phone (`Phone`). An invalid one is `DomainError::Invalid` on `contact` ("Informe um e-mail ou telefone válido.").

## Usecases

### Company

| Usecase | Who can | Rules |
|---|---|---|
| register | any authenticated user | document unique in the system; the request carries the `kind`; creates the company and the creator as an `Owner` member in the same transaction |
| get | any member of the company | with its purge request `Scheduled`, if any (`purge_at`, `requested_by`, and `requested_by_name`, the name of that user, `null` if the user was removed), for the frontend's banner |
| list | any authenticated user | lists only the companies the user is a member of; with `removed=true`, the removed companies the user is an owner of, newest removal first (`deleted_at DESC, id DESC`), so they can ask for their purge (see `docs/company-purge.md`) |
| update | owner or `company:update` | only the name can change; the document and the kind are immutable |
| remove | owner only | publishes `CompanyRemoved` |
| logo get | any member of the company | `GetCompanyLogoUseCase`; see The company's logo |
| logo set, remove | owner or `company:update` | `SetCompanyLogoUseCase`, `RemoveCompanyLogoUseCase`; see The company's logo |
| update_assistant | owner only (`require_owner`; an integration key gets 403, `company:update` doesn't grant it) | `UpdateCompanyAssistantUseCase`: sets `assistant_enabled` on the active company. The same value as stored answers the company and writes nothing. A change records `party.company.update_assistant` (entity `company`, before and after `{ "assistant_enabled": bool }`, no personal fields); turning it off also publishes `CompanyAssistantDisabled` in the same transaction, and `auth` revokes every assistant connection of the company. A removed company answers 404. See `docs/adr/0001-mcp-server.md` (Decision 2) |

### Member

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `member:create` | adds a user who already has a confirmed account; there is no invitation, so a person without one signs up first. The request identifies the user by `contact` (an e-mail or a phone, normalized with the kernel's `Email` or `Phone`), with the `role` and the `permissions`. A contact that matches no user, or only a removed or unconfirmed one, or (from slice 5 of `docs/product/features/accounts-without-email.md`) a user's unproven e-mail (see Proven e-mail in `docs/users.md`; decided by the user 2026-11-27, Phase 0 review, P-009), or (from slice 6) a user's unproven phone (see Proven phone in `docs/users.md`), gets `DomainError::Rule` with code `user_not_found` ("Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro."). Publishes `MemberAdded`, and `notification` tells the person, by e-mail and WhatsApp |
| get / list | owner or `member:read` | |
| list_names | any member of the company | `ListMemberNamesUseCase`: only `user_id` and `name` of the company's members (memberships and users not removed), for the pickers of other modules' screens (a task's responsibles, a sector's caretakers, the dryer's operator), so they don't need `member:read`, which shows e-mails and phones; filter `search`: trimmed, it finds the members whose name contains the term, compared without case or accents with the same normalization as partners' `normalized_name` (see `docs/partners.md`), so "joao" finds "João"; a blank or punctuation-only `search` returns every member; ordered by name, then `user_id`; an integration key gets 403 |
| update | owner or `member:update` | changes role and permissions, following the privilege-escalation rules |
| remove | owner or `member:delete` | cannot leave the company without an owner; any member can remove their own membership (leave the company), as long as they aren't the last owner. Without `member:delete`, removing another member answers 403, even for an id that doesn't exist, so the answer doesn't reveal which members exist. Publishes `MemberRemoved` |
| purge | owner only | same rules as `remove`; also works on a removed member. Publishes `MemberRemoved` only if the member was still active |
| remove_employee_access | `System` only | `RemoveEmployeeAccessUseCase`, called by the `EmployeeTerminated` subscriber (`staff`): removes the user's membership in the event's company as `remove` does, recorded as `party.member.remove`; an owner is never removed, and a user who isn't a member (or no `user_id`) records only the inbox entry. A membership created after the event's `terminated_on` (the manager added the user back) is kept, with only the inbox entry (user, 2026-11-26; for the terminations already in effect at the release, see Terminating in `crates/staff/docs/employees.md`). Each membership ended publishes `MemberRemoved` in the same transaction, as every path that ends a membership (ADR 0030 D8), so the member's dashboard is deleted and their upload sessions are cancelled. "After `terminated_on`" compares the Brasília day of the membership's `created_at` with it. Undoing the termination doesn't give the access back: the manager adds the member again |

## Routes

| Usecases | Routes |
|---|---|
| company register, list (the user's companies) | `POST /companies`, `GET /companies` |
| company get, update, remove (the active company) | `GET /company`, `PATCH /company`, `DELETE /company` |
| company logo get, set, remove (the active company) | `GET /company/logo`, `PUT /company/logo`, `DELETE /company/logo` |
| company update_assistant (the active company) | `PUT /company/assistant` (operation id `party_company_update_assistant`), body `{ "enabled": bool }`, an unknown field answers 400 `bad_request`; answers 200 with the company |

- `GET /company` and each item of `GET /companies` carry `membership: { member_id, role, permissions, effective_permissions }`, the calling user's membership (`null` for an integration key).
- Every answer with a member's `permissions` (the member routes and `membership`) also carries `effective_permissions`: the granted ones plus those they imply (`IMPLIED_PERMISSIONS`), without duplicates, sorted, from the kernel's `effective_permissions` (Q163-a, ADR 0033 D17). It is computed for the answer, never stored, never in the audit or the events, and not accepted in a request (400). An owner answers `[]` in both, as `permissions` today.
- They also carry `assistant_enabled: bool`.
- They also carry `purge: { status, purge_at, requested_by, requested_by_name }`, the company's purge request while it is `scheduled` or `exporting`, and `null` when there is none or it is `awaiting_code` or `canceled`. `requested_by_name` is that user's name, `null` if the user was removed. An active company only shows `scheduled` (once a purge starts, the company is removed); the items of `GET /companies?removed=true` show `scheduled` or `exporting`.
- `GET /company` and each item of `GET /companies` also carry `logo: { media_type, width_px, height_px, updated_at }`, `null` when the company has none. The answers of the writes don't carry the field.
- `PATCH /members/{id}` takes, besides `role` and `permissions`, the values the client read: `current_role` and `current_permissions` (the `permissions` of the answer, in any order), each optional. When one is sent and isn't what is stored, the answer is 409 `conflict` and nothing is written.
- `GET /members` and `GET /members/{id}` embed each member's user `name`, `email` (`null` for a user without e-mail), and `phone`. The member writes answer the member without them.
- `GET /member-names` (`list_names`, operation id `party_member_list_names`) takes `search` and the pagination (`page`, `per_page`), and answers `{ user_id, name }` per member, and nothing else: no member id, role, permissions, e-mail, or phone. As in every route, the audit records the value of `search` as `"[anonymized]"`.
- `POST /members` tells the person by WhatsApp, and by e-mail when he has one, so `app` limits it too: it shares the same per-IP budget, and each user adds at most 20 members per hour (429 `too_many_requests`, "Muitas tentativas. Tente novamente mais tarde.").

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `company_document_in_use` | 409 | Já existe uma companhia com este CPF ou CNPJ. | company `register` with the document of a company not removed |
| `member_already_exists` | 409 | Esta pessoa já é membro da companhia. | member `register` for a user who is already a member |
| `user_not_found` | 422 | Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro. | member `register` with a contact of no confirmed user (see Member) |
| `last_owner` | 422 | A companhia precisa ter pelo menos um dono. | a change that would leave a company without an owner: member `update`, `remove`, or `purge`, and user `remove` or `purge` |
| `member_not_found` | 422 | Membro não encontrado. | the `Company` entity's guard for a member it doesn't hold; the usecases answer 404 `not_found` before reaching it |

The 409 answers carry no `field`. Two requests at the same time can still get the kernel's generic 409 `conflict` from the database's unique index.

## Tables

All tables live in the `party` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `party.companies` | companies; `kind` restricted by a `CHECK` constraint to the `CompanyKind` values |
| `party.members` | links between users and companies |
| `party.member_permissions` | permissions of each `Restricted` member |
| `party.company_logos` | the logo of each company that has one; `company_id` is the primary key and references `party.companies` |

## The company's logo

One image per company (ADR 0035 D14 and A3.7), which the document models will print. No screen shows it yet.

- **Who:** any member reads it; an owner or `company:update` sends or removes it. An integration key and the assistant get 403 on all three routes (`closed` in `assistant-operations.txt`). `PUT` checks this before it reads the body.
- **The file:** `PUT /company/logo` takes a multipart form with one part, `file`, and nothing else (400 `bad_request`). The kernel's `print_image` with `ImagePurpose::Logo` checks it (a PNG or a JPEG up to 1 MB and 4096 × 4096 pixels) and writes it again, reduced to 600 px: the file sent is never stored, nor its name, nor its hidden data. A refusal is 422 `invalid` on `file`, with the kernel's texts, and keeps the present logo.
- **Stored:** the print file at `party/<company_id>/<file_id>` and the previews' one at the same key plus `.preview`. `GET /company/logo` answers the print file, `inline`, with `nosniff`, `Cache-Control: private, no-cache` and an `ETag`, the file's SHA-256 (304 for `If-None-Match`, without opening the storage); 404 `not_found` when there is none.
- **Limits:** the upload limiter and 20 per hour per user, apart from the images of the document templates (see `app/docs/middleware.md`).

**Sending** runs in a task of its own, so a request dropped midway still ends:

1. Right before storing, it asks whether the company is still active; if not, 404 and nothing is stored.
2. The two new files are stored. If one fails, both are deleted and the present logo stays.
3. In one `READ COMMITTED` transaction that locks the company's row (at most 5 seconds), the row is written and the audit recorded. Two sendings at once take turns, and the last one stays.
4. After the commit, the files of the logo it replaced are deleted.

| What happens at step 3 | Answer | Files |
|---|---|---|
| the image is the present logo's (same SHA-256), as when a lost answer is sent again | 200 with the present logo; nothing written, no audit | the new ones are deleted |
| the company was removed | 404 `not_found` | the new ones are deleted |
| the lock took too long | 503 `busy` | the new ones are deleted |
| another failure | the row is read again: 200 when it was saved, else the error | the new ones are deleted only when it surely wasn't saved |

**Removing** deletes the row and then the files; a second removal is 404 and records nothing. After a failure other than the lock's, the row is read again: when it is gone, the files are deleted and the answer is a success. A file that can't be deleted is logged by its ids and stays in the company's folder, which the purge deletes whole; the answer is still a success.

**Audit:** `party.company.update_logo` and `party.company.remove_logo` (entity `company`), with `{ sha256, media_type, width_px, height_px }` before and after; never the file nor its name.

**Release:** the migration `20261225230000_create_company_logos` only creates the table, and goes to production alone, in a release before the one that turns on the designed documents (`format: 2`, R-3 in the ADR). From then on the release only goes forward: a version without this migration doesn't start on a database that has it, whether or not a company has a logo. The down is for development only: it drops the rows and leaves the files in the storage.
