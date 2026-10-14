# Module: <module>

<!--
TEMPLATE. Copy to backend/crates/<module>/CLAUDE.md and fill it in.
Architecture rules live in backend/CLAUDE.md. Only this module's business rules go here.
"Person" and "Role" are examples: replace them with the module's own and delete the sections that don't apply.
-->

## Responsibility

<What this module handles, in one or two sentences.>

**Not this module's responsibility:** <what belongs to other modules>

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Pessoa | `Person` |
| Perfil de acesso | `Role` |

## Entities

### Person

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | only if the entity belongs to a company |
| name | `String` | required; <minimum and maximum length> |
| role | `Role` | see value objects |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Invariants** (rules the entity can never break):
- <e.g., "a removed person cannot be updated">

### Value objects

- `Role`: <possible values and how to validate them>

## This module's permissions

Exported in `pub const PERMISSIONS` (see Authorization in `backend/CLAUDE.md`):

```
person:create  person:read  person:update  person:delete
```

## Usecases

| Usecase | Who can | Rules specific to this module |
|---|---|---|
| get | owner or `person:read` | <anything beyond the default?> |
| list | owner or `person:read` | <filters and default ordering; pagination is always on> |
| register | owner or `person:create` | <validations, unique fields, default values> |
| update | owner or `person:update` | <which fields can change> |
| remove | owner or `person:delete` | <what happens to linked records> |
| purge | owner only | <when it is allowed> |

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`). Delete this section if there are none.

| Port | Methods | `app` implements it with |
|---|---|---|
| `<NeedName>` | `<method(company_id, ids)>` | `<provider>::<query>` |

## Gateways

External services this module calls (see Gateways in `backend/CLAUDE.md`). Delete this section if there are none.

| Gateway | Service | Configuration |
|---|---|---|
| `<Name>Gateway` | <service> | <environment variables, read by `app`> |

## Public queries

Read-only queries this module offers to other modules. Delete this section if there are none.

| Query | Returns | Used by |
|---|---|---|
| `<find_things(company_id, ids)>` | `<Vec<ThingSummary>>` | `<module>` |

## Events

**Publishes** (every event also goes into the catalog in `crates/shared_kernel/CLAUDE.md`)

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `PersonRegistered` | after `register` | `person_id` | `<module>` (<what it does>) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| | | |

## Tables

All tables live in the `<module>` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `<module>.people` | |
| `<module>.inbox` | events already processed (see Events in `backend/CLAUDE.md`); only if the module consumes events |

## Pending (do not implement until defined)

1. <open questions about business rules>
