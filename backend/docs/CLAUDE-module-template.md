# Module: <module>

<!--
TEMPLATE. A module's docs follow the Docs layout of the root CLAUDE.md: a short index in backend/crates/<module>/CLAUDE.md (at most about 8 KB: purpose, the rules every task needs, the Topics table, and Pending), plus topic files in backend/crates/<module>/docs/, one subject each.
Copy the index part below to backend/crates/<module>/CLAUDE.md, and the topic files part into the files of backend/crates/<module>/docs/ listed in Topics, then fill them in.
Architecture rules live in backend/CLAUDE.md and backend/docs/. Only this module's business rules go here.
"Person" and "Role" are examples: replace them with the module's own and delete the sections that don't apply.
-->

## Responsibility

<What this module handles, in one or two sentences.>

**Not this module's responsibility:** <what belongs to other modules>

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/<subject>.md` | <the entities, usecases, routes, errors, and tables of one subject> | <the tasks that need it> |
| `docs/integration.md` | <ports, gateways, public queries, events, and the inbox> | <changing what other modules read or receive from this module, or what it needs from them> |

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Pessoa | `Person` |
| Perfil de acesso | `Role` |

## This module's permissions

Exported in `pub const PERMISSIONS` (see `backend/docs/authorization.md`):

```
person:create  person:read  person:update  person:delete
```

## Pending (do not implement until defined)

1. <open questions about business rules>

<!--
TOPIC FILES. Each section below goes into the topic file of its subject in backend/crates/<module>/docs/ (e.g., docs/people.md for Person, and docs/integration.md for Ports, Gateways, Public queries, Events, and Tables shared by several subjects), listed in the Topics table above.
-->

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

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`). Delete this section if there are none.

| Port | Methods | `app` implements it with |
|---|---|---|
| `<NeedName>` | `<method(company_id, ids)>` | `<provider>::<query>` |

## Gateways

External services this module calls (see Gateways in `backend/docs/gateways-and-audit.md`). Delete this section if there are none.

| Gateway | Service | Configuration |
|---|---|---|
| `<Name>Gateway` | <service> | <environment variables, read by `app`> |

## Public queries

Read-only queries this module offers to other modules. Delete this section if there are none.

| Query | Returns | Used by |
|---|---|---|
| `<find_things(company_id, ids)>` | `<Vec<ThingSummary>>` | `<module>` |

## Events

**Publishes** (every event also goes into the catalog in `crates/shared_kernel/docs/events.md`)

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `PersonRegistered` | after `register` | `person_id` | `<module>` (<what it does>) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| | | |

## Tables

All tables live in the `<module>` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `<module>.people` | |
| `<module>.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`); only if the module consumes events |
