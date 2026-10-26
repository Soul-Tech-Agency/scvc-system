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
| caretaker_ids | `Vec<Uuid>` | 0 to 3 members, without repeats; a 4th is `invalid` ("Escolha no máximo 3 responsáveis pelo setor."); the default responsibles of a task a finding opens (see `docs/observations.md`) |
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

The standard routes `/areas` and `/sectors` (register, list, get, update, remove). A sector answers `{ id, area: { id, name }, name, caretakers: [{ user_id, name, member }], what_to_look_at, frequency_days, created_at, deleted_at }`; an area `{ id, name, created_at, deleted_at }`.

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
| `tasks.sector_caretakers` | primary key `(sector_id, user_id)` |
