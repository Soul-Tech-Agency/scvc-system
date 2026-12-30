# Freights

## Entities

### Freight

The freight of a trip.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| ticket_id | `Option<Uuid>` | the trip's ticket, checked with `TicketDirectory` |
| carrier_id | `Uuid` | a partner of the company (`PartnerDirectory`); defaults to the partner linked to the ticket's `Carrier` |
| terms | `FreightTerms` | `Cif` (the seller pays) or `Fob` (the buyer pays) |
| company_pays | `bool` | with a ticket: true for an outbound ticket with `Cif` or an inbound one with `Fob`; without a ticket, chosen by the user |
| payment | `Option<FreightPayment>` | required when `company_pays`, absent otherwise: `method` (`PerKm`, `PerTon`, `PerHour`, or `Fixed`), `rate` (cents per km, per ton, or per hour, or the whole amount for `Fixed`), `measure` (the km or the hours, `rust_decimal`, `NUMERIC(12,3)`; for `PerTon`, the ticket's net weight in tons when not typed; absent for `Fixed`), `value` (cents: `rate × measure` rounded half up, or `rate` for `Fixed`), and `due_on` (the payable's due date). The payable to the carrier is a title with this freight as origin |
| informed_value | `Option<i64>` | only when the company doesn't pay: the value the carrier informed, in cents, if any |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

The freight of an input purchase (`docs/input-purchases.md`) is registered with it: `Fob`, paid by the company, `Fixed`, without a ticket. While the purchase stands, `update` and `remove` refuse it (`freight_of_input_purchase`), because its value is already in the cost of the stock; the payable's installments still change through title `update`.

### Value objects

- `FreightTerms`: `Cif` or `Fob`. Stored as `cif` / `fob`.
- `FreightMethod`: `PerKm`, `PerTon`, `PerHour`, or `Fixed`. Stored as `per_km` / `per_ton` / `per_hour` / `fixed`.

## Usecases

### Freight

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `freight:create` | see Freight; when `company_pays`, generates the payable to the carrier in the same transaction; with an `Idempotency-Key`, the same request again answers the freight it saved (see Retries of a register) |
| get / list | owner or `freight:read` | filters: `ticket_id`, `carrier_id`, `company_pays`, a period |
| update | owner or `freight:update` | any field but `ticket_id`; when `company_pays`, recalculates the value; the payable changes only when the value, the due date, or the carrier changes, and then only while it has no settlement (`title_has_settlements`); a change that keeps them (e.g., only `terms`, without a ticket) is allowed with a settled payable, which stays as it is |
| remove | owner or `freight:delete` | only while its payable has no settlement; the payable is reversed ("Estornada", `docs/titles-and-settlements.md`) |

## Retries of a register

`POST /freights` takes an optional `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes): 200 for the same key and body again, with no other freight, payable or action. A caller with `freight:read` gets the freight and its payable as they are now. Without it, the payable's fields are `null`, and a freight corrected since answers `idempotency_key_reused`. A freight removed since answers `idempotency_record_removed`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `freight_of_input_purchase` | 422 | Este frete já entrou no custo de uma compra de insumos e não muda mais. Se faltou algum valor, lance uma despesa ligada ao talhão. Se a compra está errada, estorne a compra. | freight `update` or `remove` of the freight of an input purchase that stands |
| `freight_payer_fixed` | 422 | Quem paga o frete não muda depois de registrado. Remova o frete e registre de novo. | freight `update` that would change `company_pays` |

## Tables

| Table | Description |
|---|---|
| `finance.freights` | freights; with `version`; index on `ticket_id` |
| `finance.freight_payments` | the payment of each freight the company pays, 1:1 (primary key `freight_id`) |
