# Quality standards (classification) of sale contracts

The classification standard (padrão do laudo de classificação) a sale contract sets for the grain the company delivers: e.g., "Umidade até 14,00%; Sem impurezas; Grãos ardidos e avariados: até 8,00% no total". Each sale contract has its own items, typed on it. The company may also keep one standard per product, which no contract copies (user, 2026-12-24: the standards have no screen any more; their data, reads and update stay for the API and the assistants). Purchase contracts have none. Each load's actual laudo is not recorded yet (backlog #30). Spec: `docs/product/features/sale-contract-quality-standard.md` (at the repository root).

## Entities

### QualityStandard

The company's standard for one product.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | |
| product_id | `Uuid` | a `Grain` product of the company (`ProductCatalog`; `product_not_grain` otherwise); one standard per product |
| items | `Vec<QualityItem>` | from 1 to 50, in the order given; setting an empty list removes the standard |

### QualityItem

One line of a standard or of a contract's standard. Exists only inside a `QualityStandard` or a `Contract`.

| Field | Type | Rules |
|---|---|---|
| position | `i16` | 1, 2, 3... in the order given |
| name | `String` | required (e.g., `Umidade`); unique within its list, compared trimmed and without case ("Este item já está no padrão.") |
| limit | `QualityLimit` | `Maximum { value, unit }`: the most allowed, `value` a decimal of at least 0 with up to 2 places, below 100.000 ("O valor máximo deve ser menor que 100.000.", the `NUMERIC(7,2)` column's limit), and at most 100 for `%`; `unit` `Percent` (%), `Celsius` (°C), or `Units` (unidades); `YesNo { allowed }`: whether it is allowed (e.g., `Insetos vivos`: não); `Text { text }`: a required text (e.g., `Tipo de produto`: `Declarado Intacta`) |

Names and texts follow the module's text rules (trimmed; `invalid` with a control character or past 200 characters in a name or 10,000 in a text). The limit of 50 items is a technical guard. A limit carries only its kind's fields: another kind's field with a value is `invalid` (a `Maximum` with `allowed: true`, for instance), and one sent as `null` is accepted, so a response can be sent back as it came.

### Value objects

- `QualityLimit`: stored as `limit_kind` (`maximum` / `yes_no` / `text`) with `max_value` (`NUMERIC(7,2)`), `unit` (`percent` / `celsius` / `units`), `allowed`, and `text`, each set only for its kind. The API takes and answers a maximum as `limit.value`, a decimal string, answered without trailing zeros, as `weighing`'s measures.

## On a sale contract

- A sale contract has `quality_items` (see Contract in `docs/contracts.md`). On `register`, the request's `quality_items`; without them, none. The product's standard is never copied (user, 2026-12-24; the contracts registered before keep the items they have).
- `update` replaces the whole list while the contract is open, whatever was delivered; every change is audited. On a closed contract, the same items as it has change nothing (no error), and different ones answer `contract_closed`.
- Changing the company's standard never changes a contract.
- A purchase contract with `quality_items`, even `[]`, is `invalid` on `quality_items` ("Só contratos de venda têm padrão de classificação."): the request leaves the field out.
- The contracts registered before this feature have no items until an update gives them some.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| quality standard get / list | owner or `quality_standard:read` | one per product; `list` ordered by the product's name; filter: `product_id` |
| quality standard update | owner or `quality_standard:update` | replaces the product's items; an empty list removes the standard |

A contract's items follow `contract:create` and `contract:update`, and are read with the contract (`contract:read`).

## Routes

- `GET /quality-standards`, `GET /quality-standards/{product_id}`, and `PATCH /quality-standards/{product_id}` with `items: [{ name, limit: { kind, value, unit, allowed, text } }]`, the whole list in order. A standard carries `product_name`. `GET /quality-standards/{product_id}` of a product without a standard answers 404 `not_found`, which the screen reads as "no standard".
- `POST /contracts` and `PATCH /contracts/{id}` take `quality_items` in the same shape; a contract carries them in order (an empty list for none).

## Tables

| Table | Description |
|---|---|
| `finance.quality_standard_items` | the items of each product's standard; primary key `(company_id, product_id, position)` |
| `finance.contract_quality_items` | the items of each sale contract; primary key `(contract_id, position)` |
