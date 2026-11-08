# tasks: areas and sectors

The company's map, one list per company: its areas (at the cerealista, Silos e Armazenagem, Balança e Recepção, Pátio e Limpeza, Escritório, Manutenção, Geral; at the farm, Barracão, Animais, Sede, Campo, Frota, Silo) and, in each area, the sectors inspected every so many days, with who looks after each. Tasks and routines name an area and, optionally, a sector; the inspection goes sector by sector. A company starts with no areas; the screen offers the sheets' names to start.

## Entities

### Area

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required ("Informe o nome da área."); see Text fields in the module's `CLAUDE.md`; unique among the company's areas not removed, compared without case (`area_name_in_use`) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Sector

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| area_id | `Uuid` | an area of the company not removed (`invalid`, "Escolha uma área ativa."); can change: the sector's observations then show under its new area |
| name | `String` | required ("Informe o nome do setor."); unique among the company's sectors not removed, compared without case (`sector_name_in_use`) |
| caretakers | `Vec<{ kind: member\|employee, id }>` | 0 to 3 current members or current employees, without repeats after the canonical form (a member linked to the current record of an employee is stored as that employee); a 4th is `invalid` ("Escolha no máximo 3 responsáveis pelo setor."); an added person who is not current, or of another company, is `invalid` ("Escolha um membro ou um funcionário atual da companhia."), checked through `MemberDirectory` / `EmployeeDirectory.current`; on update only the added ones are checked (one already there, read-normalized, is kept even if he left or was terminated). `caretaker_ids` (user ids) is still accepted as member references; sending both is `invalid` on `caretakers` ("Envie os responsáveis em um só campo."); the error's `field` is the one the request used. The active ones are the default responsibles of a task a finding opens (see `docs/observations.md`). ADR 0021 Erratum 2. |
| what_to_look_at | `Option<String>` | free text |
| frequency_days | `i32` | how often it is inspected, in days, 1 to 365 (`invalid`, "Informe de quantos em quantos dias o setor é vistoriado."); decides falta visitar (see `docs/observations.md`) |
| version | `i64` | concurrency control: a write from a stale version is a conflict (409 `conflict`) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

- An area isn't removed while it has sectors not removed (`area_in_use`). Its tasks and routines keep it; changing such a task's area later needs an area not removed.
- A removed sector leaves falta visitar and can't take new observations, tasks, or routines; the records that name it keep it.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| area register | owner or `sector:create` | |
| area get / list | any logged member of the company; an integration key answers 403 `forbidden` | `list` by name, then `id`; `include_removed=true` adds the removed ones (filters of old records) |
| area update | owner or `sector:update` | the name |
| area remove | owner or `sector:delete` | see Area |
| sector register | owner or `sector:create` | |
| sector get / list | any logged member of the company; an integration key answers 403 `forbidden` | `list` by the area's name, the sector's name, then `id`; filters `area_id`, `search` (the name), `include_removed` |
| sector update | owner or `sector:update` | any field |
| sector remove | owner or `sector:delete` | see Sector |
| purge | — | not exposed: only the company purge erases them |

## Routes

The standard routes `/areas` and `/sectors` (register, list, get, update, remove). A sector answers `{ id, area: { id, name }, name, caretakers: [{ kind, id, user_id (null for an employee), name, member, access, status: active|terminated|removed }], what_to_look_at, frequency_days, created_at, deleted_at }` (the task's `ResponsibleData`, read-normalized, in stored order). The audit records `caretakers` as `[{ kind, id }]`, with no names. Under a non-`full` assistant scope an employee caretaker becomes `{ kind: "employee", hidden: true }` (N-L2); an area `{ id, name, created_at, deleted_at }`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `area_name_in_use` | 409 | Já existe uma área com este nome. | area `register` or `update` repeating a name |
| `sector_name_in_use` | 409 | Já existe um setor com este nome. | sector `register` or `update` repeating a name |
| `area_in_use` | 422 | Esta área tem setores ativos. Desative os setores antes. | area `remove` with sectors not removed |

## Tables

| Table | Description |
|---|---|
| `tasks.areas` | areas; unique `(company_id, lower(name))` where not removed |
| `tasks.sectors` | sectors; unique `(company_id, lower(name))` where not removed; index on `area_id`; `version` (migration `20261018120000`, default 0); `what_to_look_at` and `deleted_at` its only nullable columns; `CHECK` on `frequency_days` from 1 to 365 |
| `tasks.sector_caretakers` | `user_id` or `partner_id` (exactly one, `CHECK num_nonnulls = 1`), `position`; partial uniques `(sector_id, user_id)` and `(sector_id, partner_id)`, partial index on `partner_id` (migration `20261110100000`; its down refuses while an employee row exists: fix forward) |
