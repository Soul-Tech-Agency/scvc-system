# The drying log (controle de secagem por turno)

The paper sheet the dryer's operator fills each shift, now on his phone: every 30 minutes, the umidade de entrada and de saída, the three temperatures, and the silo the dried grain goes to; who ran the shift (the operator and the helper). The operator records it during the shift, logged in as a member; a sheet filled on paper is typed later in the same form.

## Shifts

- Two shifts a day, fixed: **Dia**, 07:00 to 19:00, and **Noite**, 19:00 to 07:00 of the next day, in Brasília time. A shift is dated the day it starts: the night shift of 15/03 runs from 19:00 of 15/03 to 07:00 of 16/03.
- One shift per dryer, date, and period (`shift_exists`).
- **The half-hour grid**, as on the paper sheet: a reading's time is on a slot of its shift, on the hour or the half hour, from the shift's start to its end, both included (the day shift has the 25 slots 07:00, 07:30 ... 19:00; the night shift 19:00, 19:30 ... 07:00 of the next day), and not later than the next slot after now: a reading may take the next slot early, even though that slot is still in the future (a check at 07:48 goes on the 08:00 line, as on paper), but not a slot beyond it. Only the grid exists: a time off it (07:40) is `invalid`, with no "Outro horário" (decided by the user, 2026-10-25). **The boundary slot belongs to both shifts** (19:00 ends the day shift and starts the night one; 07:00 ends the night shift and starts the next day shift), as on the paper sheet, where both sheets have that line: the outgoing operator closes his sheet with it and the incoming one opens his. So a dryer may have two readings at 19:00 of the same day, one per shift; they are two readings, not a duplicate, and `reading_exists` is checked only within the shift. Each shift's averages count only its own readings. (PO recommendation of 2026-10-26, from a code review question, pending the user's confirmation; the alternative is the end excluded, 24 slots per shift.)
- **One reading per slot** (`reading_exists`); a reading can be changed, moved to a free slot, or removed. The form offers the next free slot after the last reading (07:30 → 08:00); a slot left empty stays empty.

## Entities

### Dryer

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among dryers not removed |
| temperature_names | `[String; 3]` | the names of temperaturas 1, 2, and 3 on the screens; each required; default "Temperatura 1", "Temperatura 2", "Temperatura 3" |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Silo

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among silos not removed |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Shift

Aggregate: loaded and saved with its readings, with a `version`.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| dryer_id | `Uuid` | a dryer of the company, not removed when the shift opens; cannot change |
| date | `NaiveDate` | the day the shift starts; not in the future (Brasília's today); cannot change |
| period | `ShiftPeriod` | cannot change |
| operator_user_id | `Uuid` | a member of the company (`MembershipDirectory`); defaults to the user who opens the shift |
| helper_name | `Option<String>` | the helper's name, as typed (until employees are registered, backlog #34) |
| product_id | `Option<Uuid>` | the grain being dried: a `Grain` product of the company (`ProductCatalog`) |
| notes | `Option<String>` | |
| readings | `Vec<Reading>` | in time order; at most one per slot of the grid (25) |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

Computed, never received: `avg_moisture_in` and `avg_moisture_out` (the averages of the readings that have them, one decimal, half up) and `points_removed` (`avg_moisture_in − avg_moisture_out`); `null` without readings. Each shift also carries its `starts_at` and `ends_at`.

### Reading

One line of the log. Exists only inside a `Shift`.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| read_at | `DateTime<Utc>` | a slot of the shift's half-hour grid (see Shifts), at most the next slot after now; unique within the shift (`reading_exists`) |
| moisture_in | `Option<Decimal>` | %, from 0 to 100, at most one decimal |
| moisture_out | `Option<Decimal>` | %, from 0 to 100, at most one decimal |
| temperatures | `[Option<Decimal>; 3]` | °C, from −50 to 300 (a technical guard), at most one decimal; in the order of the dryer's `temperature_names` |
| silo_id | `Option<Uuid>` | a silo of the company, not removed |

A reading has at least one value besides its time.

### Value objects

- `ShiftPeriod`: `Day` (07:00 to 19:00) or `Night` (19:00 to 07:00 of the next day). Stored as `day` / `night`.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| dryer and silo register / update | owner or `dryer:create` / `dryer:update` | the name, unique; a dryer's temperature names |
| dryer and silo get / list | owner or `dryer:read` | ordered by `name, id`; filter `search` |
| dryer and silo remove | owner or `dryer:delete` | leaves the lists; shifts and readings keep it, with its name; a removed dryer takes no new shift, a removed silo no new reading |
| dryer and silo purge | owner only | only for one no shift or reading ever used (`dryer_in_use`, `silo_in_use`) |
| shift open (register) | owner or `drying_shift:create`, users only | see Shift and Shifts; may come with its first readings |
| shift get / list | owner or `drying_shift:read` | `list` ordered by `date DESC`, night before day, then the dryer's name; filters: `dryer_id`, a period by `date`, `period`, `operator_user_id`, `product_id` |
| shift update | owner or `drying_shift:update` | the operator, the helper, the product, and the notes |
| shift remove / purge | owner or `drying_shift:delete` / owner only | with its readings |
| reading add | owner or `drying_shift:create`, users only | `POST /drying-shifts/{id}/readings`; see Reading |
| reading update / remove | owner or `drying_shift:update` | `PATCH` / `DELETE /drying-shifts/{id}/readings/{reading_id}`; with the same rules; `read_at` may change to a free slot |

An integration key can't open a shift or add a reading (403 `forbidden`): the operator is a person.

## Routes

- The shift's sheet shows its 25 slots, an empty one reading "Sem leitura" with "Adicionar". The API doesn't list the slots: the screen derives them from the shift's `starts_at` and `ends_at` (every half hour, both ends included) and places each reading on its `read_at`.
- A shift answers with its readings in time order, the dryer's `temperature_names`, `operator_name`, `product_name`, the averages, `starts_at`, and `ends_at`; the list answers the shifts without their readings, with the count of readings and the averages.
- `POST /drying-shifts` takes `dryer_id`, `date`, `period`, `operator_user_id`, `helper_name`, `product_id`, `notes`, and optional `readings`. A reading's request has `read_at` (ISO 8601 with an offset), `moisture_in`, `moisture_out`, `temperatures` (three values or `null`s), and `silo_id`; an `invalid` error on one names its field as `readings.<index>.<field>`.
- Moisture and temperatures are answered as decimal strings without trailing zeros (`"18.5"`, `"85"`).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `dryer_name_in_use` | 409 | Já existe um secador com este nome. | dryer `register` or `update` with a name in use |
| `silo_name_in_use` | 409 | Já existe um silo com este nome. | silo `register` or `update` with a name in use |
| `shift_exists` | 409 | Este turno já foi aberto. | shift `register` for a dryer, date, and period already open |
| `reading_exists` | 409 | Já há uma leitura neste horário. | a reading on a slot another reading of the shift has |
| `dryer_in_use` | 422 | O secador já tem turnos e não pode ser apagado. | dryer `purge` |
| `silo_in_use` | 422 | O silo já está em leituras e não pode ser apagado. | silo `purge` |

`invalid` messages: a reading outside its shift "O horário está fora do turno: {início} às {fim}."; a time off the grid "Escolha um horário da grade: na hora cheia ou na meia hora."; a slot beyond the next one after now "O horário ainda não chegou: registre até as {próximo horário}."; a shift date in the future "A data não pode ser no futuro."; a moisture outside 0 to 100 or with more than one decimal "Informe a umidade entre 0 e 100, com até uma casa decimal."; a temperature out of range or with more than one decimal "Informe a temperatura em °C, com até uma casa decimal."; a reading with no value "Informe ao menos um valor da leitura."; a product that isn't grain "Escolha um grão."; a removed dryer or silo "Este secador foi removido." / "Este silo foi removido.".

## Tables

| Table | Description |
|---|---|
| `drying.dryers` | dryers; unique `(company_id, name)` among those not removed; `temperature_names` as three `TEXT` columns |
| `drying.silos` | silos; unique `(company_id, name)` among those not removed |
| `drying.shifts` | shifts; with `version`; unique `(dryer_id, date, period)` among those not removed; index on `(company_id, date)` |
| `drying.readings` | readings; primary key `id`; unique `(shift_id, read_at)` (one per slot); `CHECK` constraints on the moisture (0 to 100) and temperature ranges; index on `silo_id` |
