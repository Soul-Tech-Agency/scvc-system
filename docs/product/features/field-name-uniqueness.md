# Talhão names unique without regard to case (backlog #115)

**Status:** slice 1 built in code, not verified (tests written, not run); slice 2 waits for the production count and the user's approval of the index · **Track:** Full (slice 2 is a migration) · **Modules:** `farming`; no frontend change · **Company kinds:** `Farm` · **Rules:** [farming, Field](../../../backend/crates/farming/docs/fields-and-plantings.md#field), [Errors](../../../backend/crates/farming/docs/fields-and-plantings.md#errors), [production data](../../../backend/docs/production-data.md)

## Problem

A farm can hold "Talhão A" and "talhão a" as two talhões, so its plantios, costs, and colheitas split between them by a typing slip. Decided by the user (2026-11-27, row P-077): the two names are the same.

## What happens today

| Where | Today |
|---|---|
| `name_taken`, `backend/crates/farming/src/infra/database/field_repository.rs` | compares `name = $3`, case-sensitive |
| The fake, `.../application/repositories/fakes/store.rs` (`FieldRepository::name_taken`) | `field.name() == name` |
| Index `fields_name_key`, `.../migrations/20261026130000_create_farming_tables.up.sql` | unique `(company_id, property_id, name)`, `NULLS NOT DISTINCT`, `WHERE deleted_at IS NULL` |
| `usecases/field/register.rs`, `update.rs` | call `name_taken` and answer 409 `field_name_in_use`; `update` only when the name or the propriedade changed |
| The screen, `frontend/src/features/farming/components/field-form.tsx` | already shows `field_name_in_use` under "Nome" |

Names are trimmed when saved (`value_objects/text.rs`). The same rule already exists in `drying` and `tasks` with `lower(name)`: follow it.

## User stories

- As a farm's member, I want the system to refuse a talhão that already exists with other capital letters, so that each plot has one record.
- As the owner, I want the talhões already registered to stay as they are until I decide, so that no history is lost.

## Acceptance criteria

Slice 1, the rule in the code:

- **AC-1** Given "Talhão A" in Paraúna, when someone registers "talhão a", "TALHÃO A", or " Talhão a " in Paraúna, then 409 `field_name_in_use`, "Já existe um talhão com este nome nesta propriedade.", under "Nome", and nothing is saved. Accented letters count as the same letter in either case ("Ã" = "ã").
- **AC-2** Given "Talhão A" without a propriedade, then "talhão a" without a propriedade is refused too.
- **AC-3** Given "Talhão A" in Paraúna, then "talhão a" is accepted in Zebu, without a propriedade, in another company, or after the first was removed.
- **AC-4** Given "talhão a", when it is renamed to "Talhão A", then it is saved: a talhão never conflicts with itself.
- **AC-5** Given "Talhão A" in Paraúna and "talhão a" in Zebu, when the second is moved to Paraúna, then 409 `field_name_in_use`.
- **AC-6** Given a pair "Talhão A" and "talhão a" that already exists in Paraúna, then both keep being listed, take plantios, applications, and colheitas, and accept a change of area; only a new name or propriedade is checked.
- **AC-7** "Talhao A" (no accent) and "Talhão  A" (two spaces) stay different names: only case was decided.
- **AC-8** The name is saved and shown as typed, never converted.

Slice 2, the guarantee in the database:

- **AC-9** Given two registrations of "Talhão A" and "talhão a" at the same moment, then one is saved and the other answers 409.
- **AC-10** Given a database with a duplicate, then the migration raises an exception before the index, naming only the count, and changes nothing.

## Slices

| Slice | What | Needs |
|---|---|---|
| 1 | `lower(name) = lower($3)` in `name_taken`, and the same in the fake (AC-1 to AC-8) | nothing: it refuses only new duplicates |
| 2 | A new migration (AC-9, AC-10): `SET LOCAL lock_timeout`, a `DO` block that proves there is no duplicate, then the unique index on `(company_id, property_id, lower(name))`, `NULLS NOT DISTINCT`, `WHERE deleted_at IS NULL`. `fields_name_key` stays (dropping it needs its own approval) | slice 1 released; the query below with `duplicate_groups` = 0 and `lowers_accents` = 1; the user's approval of the index, stated in the task |

`app` runs the migrations at startup: slice 2 over an existing duplicate would keep the system from starting, so it never goes out before the count.

## Existing production data

Neither slice changes, joins, renames, or removes a talhão. Before slice 2, run this in production. It is read-only and returns only counts, no names:

```sql
BEGIN TRANSACTION READ ONLY;

SELECT
  (SELECT count(*) FROM farming.fields WHERE deleted_at IS NULL) AS active_fields,
  count(*)                      AS duplicate_groups,
  coalesce(sum(d.fields), 0)    AS fields_in_duplicates,
  count(DISTINCT d.company_id)  AS companies_affected,
  (lower('TALHÃO') = 'talhão')::int AS lowers_accents
FROM (
  SELECT company_id, property_id, lower(name) AS name_key, count(*) AS fields
  FROM farming.fields
  WHERE deleted_at IS NULL
  GROUP BY company_id, property_id, lower(name)
  HAVING count(*) > 1
) d;

ROLLBACK;
```

- `duplicate_groups` above 0: slice 2 stops. The user is told, and the farm's owner renames one of each pair on the talhão's screen, which keeps its plantios and history; then the count runs again.
- `lowers_accents` = 0: the database's locale doesn't lower accented letters, so "TALHÃO" would escape both slices; back to the Architect before slice 2. Tests of AC-1 must cover "TALHÃO" against a real Postgres.

## Out of scope

- Propriedade names: still case-sensitive; the user decided only the talhões.
- Ignoring accents or inner spaces.
- Joining two duplicated talhões into one.

## Open questions

None now. If the count finds duplicates, the user decides what each one is called.
