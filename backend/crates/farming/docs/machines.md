# Machines

The farm's machines (user, 2026-12-29, FAZ-32: "Quero que haja sim o cadastro de máquinas"). An application may name the machine that did it, chosen when it is registered (`docs/applications.md`). A bill to pay typed by hand may name one too (`finance`, user, 2026-12-30). No cost center points to a machine yet, and no figure changes because of one.

## Entity

### Machine

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company without regard to case, active or not |
| kind | `MachineKind` | `Tractor`, `Harvester`, `Sprayer`, `Planter`, `Truck`, or `Other`; stored in snake_case |
| identification | `Option<String>` | the plate or the serial number, as typed; blank = none |
| active | `bool` | true in `new` |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |

A machine is never removed: one that is sold or stopped is deactivated, keeps its name and its applications, and can be activated again.

## Usecases

| Usecase | Permission | What it does |
|---|---|---|
| `register` | `field:create` | creates it active; audited as `farming.machine.register` |
| `list` | `field:read` | by `name`, then `id`, active and inactive; filters `search` (part of the name or of the identification) and `active` |
| `update` | `field:update` | changes the name, the kind, the identification (null clears it), or `active`; nothing changed writes nothing; audited as `farming.machine.update` |

## Routes

`POST /machines`, `GET /machines`, `PATCH /machines/{id}`.

## Errors

| Code | HTTP | When | Message |
|---|---|---|---|
| `machine_name_in_use` | 409 | another machine of the company has the name | "Já existe uma máquina com este nome." |

## Table

`farming.machines` (migration `20270126100000`): `machines_kind_check`, and the unique index `machines_name_key` on `(company_id, lower(name))`.
