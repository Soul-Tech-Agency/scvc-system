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
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Unconfirmed users:** they can't log in, be members, or create companies. A daily job (`purge_unconfirmed`) purges the users not confirmed within 24 hours, which frees their e-mail, phone, and document.

### Company

Aggregate: loaded and saved together with its members (see Concurrency).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| name | `String` | required, cannot be empty |
| document | `Document` | required; CPF or CNPJ; unique in the system; cannot be changed after creation |
| kind | `CompanyKind` | required; cannot be changed after creation; decides which modules the company uses (see Company kinds in `backend/CLAUDE.md`) |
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

### Partner

A person or company the company does business with. Belongs to a company.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required, cannot be empty |
| normalized_name | `String` | derived from `name`, used only for searching: lowercase, accents removed (Unicode NFD, dropping combining marks), punctuation removed, spaces trimmed and collapsed |
| phone | `Phone` | required |
| document | `Document` | required; CPF or CNPJ; unique within the company |
| types | `Vec<PartnerType>` | at least one type; no duplicates |
| state_registration | `Option<String>` | the inscrição estadual: digits only, or `ISENTO`; needed on the notes the company issues to the partner, when he has one |
| address | `Option<Address>` (shared_kernel) | needed on the notes the company issues to the partner |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Value objects

- `Role`: `Owner` or `Restricted`. Stored as `owner` / `restricted`.
- `Permission`: from `shared_kernel`; only permissions in the catalog `app` builds can be granted.
- `CompanyKind`: from `shared_kernel`, because every module declares the kinds it serves; stored as `farm` or `grain_merchant`.
- `PartnerType`: fixed enum from `shared_kernel`, because `weighing` uses it too; stored as `customer`, `producer`, `carrier`, `grain_merchant`, or `driver`. Companies cannot create their own types. A partner can have several types.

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

## Usecases

### User

Actions on one's own user don't depend on company permissions.

| Usecase | Who can | Rules |
|---|---|---|
| register | anyone (sign-up) | unique email, phone, and document; creates the user unconfirmed; the request carries `confirmation_channel` (`email` or `whatsapp`), where the sign-up code goes; publishes `UserRegistered` |
| get | the user themselves | |
| list | — | don't implement for now |
| update | the user themselves | name, e-mail, and phone can change (see Pending: contact change) |
| remove | the user themselves | blocked if they are the only owner of any company; also removes their memberships; publishes `UserRemoved` |
| purge | the user themselves | same block as `remove`; deletes the user and their memberships; publishes `UserPurged` |
| confirm | `System` only | `ConfirmUserUseCase`, called by the `UserConfirmed` subscriber; sets `confirmed_at` |
| purge_unconfirmed | `System` only | `PurgeUnconfirmedUsersUseCase`, called daily by `app`; purges the users not confirmed within 24 hours, publishing `UserPurged` for each one |

### Company

| Usecase | Who can | Rules |
|---|---|---|
| register | any authenticated user | document unique in the system; the request carries the `kind`; creates the company and the creator as an `Owner` member in the same transaction |
| get | any member of the company | |
| list | any authenticated user | lists only the companies the user is a member of |
| update | owner or `company:update` | only the name can change; the document and the kind are immutable |
| remove | owner only | publishes `CompanyRemoved` |
| purge | owner only | deletes the company, its members, and its partners; publishes `CompanyPurged` |

### Member

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `member:create` | adds a user who already has an account (see Pending) |
| get / list | owner or `member:read` | |
| update | owner or `member:update` | changes role and permissions, following the privilege-escalation rules |
| remove | owner or `member:delete` | cannot leave the company without an owner; any member can remove their own membership (leave the company), as long as they aren't the last owner |
| purge | owner only | same rules as `remove` |

### Partner

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `partner:create` | document unique within the company; at least one type, no duplicates; the state registration and the address are optional |
| get / list | owner or `partner:read` | `list` filters: `type`, and `search`, which finds the partners whose name contains the term (compared through `normalized_name`, so "joao" finds "JOÃO") or whose document starts with it (typed with or without punctuation) |
| update | owner or `partner:update` | same rules as `register` |
| remove | owner or `partner:delete` | |
| purge | owner only | publishes `PartnerPurged` |

## Routes

Users and companies don't follow the standard routes, because they act on the logged-in user or on the active company. Members and partners do (`/members`, `/partners`).

| Usecases | Routes |
|---|---|
| user register (sign-up) | `POST /users` |
| user get, update, remove, purge (the user themselves) | `GET /me`, `PATCH /me`, `DELETE /me`, `POST /me/purge` |
| company register, list (the user's companies) | `POST /companies`, `GET /companies` |
| company get, update, remove, purge (the active company) | `GET /company`, `PATCH /company`, `DELETE /company`, `POST /company/purge` |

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

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `UserRegistered` | after user `register` | `user_id`, `email`, `phone`, `confirmation_channel` | `auth` (sends the sign-up code) |
| `UserRemoved` | after user `remove` | `user_id` | `auth` (ends sessions) |
| `UserPurged` | after user `purge` and `purge_unconfirmed` | `user_id` | `auth` (deletes sessions and codes), `notification` (deletes deliveries), and `audit` (anonymizes) |
| `CompanyRemoved` | after company `remove` | `company_id` | `auth` (revokes the company's integration keys) |
| `CompanyPurged` | after company `purge` | `company_id` | `weighing`, `inventory`, `finance`, `fiscal`, and `auth` (purge the company's data) and `audit` (anonymizes) |
| `PartnerPurged` | after partner `purge` | `partner_id`, `company_id` | `weighing` (unlinks aliases) and `audit` (anonymizes) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `UserConfirmed` | `auth` | sets the user's `confirmed_at` |

## Tables

All tables live in the `party` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `party.users` | users |
| `party.companies` | companies; `kind` restricted by a `CHECK` constraint to the `CompanyKind` values |
| `party.members` | links between users and companies |
| `party.member_permissions` | permissions of each `Restricted` member |
| `party.partners` | partners; the `types` column is a non-empty `TEXT[]` whose values are restricted by a `CHECK` constraint to the `PartnerType` values; `state_registration` and `deleted_at` are the only nullable columns |
| `party.partner_addresses` | the address of each partner that has one, 1:1 (primary key `partner_id`); `complement` is its only nullable column |
| `party.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

1. **Member invitation:** to add someone, must the person already have an account, or is there an invitation by email or phone that creates the membership when they sign up?
2. **Contact change:** does changing a user's email or phone require code confirmation before it takes effect?
3. **Document dispute:** what happens when the real owner of a CNPJ or CPF tries to create the company and it has already been registered by someone else?
